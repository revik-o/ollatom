use reqwest::{Error as RequestError, Response};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BoundedHttpBodyError {
    #[error("HTTP response exceeded the maximum supported size")]
    SizeLimitExceeded,
    #[error("HTTP response body failed: {0}")]
    Transport(#[from] RequestError),
}

pub async fn read_bounded_response_bytes(
    mut response: Response,
    maximum_byte_count: usize,
) -> Result<Vec<u8>, BoundedHttpBodyError> {
    if response
        .content_length()
        .is_some_and(|length| length > u64::try_from(maximum_byte_count).unwrap_or(u64::MAX))
    {
        return Err(BoundedHttpBodyError::SizeLimitExceeded);
    }

    let initial_capacity = response
        .content_length()
        .and_then(|length| usize::try_from(length).ok())
        .unwrap_or_default()
        .min(maximum_byte_count);
    let mut body = Vec::with_capacity(initial_capacity);

    while let Some(chunk) = response.chunk().await? {
        if chunk.len() > maximum_byte_count.saturating_sub(body.len()) {
            return Err(BoundedHttpBodyError::SizeLimitExceeded);
        }
        body.extend_from_slice(&chunk);
    }

    Ok(body)
}
