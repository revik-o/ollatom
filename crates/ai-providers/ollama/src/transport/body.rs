use super::*;
use llm::{ControlledFutureOutcome, LlmError, StopToken};
use os::{BoundedHttpBodyError, read_bounded_response_bytes};

pub(super) async fn read_bounded_json_body(response: Response, stop: Option<&StopToken>) -> Result<Vec<u8>, LlmError> {
    let read = read_bounded_response_bytes(response, MAXIMUM_JSON_RESPONSE_BYTE_COUNT);
    let result = if let Some(stop_token) = stop {
        match stop_token.run_until_cancelled(read).await {
            ControlledFutureOutcome::Cancelled => return Err(LlmError::Cancelled),
            ControlledFutureOutcome::TimedOut => {
                return Err(LlmError::Timeout("Ollama body read timed out".into()));
            }
            ControlledFutureOutcome::Completed(result) => result,
        }
    } else {
        read.await
    };

    result.map_err(|error| match error {
        BoundedHttpBodyError::SizeLimitExceeded => {
            LlmError::ProviderProtocol("Ollama response exceeded the size limit".into())
        }
        BoundedHttpBodyError::Transport(source) => protocol_error(source),
    })
}
