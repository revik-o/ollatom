use super::columns::{read_column, read_u32};
use crate::database::parse_timestamp;
use crate::message_operations::parse_action_status;
use crate::{
    InfrastructureError, InfrastructureErrorKind, InfrastructureResult, LlmAction, LlmActionInitialStatus,
    LlmActionStatusEvent,
};
use sqlx::sqlite::SqliteRow;

pub(crate) fn map_llm_action_row(
    row: &SqliteRow,
    status_events: Vec<LlmActionStatusEvent>,
) -> InfrastructureResult<LlmAction> {
    let details = serde_json::from_str(read_column::<&str>(row, "action_details_json")?)
        .map_err(|source| corrupt_json("invalid stored LLM action details", source))?;
        
    Ok(LlmAction {
        id: read_column(row, "id")?,
        message_id: read_column(row, "message_id")?,
        sequence_number: read_u32(row, "sequence_number")?,
        summary: read_column(row, "summary")?,
        details,
        initial_status: LlmActionInitialStatus {
            status: parse_action_status(read_column(row, "initial_status")?)?,
            payload: read_payload(row, "initial_status_payload_json")?,
            occurred_at: parse_timestamp(read_column(row, "initial_status_occurred_at")?)?,
        },
        status_events,
        created_at: parse_timestamp(read_column(row, "created_at")?)?,
    })
}

pub(crate) fn map_llm_action_status_event_row(row: &SqliteRow) -> InfrastructureResult<LlmActionStatusEvent> {
    Ok(LlmActionStatusEvent {
        id: read_column(row, "id")?,
        llm_action_id: read_column(row, "llm_action_id")?,
        sequence_number: read_u32(row, "sequence_number")?,
        status: parse_action_status(read_column(row, "status")?)?,
        payload: read_payload(row, "payload_json")?,
        occurred_at: parse_timestamp(read_column(row, "occurred_at")?)?,
    })
}

fn read_payload(row: &SqliteRow, column: &str) -> InfrastructureResult<Option<serde_json::Value>> {
    read_column::<Option<&str>>(row, column)?
        .map(|payload| {
            serde_json::from_str(payload).map_err(|source| corrupt_json("invalid stored LLM action payload", source))
        })
        .transpose()
}

fn corrupt_json(operation: &str, source: serde_json::Error) -> InfrastructureError {
    InfrastructureError::from_database_error(InfrastructureErrorKind::CorruptDatabaseValue, operation, source)
}
