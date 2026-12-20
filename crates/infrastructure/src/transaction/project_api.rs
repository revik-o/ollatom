use super::InfrastructureTransaction;
use super::store::{
    BooleanEntitySetting, UsageEntitySetting, create_project, delete_project_by_id, get_project_by_id,
    get_project_by_name, get_project_by_path, get_projects_list, update_project,
};
use crate::{InfrastructureResult, Project, ProjectId, ProjectInitializationParameters, ProjectUpdateOptions};
use std::path::Path;

impl InfrastructureTransaction {
    pub async fn get_projects_list(&mut self) -> InfrastructureResult<Vec<Project>> {
        let result = get_projects_list(self.database_transaction_mut()?).await;
        self.record_operation_result(result)
    }

    pub async fn create_project(
        &mut self,
        project_name: impl Into<String>,
        project_path: impl AsRef<Path>,
        initialization_parameters: ProjectInitializationParameters,
    ) -> InfrastructureResult<Project> {
        let operation_result = create_project(
            self.database_transaction_mut()?,
            project_name.into(),
            project_path.as_ref(),
            initialization_parameters,
        )
        .await;

        self.record_operation_result(operation_result)
    }

    pub async fn get_project_by_id(
        &mut self,
        project_id: impl Into<ProjectId>,
    ) -> InfrastructureResult<Option<Project>> {
        let operation_result = get_project_by_id(self.database_transaction_mut()?, project_id.into()).await;

        self.record_operation_result(operation_result)
    }

    pub async fn get_project_by_name(&mut self, project_name: &str) -> InfrastructureResult<Option<Project>> {
        let operation_result = get_project_by_name(self.database_transaction_mut()?, project_name).await;

        self.record_operation_result(operation_result)
    }

    pub async fn get_project_by_path(
        &mut self,
        project_path: impl AsRef<Path>,
    ) -> InfrastructureResult<Option<Project>> {
        let operation_result = get_project_by_path(self.database_transaction_mut()?, project_path.as_ref()).await;

        self.record_operation_result(operation_result)
    }

    pub async fn update_project(
        &mut self,
        update_options: ProjectUpdateOptions,
    ) -> InfrastructureResult<Option<Project>> {
        let operation_result = update_project(self.database_transaction_mut()?, update_options).await;

        self.record_operation_result(operation_result)
    }

    pub async fn delete_project(&mut self, project_id: impl Into<ProjectId>) -> InfrastructureResult<Option<Project>> {
        let operation_result = delete_project_by_id(self.database_transaction_mut()?, project_id.into()).await;

        self.record_operation_result(operation_result)
    }

    pub async fn set_llm_thinking_for_project(
        &mut self,
        is_enabled: bool,
        project_id: impl Into<ProjectId>,
    ) -> InfrastructureResult<bool> {
        self.set_boolean_setting(
            BooleanEntitySetting::ProjectThinking,
            is_enabled,
            project_id.into().as_bytes().to_vec(),
        )
        .await
    }

    pub async fn set_llm_context_optimization_for_project(
        &mut self,
        is_enabled: bool,
        project_id: impl Into<ProjectId>,
    ) -> InfrastructureResult<bool> {
        self.set_boolean_setting(
            BooleanEntitySetting::ProjectContextOptimization,
            is_enabled,
            project_id.into().as_bytes().to_vec(),
        )
        .await
    }

    pub async fn set_cpu_usage_for_project(
        &mut self,
        cpu_usage_percentage: u8,
        project_id: impl Into<ProjectId>,
    ) -> InfrastructureResult<bool> {
        self.set_usage_setting(
            UsageEntitySetting::ProjectCpu,
            cpu_usage_percentage,
            project_id.into().as_bytes().to_vec(),
        )
        .await
    }

    pub async fn set_gpu_usage_for_project(
        &mut self,
        gpu_usage_percentage: u8,
        project_id: impl Into<ProjectId>,
    ) -> InfrastructureResult<bool> {
        self.set_usage_setting(
            UsageEntitySetting::ProjectGpu,
            gpu_usage_percentage,
            project_id.into().as_bytes().to_vec(),
        )
        .await
    }
}
