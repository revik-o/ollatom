use super::{
    content::NativeMessage,
    content_history::native_messages_from_history,
    provider::OllamaProvider,
    request::context_pressure_reached,
    run_context::{continue_after_tool_round, emit_provider_round_finished, prepare_model_run},
    run_request::{create_native_chat_request_body, optimize_context, send_native_chat_request},
    streaming::stream_round,
};
use llm::{
    AssistantRound, FinishReason, LlmError, LlmResponse, PartialResponse, ProviderRunHost, ProviderRunOutcome,
    ProviderRunRequest, RunEvent, StopToken, Usage,
};
use std::{mem, sync::Arc};

#[derive(Default)]
pub(super) struct RunProgress {
    pub(super) assistant_rounds: Vec<AssistantRound>,
    pub(super) current_round: Option<AssistantRound>,
    pub(super) usage: Usage,
}

impl RunProgress {
    pub(super) fn start_round(&mut self, round_number: u16) {
        self.current_round = Some(AssistantRound {
            round_number,
            ..AssistantRound::default()
        });
    }

    pub(super) fn finish_current_round(&mut self) -> Result<(), LlmError> {
        let Some(current_round) = self.current_round.take() else {
            return Err(LlmError::ProviderProtocol(
                "Ollama completed a provider round that was not started".into(),
            ));
        };

        self.assistant_rounds.push(current_round);
        Ok(())
    }

    fn assistant_round_snapshot(&self) -> Vec<AssistantRound> {
        let mut assistant_rounds = self.assistant_rounds.clone();

        if let Some(current_round) = &self.current_round {
            assistant_rounds.push(current_round.clone());
        }

        assistant_rounds
    }
}

pub(super) async fn model(
    provider: OllamaProvider,
    request: ProviderRunRequest,
    host: Arc<dyn ProviderRunHost>,
    stop: StopToken,
) -> Result<ProviderRunOutcome, LlmError> {
    let mut run_progress = RunProgress::default();

    if stop.is_stopped() {
        return Ok(cancelled_response(&request, run_progress));
    }

    match execute_model_run(&provider, &request, &host, &stop, &mut run_progress).await {
        Err(LlmError::Cancelled) => Ok(cancelled_response(&request, run_progress)),
        result => result,
    }
}

async fn execute_model_run(
    provider: &OllamaProvider,
    request: &ProviderRunRequest,
    host: &Arc<dyn ProviderRunHost>,
    stop: &StopToken,
    run_progress: &mut RunProgress,
) -> Result<ProviderRunOutcome, LlmError> {
    let mut model_run_state = prepare_model_run(provider, request, host, stop).await?;
    let mut length_retry_attempted = false;

    for round_number in 1..=request.limits.provider_rounds {
        if stop.is_stopped() {
            return Err(LlmError::Cancelled);
        }

        host.begin_round(round_number).await?;
        run_progress.start_round(round_number);

        let request_body = create_native_chat_request_body(
            request,
            &model_run_state.native_messages,
            &model_run_state.native_tools,
            &model_run_state.native_options,
            model_run_state.native_reasoning.as_ref(),
        )?;
        let response = send_native_chat_request(provider, request, stop, request_body).await?;
        let round_result = {
            let RunProgress {
                current_round, usage, ..
            } = run_progress;
            let current_round = current_round
                .as_mut()
                .ok_or_else(|| LlmError::ProviderProtocol("Ollama provider round was not started".into()))?;

            stream_round(
                response,
                host,
                stop,
                request.options.transport.stream_idle_timeout_ms,
                current_round,
                usage,
            )
            .await?
        };

        if round_result.tool_calls.is_empty() {
            let current_round = run_progress
                .current_round
                .as_ref()
                .ok_or_else(|| LlmError::ProviderProtocol("Ollama provider round was not started".into()))?;
            emit_provider_round_finished(host, current_round).await?;
            run_progress.finish_current_round()?;

            if round_result.finish_reason == FinishReason::Length
                && request.options.context.optimization
                && !length_retry_attempted
                && round_number < request.limits.provider_rounds
                && let Some(limit) = model_run_state.input_token_limit
            {
                length_retry_attempted = true;

                let observed_input_tokens = if round_result.observed_input_tokens > 0 {
                    round_result.observed_input_tokens
                } else {
                    model_run_state
                        .conversation_history
                        .estimate_input_tokens(request.system_prompt.as_deref(), &request.tools)?
                };

                let mut optimized = optimize_context(
                    request,
                    host,
                    &mut model_run_state.conversation_history,
                    round_number,
                    limit,
                    observed_input_tokens,
                )
                .await?;

                if !optimized
                    && observed_input_tokens < limit
                    && context_pressure_reached(observed_input_tokens, 0, limit)
                {
                    optimized = optimize_context(
                        request,
                        host,
                        &mut model_run_state.conversation_history,
                        round_number,
                        limit,
                        limit,
                    )
                    .await?;
                }

                if optimized {
                    model_run_state.native_messages = native_messages_from_history(
                        request.system_prompt.as_deref(),
                        &model_run_state.conversation_history.model_visible,
                        model_run_state.omit_thinking_history,
                        model_run_state.model_supports_images,
                    )
                    .await?;
                }

                let recovery_instruction = "The previous generation reached its token limit. Retry the current step with shorter reasoning and smaller changes.";

                if let Some(system) = model_run_state
                    .native_messages
                    .first_mut()
                    .filter(|message| message.role == "system")
                {
                    system.content.push_str("\n\n");
                    system.content.push_str(recovery_instruction);
                } else {
                    let mut system = NativeMessage::new("system");
                    system.content = recovery_instruction.into();
                    model_run_state.native_messages.insert(0, system);
                }

                host.emit(RunEvent::Warning(
                    "Ollama reached its generation length limit; retrying with a shorter step".into(),
                ))
                .await?;

                continue;
            }
            return Ok(completed_response(request, run_progress));
        }

        if !matches!(round_result.finish_reason, FinishReason::Stop | FinishReason::ToolCalls) {
            return Err(LlmError::ProviderProtocol(
                "Ollama returned tool calls with an invalid finish reason".into(),
            ));
        }

        let Some(assistant_round) = run_progress.current_round.as_mut() else {
            return Err(LlmError::ProviderProtocol(
                "Ollama provider round was not started".into(),
            ));
        };

        length_retry_attempted = false;
        continue_after_tool_round(
            request,
            host,
            round_number,
            &round_result,
            assistant_round,
            &mut model_run_state,
        )
        .await?;

        run_progress.finish_current_round()?;
    }

    Err(LlmError::LoopLimit(format!(
        "Ollama produced tool calls for all {} provider rounds",
        request.limits.provider_rounds
    )))
}

fn completed_response(request: &ProviderRunRequest, run_progress: &mut RunProgress) -> ProviderRunOutcome {
    ProviderRunOutcome::Completed(LlmResponse {
        provider: request.provider.clone(),
        model: request.model.clone(),
        assistant_rounds: mem::take(&mut run_progress.assistant_rounds),
        tool_executions: Vec::new(),
        usage: mem::take(&mut run_progress.usage),
    })
}

fn cancelled_response(request: &ProviderRunRequest, run_progress: RunProgress) -> ProviderRunOutcome {
    ProviderRunOutcome::Cancelled(PartialResponse {
        provider: request.provider.clone(),
        model: request.model.clone(),
        assistant_rounds: run_progress.assistant_round_snapshot(),
        tool_executions: Vec::new(),
        usage: run_progress.usage,
    })
}
