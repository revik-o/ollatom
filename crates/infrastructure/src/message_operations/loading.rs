use super::*;

pub(crate) async fn load_message_by_id(
    database_transaction: &mut Transaction<'static, Sqlite>,
    message_id: MessageId,
) -> InfrastructureResult<Option<Message>> {
    let database_row = sqlx::query(concat!("SELECT ", message_columns!(), " FROM messages WHERE id = ?"))
        .bind(message_id)
        .fetch_optional(&mut **database_transaction)
        .await
        .map_err(|source| database_operation_error("failed to get message by ID", source))?;

    let Some(database_row) = database_row else {
        return Ok(None);
    };

    let attachments = load_attachments(database_transaction, message_id).await?;

    map_message_row(&database_row, attachments).map(Some)
}

pub(crate) async fn load_attachments(
    database_transaction: &mut Transaction<'static, Sqlite>,
    message_id: MessageId,
) -> InfrastructureResult<Vec<Attachment>> {
    let database_rows = sqlx::query(
        "SELECT id, message_id, position, file_name, media_type, byte_length, content_sha256, storage_reference, metadata_json, created_at FROM attachments WHERE message_id = ? ORDER BY position",
    )
    .bind(message_id)
    .fetch_all(&mut **database_transaction)
    .await
    .map_err(|source| database_operation_error("failed to load message attachments", source))?;

    database_rows.iter().map(map_attachment_row).collect()
}

pub(crate) async fn load_chat_history(
    database_transaction: &mut Transaction<'static, Sqlite>,
    chat_id: ChatId,
) -> InfrastructureResult<Vec<Message>> {
    let message_rows = sqlx::query(concat!(
        "SELECT ",
        message_columns!(),
        " FROM messages WHERE chat_id = ? AND validity = 'active' ORDER BY sequence_number"
    ))
    .bind(chat_id)
    .fetch_all(&mut **database_transaction)
    .await
    .map_err(|source| database_operation_error("failed to get chat history", source))?;

    let attachment_rows = sqlx::query(
        "SELECT attachments.* FROM attachments JOIN messages ON messages.id = attachments.message_id WHERE messages.chat_id = ? AND messages.validity = 'active' ORDER BY attachments.message_id, attachments.position"
    )
        .bind(chat_id)
        .fetch_all(&mut **database_transaction).await
        .map_err(|source| database_operation_error("failed to get chat attachments", source))?;
    let mut attachments_by_message = std::collections::BTreeMap::<MessageId, Vec<Attachment>>::new();

    for row in &attachment_rows {
        let attachment = map_attachment_row(row)?;
        attachments_by_message
            .entry(attachment.message_id)
            .or_default()
            .push(attachment);
    }
    message_rows
        .iter()
        .map(|row| {
            let mut message = map_message_row(row, Vec::new())?;
            message.attachments = attachments_by_message.remove(&message.id).unwrap_or_default();
            Ok(message)
        })
        .collect()
}

pub(crate) async fn load_llm_action_by_id(
    database_transaction: &mut Transaction<'static, Sqlite>,
    action_id: LlmActionId,
) -> InfrastructureResult<Option<LlmAction>> {
    let action_row = sqlx::query("SELECT * FROM llm_actions WHERE id = ?")
        .bind(action_id)
        .fetch_optional(&mut **database_transaction)
        .await
        .map_err(|source| database_operation_error("failed to get LLM action", source))?;
        
    let Some(action_row) = action_row else {
        return Ok(None);
    };

    let event_rows = sqlx::query("SELECT * FROM action_status_events WHERE llm_action_id = ? ORDER BY sequence_number")
        .bind(action_id)
        .fetch_all(&mut **database_transaction)
        .await
        .map_err(|source| database_operation_error("failed to get LLM action status events", source))?;

    let status_events = event_rows
        .iter()
        .map(crate::mapping::map_llm_action_status_event_row)
        .collect::<InfrastructureResult<Vec<_>>>()?;

    crate::mapping::map_llm_action_row(&action_row, status_events).map(Some)
}

pub(crate) async fn load_llm_actions_for_message(
    database_transaction: &mut Transaction<'static, Sqlite>,
    message_id: MessageId,
) -> InfrastructureResult<Vec<LlmAction>> {
    let action_rows = sqlx::query("SELECT * FROM llm_actions WHERE message_id = ? ORDER BY sequence_number")
        .bind(message_id)
        .fetch_all(&mut **database_transaction)
        .await
        .map_err(|source| database_operation_error("failed to get LLM actions", source))?;

    let event_rows = sqlx::query("SELECT action_status_events.* FROM action_status_events JOIN llm_actions ON llm_actions.id = action_status_events.llm_action_id WHERE llm_actions.message_id = ? ORDER BY llm_action_id, action_status_events.sequence_number")
        .bind(message_id)
        .fetch_all(&mut **database_transaction).await
        .map_err(|source| database_operation_error("failed to get LLM action status events", source))?;

    let mut events_by_action = std::collections::BTreeMap::<LlmActionId, Vec<LlmActionStatusEvent>>::new();

    for row in &event_rows {
        let event = crate::mapping::map_llm_action_status_event_row(row)?;
        events_by_action.entry(event.llm_action_id).or_default().push(event);
    }

    action_rows
        .iter()
        .map(|row| {
            let mut action = crate::mapping::map_llm_action_row(row, Vec::new())?;
            action.status_events = events_by_action.remove(&action.id).unwrap_or_default();
            Ok(action)
        })
        .collect()
}
