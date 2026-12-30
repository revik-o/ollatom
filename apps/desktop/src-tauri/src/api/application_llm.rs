use crate::api::application_startup::StartupState;
use application::{
    LlmModelSummary, ModelId, ModelReasoningCapabilities, ModelScope, ProviderId, list_models,
    model_reasoning_capabilities,
};
use tauri::{State, command};

#[command]
pub(crate) async fn list_local_models(startup: State<'_, StartupState>) -> Result<Vec<LlmModelSummary>, String> {
    list_models(startup.resources().await?.runtime()?, ModelScope::Local).await
}

#[command]
pub(crate) async fn get_model_reasoning_capabilities(
    startup: State<'_, StartupState>,
    provider: ProviderId,
    model: ModelId,
) -> Result<ModelReasoningCapabilities, String> {
    model_reasoning_capabilities(startup.resources().await?.runtime()?, provider, model).await
}
