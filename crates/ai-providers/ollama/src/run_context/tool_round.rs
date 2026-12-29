use super::ModelRunState;
use crate::{
    content_history::native_messages_from_history, request::estimate_serialized_tokens,
    run_request::optimize_context_if_needed, streaming::RoundResult, streaming_tools::normalize_tool_call,
};
use llm::{AssistantRound, LlmError, ProviderRunHost, ProviderRunRequest, RunEvent};
use std::sync::Arc;

pub(crate) async fn continue_after_tool_round(
    request: &ProviderRunRequest,
    host: &Arc<dyn ProviderRunHost>,
    round_number: u16,
    round_result: &RoundResult,
    assistant_round: &mut AssistantRound,
    model_run_state: &mut ModelRunState,
) -> Result<(), LlmError> {
    let tool_calls_result = round_result
        .tool_calls
        .iter()
        .cloned()
        .enumerate()
        .map(|(call_index, native_tool_call)| {
            normalize_tool_call(
                native_tool_call,
                request.run_id,
                round_number,
                call_index,
                &mut model_run_state.observed_tool_call_identifiers,
            )
        })
        .collect::<Result<Vec<_>, _>>();

    let tool_calls = match tool_calls_result {
        Ok(tool_calls) => tool_calls,
        Err(error) => {
            emit_provider_round_finished(host, assistant_round).await?;
            return Err(error);
        }
    };

    assistant_round.tool_calls.clone_from(&tool_calls);
    emit_provider_round_finished(host, assistant_round).await?;

    let tool_outputs = host.execute_tool_round(round_number, tool_calls.clone()).await?;

    model_run_state
        .conversation_history
        .append_round(assistant_round, &tool_calls, &tool_outputs)?;

    if round_number < request.limits.provider_rounds {
        let observed_input_tokens = round_result.observed_input_tokens;
        let estimated_additional_tokens = if observed_input_tokens == 0 {
            model_run_state
                .conversation_history
                .estimate_input_tokens(request.system_prompt.as_deref(), &request.tools)?
        } else {
            let mut text_tool_outputs = tool_outputs.clone();
            let mut screenshot_count = 0_u64;
            
            for tool_output in &mut text_tool_outputs {
                screenshot_count =
                    screenshot_count.saturating_add(u64::try_from(tool_output.attachments().len()).unwrap_or(u64::MAX));
                tool_output.omit_attachments();
            }

            estimate_serialized_tokens(&(assistant_round, text_tool_outputs))?
                .saturating_add(screenshot_count.saturating_mul(512))
        };

        optimize_context_if_needed(
            request,
            host,
            &mut model_run_state.conversation_history,
            round_number,
            model_run_state.input_token_limit,
            observed_input_tokens,
            estimated_additional_tokens,
        )
        .await?;
    }

    model_run_state.native_messages = native_messages_from_history(
        request.system_prompt.as_deref(),
        &model_run_state.conversation_history.model_visible,
        model_run_state.omit_thinking_history,
        model_run_state.model_supports_images,
    )
    .await?;

    Ok(())
}

pub(crate) async fn emit_provider_round_finished(
    host: &Arc<dyn ProviderRunHost>,
    assistant_round: &AssistantRound,
) -> Result<(), LlmError> {
    host.emit(RunEvent::ProviderRoundFinished {
        round: assistant_round.round_number,
        finish_reason: assistant_round.finish_reason,
        tool_calls: assistant_round.tool_calls.clone(),
        usage: assistant_round.usage.clone(),
    })
    .await
}
