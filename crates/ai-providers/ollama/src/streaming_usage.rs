use super::streaming::{NativeChatFrame, RoundStreamState};
use llm::{AssistantRound, Usage, UsageSource};

pub(super) fn record_completed_frame_usage(
    completed_frame: &NativeChatFrame,
    aggregate_usage: &mut Usage,
    assistant_round: &mut AssistantRound,
    round_stream_state: &mut RoundStreamState,
) -> Result<(), llm::LlmError> {
    let round_input_tokens = completed_frame.prompt_eval_count;
    let round_output_tokens = completed_frame.eval_count;
    let round_reasoning_tokens = completed_frame.reasoning_tokens;

    if round_input_tokens.is_some() || round_output_tokens.is_some() || round_reasoning_tokens.is_some() {
        let mut usage = Usage {
            source: UsageSource::ApiReported,
            input_tokens: round_input_tokens,
            output_tokens: round_output_tokens,
            reasoning_tokens: round_reasoning_tokens,
            ..Usage::default()
        };
        usage.total_tokens = Some(usage.own_total_tokens().map_err(|_| usage_overflow_error("reported"))?);
        aggregate_usage
            .accumulate_reported_tokens(&usage)
            .map_err(|_| usage_overflow_error("accumulated"))?;
        assistant_round.usage = usage;
    }

    if let Some(round_input_tokens) = round_input_tokens {
        round_stream_state.observed_input_tokens = round_input_tokens;
    }

    Ok(())
}

fn usage_overflow_error(scope: &str) -> llm::LlmError {
    llm::LlmError::ProviderProtocol(format!("{scope} token usage exceeds the supported range"))
}

pub(super) fn finish_reason_from_native(value: Option<&str>) -> llm::FinishReason {
    match value {
        Some("length" | "limit") => llm::FinishReason::Length,
        Some("tool_calls" | "tool_call") => llm::FinishReason::ToolCalls,
        Some("content_filter") => llm::FinishReason::ContentFilter,
        Some("error") => llm::FinishReason::Error,
        Some("cancelled") => llm::FinishReason::Cancelled,
        Some("stop") | None => llm::FinishReason::Stop,
        Some(_) => llm::FinishReason::Unknown,
    }
}
