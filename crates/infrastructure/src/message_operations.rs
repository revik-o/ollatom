use crate::database::{database_operation_error, format_timestamp, validate_nonblank_value};
use crate::mapping::{map_attachment_row, map_message_row, serialize_json};
use crate::{
    Attachment, AttachmentId, AttachmentInput, ChatId, InfrastructureError, InfrastructureErrorKind,
    InfrastructureResult, LlmAction, LlmActionDetails, LlmActionId, LlmActionInitialStatus, LlmActionInput,
    LlmActionStatus, LlmActionStatusEvent, LlmActionStatusEventId, LlmActionStatusEventInput, LlmMessageState, Message,
    MessageId, MessageRoleMetadata, MessageValidity, UserMessageMetadata,
};
pub(crate) use action_details::insert_llm_action;
pub(crate) use action_journal::{
    add_llm_action_to_message, append_llm_action_status_event, cancel_unfinished_actions,
    cancel_unfinished_actions_in_active_suffix, ensure_all_actions_are_terminal, insert_action_status_event,
};
pub(crate) use attachments::insert_attachments;
pub(crate) use llm_messages::{
    add_message_from_llm, begin_llm_message, complete_llm_message, finish_llm_message_unsuccessfully,
};
pub(crate) use loading::{load_chat_history, load_llm_action_by_id, load_llm_actions_for_message, load_message_by_id};
pub(crate) use sequence_numbers::{
    allocate_next_active_message_sequence_number, allocate_next_llm_response_round_number,
};
use sqlx::{Row, Sqlite, Transaction};
use time::OffsetDateTime;
pub(crate) use user_messages::{add_message_from_user, delete_message_from_user, edit_message_from_user};
pub(crate) use validation::{
    action_kind_text, action_status_text, invalid_message_operation, llm_message_state_text, parse_action_status,
    validate_action_status_event_sequence, validate_action_status_transition, validate_attachment_inputs,
    validate_batch_action_status_events, validate_chat_exists, validate_in_progress_llm_message,
    validate_llm_reply_target, validate_message_contents_and_attachments,
};

macro_rules! message_columns {
    () => { "id, chat_id, sequence_number, role, contents, user_revision_group_id, user_revision_number, llm_reply_to_user_message_id, llm_response_round_number, llm_message_state, validity, created_at, updated_at, deprecated_at" };
}

mod action_details;
pub(crate) mod action_journal;
mod attachments;
mod llm_messages;
mod loading;
mod sequence_numbers;
mod user_messages;
mod validation;
