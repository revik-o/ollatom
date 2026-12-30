use super::{
    content::{NativeMessage, NativeTool},
    provider::OllamaProvider,
    request::{context_pressure_reached, estimate_serialized_tokens},
    transport::response_error,
};
use llm::{
    AssistantRound, ContentBlock, ContextOptimizationRequest, ControlledFutureOutcome, ConversationMessage,
    ConversationRole, LlmError, ProviderRunHost, ProviderRunRequest, RunEvent, StopToken, ToolCall, ToolDefinition,
    ToolOutput, append_tool_round_to_history,
};
use reqwest::{Method, Response};
use serde_json::{Map, Value, json, to_value};
use std::sync::Arc;
use std::time::Duration;

pub(super) fn create_native_chat_request_body(
    request: &ProviderRunRequest,
    native_messages: &[NativeMessage],
    native_tools: &[NativeTool],
    native_options: &Map<String, Value>,
    native_reasoning: Option<&Value>,
) -> Result<Value, LlmError> {
    let mut request_body = json!({"model": request.model.as_str(), "messages": native_messages, "stream": true});

    if !native_tools.is_empty() {
        request_body["tools"] = to_value(native_tools).map_err(|error| LlmError::ProviderProtocol(error.to_string()))?;
    }

    let mut generation_options = native_options.clone();

    for option_name in ["truncate", "shift"] {
        if let Some(option_value) = generation_options.remove(option_name) {
            request_body[option_name] = option_value;
        }
    }

    if !generation_options.is_empty() {
        request_body["options"] = Value::Object(generation_options);
    }

    if let Some(native_reasoning) = native_reasoning {
        request_body["think"] = native_reasoning.clone();
    }

    if let Some(keep_alive_seconds) = request.options.local.keep_alive_seconds {
        request_body["keep_alive"] = json!(keep_alive_seconds);
    }

    Ok(request_body)
}

pub(super) async fn send_native_chat_request(
    provider: &OllamaProvider,
    request: &ProviderRunRequest,
    stop: &StopToken,
    request_body: Value,
) -> Result<Response, LlmError> {
    let request_builder = if let Some(connection_timeout_milliseconds) = request.options.transport.connect_timeout_ms {
        provider.request_with_connection_timeout(
            Method::POST,
            "api/chat",
            Duration::from_millis(connection_timeout_milliseconds),
        )?
    } else {
        provider.request(Method::POST, "api/chat")?
    };

    let send_request = provider.send_request(request_builder.json(&request_body), Some(stop), None);

    let response = if let Some(timeout_milliseconds) = request.options.transport.stream_idle_timeout_ms {
        match stop
            .run_until_cancelled_or_timeout(Duration::from_millis(timeout_milliseconds), send_request)
            .await
        {
            ControlledFutureOutcome::Completed(response) => response?,
            ControlledFutureOutcome::Cancelled => return Err(LlmError::Cancelled),
            ControlledFutureOutcome::TimedOut => {
                return Err(LlmError::Timeout("Ollama stream idle timeout".into()));
            }
        }
    } else {
        send_request.await?
    };

    if !response.status().is_success() {
        return Err(response_error(response.status(), Some(&request.model)));
    }

    Ok(response)
}

pub(super) struct ConversationHistory {
    pub(super) model_visible: Vec<ConversationMessage>,
    last_failed_optimization_round: Option<u16>,
}

impl ConversationHistory {
    pub(super) fn from_request(request: &ProviderRunRequest) -> Self {
        let mut model_visible = request.context.clone();
        model_visible.push(ConversationMessage {
            role: ConversationRole::User,
            content: request.user_message.content.clone(),
        });

        omit_older_tool_attachments(&mut model_visible);

        Self {
            model_visible,
            last_failed_optimization_round: None,
        }
    }

    pub(super) fn estimate_input_tokens(
        &self,
        system_prompt: Option<&str>,
        tool_definitions: &[ToolDefinition],
    ) -> Result<u64, LlmError> {
        let mut text_history = self.model_visible.clone();
        let mut screenshot_count = 0_u64;

        for conversation_message in &mut text_history {
            for content_block in &mut conversation_message.content {
                if let ContentBlock::ToolResult { output } = content_block {
                    screenshot_count =
                        screenshot_count.saturating_add(u64::try_from(output.attachments().len()).unwrap_or(u64::MAX));
                    output.omit_attachments();
                }
            }
        }

        Ok(
            estimate_serialized_tokens(&(system_prompt, text_history, tool_definitions))?
                .saturating_add(screenshot_count.saturating_mul(512)),
        )
    }

    pub(super) fn append_round(
        &mut self,
        assistant_round: &AssistantRound,
        tool_calls: &[ToolCall],
        tool_outputs: &[ToolOutput],
    ) -> Result<(), LlmError> {
        append_tool_round_to_history(
            &mut self.model_visible,
            assistant_round.text.clone(),
            assistant_round.visible_reasoning.clone(),
            tool_calls.to_vec(),
            tool_outputs.to_vec(),
        )?;
        omit_older_tool_attachments(&mut self.model_visible);
        Ok(())
    }
}

fn omit_older_tool_attachments(history: &mut [ConversationMessage]) {
    let mut retained_latest_attachment = false;

    for message in history.iter_mut().rev() {
        for content_block in message.content.iter_mut().rev() {
            if let ContentBlock::ToolResult { output } = content_block
                && !output.attachments().is_empty()
            {
                if retained_latest_attachment {
                    output.omit_attachments();
                } else {
                    retained_latest_attachment = true;
                }
            }
        }
    }
}

pub(super) async fn optimize_context_if_needed(
    request: &ProviderRunRequest,
    host: &Arc<dyn ProviderRunHost>,
    conversation_history: &mut ConversationHistory,
    round_number: u16,
    input_token_limit: Option<u64>,
    observed_input_tokens: u64,
    estimated_additional_tokens: u64,
) -> Result<bool, LlmError> {
    let Some(input_token_limit) = input_token_limit else {
        return Ok(false);
    };

    if !context_pressure_reached(observed_input_tokens, estimated_additional_tokens, input_token_limit) {
        return Ok(false);
    }

    optimize_context(
        request,
        host,
        conversation_history,
        round_number,
        input_token_limit,
        observed_input_tokens.saturating_add(estimated_additional_tokens),
    )
    .await
}

pub(super) async fn optimize_context(
    request: &ProviderRunRequest,
    host: &Arc<dyn ProviderRunHost>,
    conversation_history: &mut ConversationHistory,
    round_number: u16,
    input_token_limit: u64,
    observed_input_tokens: u64,
) -> Result<bool, LlmError> {
    if !request.options.context.optimization {
        return Ok(false);
    }

    if let Some(failed_round) = conversation_history.last_failed_optimization_round {
        let rounds_since_failure = round_number.saturating_sub(failed_round);
        let near_limit = observed_input_tokens >= input_token_limit.saturating_sub(input_token_limit / 20);
        if rounds_since_failure == 0 || (rounds_since_failure < 3 && !near_limit) {
            return Ok(false);
        }
    }

    let optimization_outcome = match host
        .optimize_context(ContextOptimizationRequest {
            history: conversation_history.model_visible.clone(),
            observed_input_tokens,
            input_token_limit,
        })
        .await
    {
        Ok(outcome) => outcome,
        Err(
            error @ (LlmError::ProviderProtocol(_)
            | LlmError::Provider(_)
            | LlmError::InvalidRequest(_)
            | LlmError::ToolProtocol(_)),
        ) => {
            conversation_history.last_failed_optimization_round = Some(round_number);
            host.emit(RunEvent::Warning(format!("Ollama context compaction failed: {error}")))
                .await?;
            return Ok(false);
        }
        Err(error) => return Err(error),
    };

    if !optimization_outcome.optimized {
        return Ok(false);
    }

    conversation_history.last_failed_optimization_round = None;
    conversation_history.model_visible = optimization_outcome.model_visible_history;

    Ok(true)
}
