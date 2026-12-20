use super::*;

pub(super) async fn read_bounded_json_body(
    response: Response,
    stop: Option<&llm::StopToken>,
) -> Result<Vec<u8>, llm::LlmError> {
    let read = os::read_bounded_response_bytes(response, MAXIMUM_JSON_RESPONSE_BYTE_COUNT);
    let result = if let Some(stop_token) = stop {
        match stop_token.run_until_cancelled(read).await {
            llm::ControlledFutureOutcome::Cancelled => return Err(llm::LlmError::Cancelled),
            llm::ControlledFutureOutcome::TimedOut => {
                return Err(llm::LlmError::Timeout("Ollama body read timed out".into()));
            }
            llm::ControlledFutureOutcome::Completed(result) => result,
        }
    } else {
        read.await
    };

    result.map_err(|error| match error {
        os::BoundedHttpBodyError::SizeLimitExceeded => {
            llm::LlmError::ProviderProtocol("Ollama response exceeded the size limit".into())
        }
        os::BoundedHttpBodyError::Transport(source) => protocol_error(source),
    })
}
