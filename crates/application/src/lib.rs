mod configuration;
mod models;
mod search;

pub use configuration::*;
pub use models::*;
pub use search::*;

use ai_providers::BuiltInProviders;
use infrastructure::Infrastructure;
use llm::LlmRuntime;
use std::path::Path;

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
        let runtime = tokio::task::spawn_blocking(|| BuiltInProviders::defaults()?.build())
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
