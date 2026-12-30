mod configuration;
mod models;
mod search;

use ai_providers::BuiltInProviders;
pub use configuration::{
    APPLICATION_CONFIGURATION_FILE_NAME, ApplicationConfiguration, ApplicationConfigurationUpdateStatus,
    validate_application_configuration_value,
};
use infrastructure::Infrastructure;
use llm::LlmRuntime;
pub use models::{
    LlmModelSummary, ModelId, ModelReasoningCapabilities, ModelScope, ProviderId, list_models,
    model_reasoning_capabilities,
};
pub use search::{FileSearchOutcome, FileSearchResult, WorkspaceSearch};
use std::path::Path;
use tokio::task::spawn_blocking;

pub const APPLICATION_DATABASE_FILE_NAME: &str = "ollatom.sqlite3";

pub struct AppContext {
    pub configuration: ApplicationConfiguration,
    pub infrastructure: Infrastructure,
    runtime: Result<LlmRuntime, String>,
}

impl AppContext {
    pub async fn initialize(configuration_directory: &Path, data_directory: &Path) -> Result<Self, String> {
        let configuration = ApplicationConfiguration::open(configuration_directory).await?;
        let infrastructure = Infrastructure::init(data_directory.join(APPLICATION_DATABASE_FILE_NAME))
            .await
            .map_err(|error| error.to_string())?;
        let runtime = spawn_blocking(|| BuiltInProviders::defaults()?.build())
            .await
            .map_err(|error| error.to_string())
            .and_then(|result| result.map_err(|error| error.to_string()));
        Ok(Self {
            configuration,
            infrastructure,
            runtime,
        })
    }

    pub fn runtime(&self) -> Result<&LlmRuntime, String> {
        self.runtime.as_ref().map_err(Clone::clone)
    }
}
