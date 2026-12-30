use crate::{InfrastructureError, InfrastructureErrorKind, InfrastructureResult};
use serde_json::Value;
use serde_json::to_string as to_json_string;

pub(crate) fn serialize_json(value: &Value) -> InfrastructureResult<String> {
    to_json_string(value).map_err(|source| {
        InfrastructureError::new(
            InfrastructureErrorKind::DatabaseOperationFailed,
            format!("failed to serialize JSON value: {source}"),
        )
    })
}
