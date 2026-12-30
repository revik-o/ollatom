use super::*;
use serde_json::to_string as to_json_string;
use sqlx::{query, query_scalar};

pub(crate) async fn insert_llm_action(
    database_transaction: &mut Transaction<'static, Sqlite>,
    message_id: MessageId,
    summary: Option<String>,
    details: LlmActionDetails,
    initial_status_event_input: LlmActionStatusEventInput,
    status_event_inputs: Vec<LlmActionStatusEventInput>,
) -> InfrastructureResult<LlmAction> {
    details
        .validate()
        .map_err(|message| InfrastructureError::new(InfrastructureErrorKind::EntityValidationFailed, message))?;

    if let Some(summary) = &summary {
        validate_nonblank_value("action summary", summary)?;
    }

    validate_action_status_event_sequence(&initial_status_event_input, &status_event_inputs)?;

    let sequence_number: i64 =
        query_scalar("SELECT COALESCE(MAX(sequence_number), 0) + 1 FROM llm_actions WHERE message_id = ?")
            .bind(message_id)
            .fetch_one(&mut **database_transaction)
            .await
            .map_err(|source| database_operation_error("failed to allocate LLM action sequence", source))?;

    let llm_action_id = LlmActionId::new();
    let sequence_number = u32::try_from(sequence_number).map_err(|source| {
        InfrastructureError::new(
            InfrastructureErrorKind::CorruptDatabaseValue,
            format!("allocated LLM action sequence is outside the u32 range: {source}"),
        )
    })?;

    let created_at = OffsetDateTime::now_utc();
    let created_at_text = format_timestamp(created_at)?;
    let initial_status_occurred_at = created_at;
    let initial_status_occurred_at_text = &created_at_text;
    let initial_status_payload_json = initial_status_event_input
        .payload
        .as_ref()
        .map(serialize_json)
        .transpose()?;

    let action_details_json = serialize_action_details(&details)?;

    query(
        "INSERT INTO llm_actions (id, message_id, sequence_number, action_kind, action_details_json, summary, initial_status, initial_status_payload_json, initial_status_occurred_at, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(llm_action_id)
    .bind(message_id)
    .bind(i64::from(sequence_number))
    .bind(action_kind_text(&details))
    .bind(action_details_json)
    .bind(&summary)
    .bind(action_status_text(initial_status_event_input.status))
    .bind(initial_status_payload_json)
    .bind(initial_status_occurred_at_text)
    .bind(&created_at_text)
    .execute(&mut **database_transaction)
    .await
    .map_err(|source| database_operation_error("failed to insert LLM action", source))?;

    let mut status_events = Vec::with_capacity(status_event_inputs.len());

    for (position, status_event_input) in status_event_inputs.into_iter().enumerate() {
        let sequence_number = u32::try_from(position)
            .ok()
            .and_then(|position| position.checked_add(2))
            .ok_or_else(|| {
                InfrastructureError::new(
                    InfrastructureErrorKind::EntityValidationFailed,
                    "LLM action status event sequence exceeds the u32 range",
                )
            })?;

        status_events.push(
            insert_action_status_event(database_transaction, llm_action_id, sequence_number, status_event_input).await?,
        );
    }

    Ok(LlmAction {
        id: llm_action_id,
        message_id,
        sequence_number,
        summary,
        details,
        initial_status: LlmActionInitialStatus {
            status: initial_status_event_input.status,
            payload: initial_status_event_input.payload,
            occurred_at: initial_status_occurred_at,
        },
        status_events,
        created_at,
    })
}

fn serialize_action_details(action_details: &LlmActionDetails) -> InfrastructureResult<String> {
    to_json_string(action_details).map_err(|source| {
        InfrastructureError::from_database_error(
            InfrastructureErrorKind::EntityValidationFailed,
            "failed to serialize LLM action details",
            source,
        )
    })
}
