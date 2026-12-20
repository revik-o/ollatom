use super::InfrastructureTransaction;
use crate::{
    AttachmentInput, ChatId, InfrastructureResult, LlmAction, LlmActionDetails, LlmActionInput,
    LlmActionStatusEventInput, Message, MessageId,
};

impl InfrastructureTransaction {
    pub async fn get_message_by_id(
        &mut self,
        message_id: impl Into<MessageId>,
    ) -> InfrastructureResult<Option<Message>> {
        execute_operation!(self, transaction, {
            crate::message_operations::load_message_by_id(transaction, message_id.into()).await
        })
    }

    pub async fn get_chat_history(&mut self, chat_id: impl Into<ChatId>) -> InfrastructureResult<Vec<Message>> {
        execute_operation!(self, transaction, {
            crate::message_operations::load_chat_history(transaction, chat_id.into()).await
        })
    }

    pub async fn get_llm_action_by_id(
        &mut self,
        action_id: impl Into<crate::LlmActionId>,
    ) -> InfrastructureResult<Option<LlmAction>> {
        execute_operation!(self, transaction, {
            crate::message_operations::load_llm_action_by_id(transaction, action_id.into()).await
        })
    }

    pub async fn get_llm_actions_for_message(
        &mut self,
        message_id: impl Into<MessageId>,
    ) -> InfrastructureResult<Vec<LlmAction>> {
        execute_operation!(self, transaction, {
            crate::message_operations::load_llm_actions_for_message(transaction, message_id.into()).await
        })
    }

    pub async fn add_message_from_user(
        &mut self,
        message_contents: impl Into<String>,
        attachments: Vec<AttachmentInput>,
        chat_id: impl Into<ChatId>,
    ) -> InfrastructureResult<Message> {
        execute_operation!(self, transaction, {
            crate::message_operations::add_message_from_user(
                transaction,
                message_contents.into(),
                attachments,
                chat_id.into(),
            )
            .await
        })
    }

    pub async fn add_message_from_llm(
        &mut self,
        message_contents: impl Into<String>,
        actions: Vec<LlmActionInput>,
        user_message_id: impl Into<MessageId>,
        chat_id: impl Into<ChatId>,
    ) -> InfrastructureResult<Message> {
        execute_operation!(self, transaction, {
            crate::message_operations::add_message_from_llm(
                transaction,
                message_contents.into(),
                actions,
                chat_id.into(),
                user_message_id.into(),
            )
            .await
        })
    }

    pub async fn edit_message_from_user(
        &mut self,
        new_message_contents: impl Into<String>,
        message_id: impl Into<MessageId>,
    ) -> InfrastructureResult<Option<Message>> {
        execute_operation!(self, transaction, {
            crate::message_operations::edit_message_from_user(
                transaction,
                new_message_contents.into(),
                message_id.into(),
            )
            .await
        })
    }

    pub async fn delete_message_from_user(
        &mut self,
        message_id: impl Into<MessageId>,
    ) -> InfrastructureResult<Option<Message>> {
        execute_operation!(self, transaction, {
            crate::message_operations::delete_message_from_user(transaction, message_id.into()).await
        })
    }

    pub async fn begin_llm_message_by_chat_id_and_user_message_id(
        &mut self,
        chat_id: impl Into<ChatId>,
        user_message_id: impl Into<MessageId>,
    ) -> InfrastructureResult<Message> {
        execute_operation!(self, transaction, {
            crate::message_operations::begin_llm_message(transaction, chat_id.into(), user_message_id.into()).await
        })
    }

    pub async fn add_llm_action_to_message_by_id(
        &mut self,
        message_id: impl Into<MessageId>,
        summary: Option<String>,
        action_details: LlmActionDetails,
        initial_status_event: LlmActionStatusEventInput,
    ) -> InfrastructureResult<LlmAction> {
        execute_operation!(self, transaction, {
            crate::message_operations::add_llm_action_to_message(
                transaction,
                message_id.into(),
                summary,
                action_details,
                initial_status_event,
            )
            .await
        })
    }

    pub async fn append_llm_action_status_event(
        &mut self,
        llm_action_id: impl Into<crate::LlmActionId>,
        status_event: LlmActionStatusEventInput,
    ) -> InfrastructureResult<crate::LlmActionStatusEvent> {
        execute_operation!(self, transaction, {
            crate::message_operations::append_llm_action_status_event(transaction, llm_action_id.into(), status_event)
                .await
        })
    }

    pub async fn complete_llm_message_by_id(
        &mut self,
        message_id: impl Into<MessageId>,
        completed_message_contents: impl Into<String>,
    ) -> InfrastructureResult<Option<Message>> {
        execute_operation!(self, transaction, {
            crate::message_operations::complete_llm_message(
                transaction,
                message_id.into(),
                completed_message_contents.into(),
            )
            .await
        })
    }

    pub async fn mark_llm_message_as_failed_by_id(
        &mut self,
        message_id: impl Into<MessageId>,
        failure_message_contents: impl Into<String>,
    ) -> InfrastructureResult<Option<Message>> {
        execute_operation!(self, transaction, {
            crate::message_operations::finish_llm_message_unsuccessfully(
                transaction,
                message_id.into(),
                crate::LlmMessageState::Failed,
                failure_message_contents.into(),
            )
            .await
        })
    }

    pub async fn mark_llm_message_as_cancelled_by_id(
        &mut self,
        message_id: impl Into<MessageId>,
    ) -> InfrastructureResult<Option<Message>> {
        execute_operation!(self, transaction, {
            crate::message_operations::finish_llm_message_unsuccessfully(
                transaction,
                message_id.into(),
                crate::LlmMessageState::Cancelled,
                String::new(),
            )
            .await
        })
    }
}
