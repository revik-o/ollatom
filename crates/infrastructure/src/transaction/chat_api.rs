use super::InfrastructureTransaction;
use super::store::{
    BooleanEntitySetting, UsageEntitySetting, create_chat, delete_chat_by_id, get_chat_by_id, get_chats_list,
    update_chat,
};
use crate::{Chat, ChatId, ChatInitializationParameters, ChatUpdateOptions, InfrastructureResult, ProjectId};

impl InfrastructureTransaction {
    pub async fn get_chat_by_id(&mut self, chat_id: impl Into<ChatId>) -> InfrastructureResult<Option<Chat>> {
        execute_operation!(self, transaction, { get_chat_by_id(transaction, chat_id.into()).await })
    }

    pub async fn get_chats_list(&mut self, project_id: impl Into<ProjectId>) -> InfrastructureResult<Vec<Chat>> {
        execute_operation!(self, transaction, {
            get_chats_list(transaction, project_id.into()).await
        })
    }

    pub async fn create_chat(
        &mut self,
        chat_name: impl Into<String>,
        project_id: impl Into<ProjectId>,
        initialization_parameters: ChatInitializationParameters,
    ) -> InfrastructureResult<Chat> {
        execute_operation!(self, transaction, {
            create_chat(
                transaction,
                chat_name.into(),
                project_id.into(),
                initialization_parameters,
            )
            .await
        })
    }

    pub async fn update_chat(&mut self, update_options: ChatUpdateOptions) -> InfrastructureResult<Option<Chat>> {
        execute_operation!(self, transaction, { update_chat(transaction, update_options).await })
    }

    pub async fn delete_chat(&mut self, chat_id: impl Into<ChatId>) -> InfrastructureResult<Option<Chat>> {
        execute_operation!(self, transaction, {
            delete_chat_by_id(transaction, chat_id.into()).await
        })
    }

    pub async fn set_llm_thinking_for_chat(
        &mut self,
        is_enabled: bool,
        chat_id: impl Into<ChatId>,
    ) -> InfrastructureResult<bool> {
        self.set_boolean_setting(
            BooleanEntitySetting::ChatThinking,
            is_enabled,
            chat_id.into().as_bytes().to_vec(),
        )
        .await
    }

    pub async fn set_llm_context_optimization_for_chat(
        &mut self,
        is_enabled: bool,
        chat_id: impl Into<ChatId>,
    ) -> InfrastructureResult<bool> {
        self.set_boolean_setting(
            BooleanEntitySetting::ChatContextOptimization,
            is_enabled,
            chat_id.into().as_bytes().to_vec(),
        )
        .await
    }

    pub async fn set_cpu_usage_for_chat(
        &mut self,
        cpu_usage_percentage: u8,
        chat_id: impl Into<ChatId>,
    ) -> InfrastructureResult<bool> {
        self.set_usage_setting(
            UsageEntitySetting::ChatCpu,
            cpu_usage_percentage,
            chat_id.into().as_bytes().to_vec(),
        )
        .await
    }

    pub async fn set_gpu_usage_for_chat(
        &mut self,
        gpu_usage_percentage: u8,
        chat_id: impl Into<ChatId>,
    ) -> InfrastructureResult<bool> {
        self.set_usage_setting(
            UsageEntitySetting::ChatGpu,
            gpu_usage_percentage,
            chat_id.into().as_bytes().to_vec(),
        )
        .await
    }
}
