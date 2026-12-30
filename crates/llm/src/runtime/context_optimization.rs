use super::{context_optimization_host::ContextOptimizationProviderHost, execution_outcome::validate_identity};
use crate::{
    ContentBlock, ContextOptimizationOutcome, ContextOptimizationRequest, ContextOverflowPolicy, ConversationMessage,
    ConversationRole, FinishReason, LlmError, LlmOptions, LlmProvider, LlmResponse, ModelId, OptionHandlingMode,
    ProviderId, ProviderRunOutcome, ProviderRunRequest, ReasoningMode, RunEvent, RunId, RunLimits, StopToken, Usage,
    UserMessage, context_optimization_selection::recent_history_start_index, events::EventDispatcher,
};
use serde::Serialize;
use serde_json::to_string as to_json_string;
use std::sync::Arc;

const SUMMARY_PREFIX: &str = "Structured summary of compacted working history:\n";
const CONTEXT_OPTIMIZATION_SYSTEM_PROMPT: &str = include_str!("prompts/context_optimization_system_prompt.txt");

pub(super) struct ContextOptimizer {
    provider: Arc<dyn LlmProvider>,
    provider_id: ProviderId,
    model_id: ModelId,
    run_id: RunId,
    system_prompt: Option<String>,
    options: LlmOptions,
    stop_token: StopToken,
}

impl ContextOptimizer {
    pub(super) fn new(
        provider: Arc<dyn LlmProvider>,
        provider_id: ProviderId,
        model_id: ModelId,
        run_id: RunId,
        system_prompt: Option<String>,
        options: LlmOptions,
        stop_token: StopToken,
    ) -> Self {
        Self {
            provider,
            provider_id,
            model_id,
            run_id,
            system_prompt,
            options,
            stop_token,
        }
    }

    pub(super) async fn optimize(
        &self,
        context_optimization_request: ContextOptimizationRequest,
        events: &EventDispatcher,
    ) -> Result<ContextOptimizationOutcome, LlmError> {
        if !self.options.context.optimization {
            return Ok(unchanged_outcome(context_optimization_request.history));
        }

        if context_optimization_request.input_token_limit == 0 {
            return Err(LlmError::InvalidRequest(
                "context optimization requires a positive input token limit".into(),
            ));
        }

        if self.stop_token.is_stopped() {
            return Err(LlmError::Cancelled);
        }

        let preserved_history = context_optimization_request.history;

        let Some(active_goal_index) = preserved_history
            .iter()
            .rposition(|message| message.role == ConversationRole::User)
        else {
            return Ok(unchanged_outcome(preserved_history));
        };

        let recent_history_start_index =
            if context_optimization_request.observed_input_tokens >= context_optimization_request.input_token_limit {
                preserved_history.len()
            } else {
                recent_history_start_index(&preserved_history, active_goal_index.saturating_add(1))
            };
        let compacted_history = preserved_history
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != active_goal_index && *index < recent_history_start_index)
            .map(|(_, message)| message.clone())
            .collect::<Vec<_>>();

        if compacted_history.is_empty()
            || (compacted_history.len() == 1
                && compacted_history[0].role == ConversationRole::User
                && matches!(compacted_history[0].content.as_slice(), [ContentBlock::Text { text }] if text.starts_with(SUMMARY_PREFIX)))
        {
            return Ok(unchanged_outcome(preserved_history));
        }

        events
            .emit(RunEvent::ContextOptimizationStarted {
                original_message_count: preserved_history.len(),
                observed_input_tokens: context_optimization_request.observed_input_tokens,
                input_token_limit: context_optimization_request.input_token_limit,
            })
            .await?;

        let (summary_text, summary_usage) = self
            .summarize(
                &preserved_history[active_goal_index],
                &compacted_history,
                context_optimization_request.input_token_limit,
            )
            .await?;

        let summary_message = ConversationMessage {
            role: ConversationRole::User,
            content: vec![ContentBlock::text(format!("{SUMMARY_PREFIX}{summary_text}"))],
        };

        let summary_size = serialize_context_fragment(&summary_message, "summary")?.len();
        let compacted_text_history = compacted_history.iter().map(text_only_message).collect::<Vec<_>>();
        let compacted_size = serialize_context_fragment(&compacted_text_history, "compacted history")?.len();

        if summary_text.is_empty() || summary_size >= compacted_size {
            return Ok(ContextOptimizationOutcome {
                model_visible_history: preserved_history.clone(),
                preserved_history,
                usage: summary_usage,
                optimized: false,
            });
        }

        let retained_history_length = preserved_history.len().saturating_sub(compacted_history.len());

        let mut model_visible_history = Vec::with_capacity(retained_history_length.saturating_add(1));

        model_visible_history.push(summary_message);
        model_visible_history.push(preserved_history[active_goal_index].clone());
        model_visible_history.extend_from_slice(&preserved_history[recent_history_start_index..]);

        Ok(ContextOptimizationOutcome {
            model_visible_history,
            preserved_history,
            usage: summary_usage,
            optimized: true,
        })
    }

    async fn summarize(
        &self,
        active_goal: &ConversationMessage,
        compacted_history: &[ConversationMessage],
        input_token_limit: u64,
    ) -> Result<(String, Usage), LlmError> {
        let serialized_active_goal = serialize_context_fragment(&text_only_message(active_goal), "active goal")?;
        let text_only_history = compacted_history.iter().map(text_only_message).collect::<Vec<_>>();
        let serialized_history = serialize_context_fragment(&text_only_history, "compacted history")?;
        let system_prompt = optimization_system_prompt(self.system_prompt.as_deref());
        let summary_token_limit = u32::try_from((input_token_limit / 8).clamp(1, 1024)).unwrap_or(1024);
        let summary_output_limit = summary_token_limit.saturating_mul(2);

        let input_byte_budget = usize::try_from(
            input_token_limit
                .saturating_sub(u64::from(summary_output_limit))
                .saturating_mul(2),
        )
        .unwrap_or(usize::MAX);

        let history_budget = input_byte_budget
            .saturating_sub(system_prompt.len())
            .saturating_sub(serialized_active_goal.len())
            .saturating_sub(256);

        let mut summary = String::new();
        let mut usage = Vec::new();
        let mut remaining = serialized_history.as_str();

        while !remaining.is_empty() {
            let available = history_budget.saturating_sub(summary.len());
            let end = remaining.floor_char_boundary(available.min(remaining.len()));

            if end == 0 {
                return Err(LlmError::InvalidRequest(
                    "context optimization goal and summary exceed the input budget".into(),
                ));
            }

            let (segment, rest) = remaining.split_at(end);
            let response = self
                .summarize_segment(
                    &system_prompt,
                    &serialized_active_goal,
                    segment,
                    &summary,
                    summary_token_limit,
                    summary_output_limit,
                )
                .await?;

            summary = response.assistant_rounds[0].text.trim().to_owned();
            usage.push(response.usage);
            remaining = rest;

            if summary.is_empty() {
                break;
            }
        }

        let usage = if usage.len() == 1 {
            usage.pop().unwrap_or_default()
        } else {
            Usage {
                child_usage: usage,
                ..Usage::default()
            }
        };

        Ok((summary, usage))
    }

    async fn summarize_segment(
        &self,
        system_prompt: &str,
        serialized_active_goal: &str,
        serialized_compacted_history: &str,
        previous_summary: &str,
        summary_token_limit: u32,
        summary_output_limit: u32,
    ) -> Result<LlmResponse, LlmError> {
        let mut optimization_options = self.options.clone();
        optimization_options.context.optimization = false;
        optimization_options.context.input_token_budget = None;
        optimization_options.context.overflow_policy = Some(ContextOverflowPolicy::Error);
        optimization_options.generation.max_output_tokens = Some(summary_output_limit);
        optimization_options.generation.stop_sequences = None;
        optimization_options.reasoning.mode = ReasoningMode::Disabled;
        optimization_options.handling = OptionHandlingMode::BestEffort;
        optimization_options.reasoning.budget_tokens = None;

        let context_optimization_host = Arc::new(ContextOptimizationProviderHost::new(self.stop_token.clone()));

        let context_optimization_provider_request = ProviderRunRequest {
            run_id: self.run_id,
            provider: self.provider_id.clone(),
            model: self.model_id.clone(),
            system_prompt: Some(system_prompt.to_owned()),
            context: Vec::new(),
            user_message: UserMessage::from(format!(
                "Current goal that must remain exact:\n{serialized_active_goal}\n\nPrevious summary (if any):\n{previous_summary}\n\nHistory segment to compact and merge with the previous summary (return fewer than {summary_token_limit} tokens):\n{serialized_compacted_history}"
            )),
            options: optimization_options,
            tools: Vec::new(),
            limits: optimization_run_limits(),
        };

        let context_optimization_provider_outcome = self
            .provider
            .run(
                context_optimization_provider_request,
                context_optimization_host.clone(),
                self.stop_token.clone(),
            )
            .await?;

        if self.stop_token.is_stopped() {
            return Err(LlmError::Cancelled);
        }

        validate_identity(
            &context_optimization_provider_outcome,
            &self.provider_id,
            &self.model_id,
        )?;

        match context_optimization_provider_outcome {
            ProviderRunOutcome::Completed(mut response) => {
                context_optimization_host.complete_response(&mut response).await;

                if response.assistant_rounds.len() != 1 {
                    return Err(LlmError::ProviderProtocol(
                        "context optimization must return exactly one assistant round".into(),
                    ));
                }

                let assistant_round = &response.assistant_rounds[0];

                if assistant_round.finish_reason != FinishReason::Stop
                    || !assistant_round.tool_calls.is_empty()
                    || !response.tool_executions.is_empty()
                {
                    return Err(LlmError::ProviderProtocol(format!(
                        "context optimization must finish normally without tool calls (finish_reason: {:?}, tool_calls: {}, tool_executions: {})",
                        assistant_round.finish_reason,
                        assistant_round.tool_calls.len(),
                        response.tool_executions.len()
                    )));
                }

                Ok(response)
            }
            ProviderRunOutcome::Cancelled(_partial_response) => Err(LlmError::Cancelled),
        }
    }
}

fn text_only_message(conversation_message: &ConversationMessage) -> ConversationMessage {
    let mut conversation_message = conversation_message.clone();

    for content_block in &mut conversation_message.content {
        match content_block {
            ContentBlock::ToolResult { output } => output.omit_attachments(),
            ContentBlock::Binary { .. } => {
                *content_block = ContentBlock::text("[binary attachment omitted from context summary]");
            }
            _ => {}
        }
    }

    conversation_message
}

fn optimization_system_prompt(original_system_prompt: Option<&str>) -> String {
    match original_system_prompt {
        Some(original_system_prompt) if !original_system_prompt.trim().is_empty() => {
            format!(
                "{CONTEXT_OPTIMIZATION_SYSTEM_PROMPT}\n\nOriginal system constraints to preserve:\n{original_system_prompt}"
            )
        }
        _ => CONTEXT_OPTIMIZATION_SYSTEM_PROMPT.into(),
    }
}

fn serialize_context_fragment<SerializableValue>(
    value: &SerializableValue,
    fragment_name: &str,
) -> Result<String, LlmError>
where
    SerializableValue: Serialize + ?Sized,
{
    to_json_string(value).map_err(|error| {
        LlmError::ProviderProtocol(format!(
            "failed to serialize context optimization {fragment_name}: {error}"
        ))
    })
}

fn unchanged_outcome(history: Vec<ConversationMessage>) -> ContextOptimizationOutcome {
    ContextOptimizationOutcome {
        model_visible_history: history.clone(),
        preserved_history: history,
        usage: Usage::default(),
        optimized: false,
    }
}

fn optimization_run_limits() -> RunLimits {
    RunLimits {
        provider_rounds: 1,
        total_tool_calls: 0,
        tool_calls_per_round: 0,
        child_subagents: 0,
        subagent_depth: 0,
        ..RunLimits::default()
    }
}
