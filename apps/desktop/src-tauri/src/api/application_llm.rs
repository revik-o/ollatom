use crate::api::application_startup::StartupState;
use application::{LlmModelSummary, ModelId, ModelReasoningCapabilities, ModelScope, ProviderId};
use tauri::State;

#[tauri::command]
pub(crate) async fn list_local_models(startup: State<'_, StartupState>) -> Result<Vec<LlmModelSummary>, String> {
    application::list_models(startup.resources().await?.runtime()?, ModelScope::Local).await
}

#[tauri::command]
pub(crate) async fn get_model_reasoning_capabilities(
    startup: State<'_, StartupState>,
    provider: ProviderId,
    model: ModelId,
) -> Result<ModelReasoningCapabilities, String> {
    application::model_reasoning_capabilities(startup.resources().await?.runtime()?, provider, model).await
}
