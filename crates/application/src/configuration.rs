use infrastructure::{YamlConfigurationStore, open_or_create_yaml_configuration_store};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

pub const APPLICATION_CONFIGURATION_FILE_NAME: &str = "application.yaml";

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ApplicationConfigurationUpdateStatus {
    Success,
}

pub struct ApplicationConfiguration(YamlConfigurationStore);

impl ApplicationConfiguration {
    pub async fn open(directory: &Path) -> Result<Self, String> {
        open_or_create_yaml_configuration_store(APPLICATION_CONFIGURATION_FILE_NAME, directory)
            .await
            .map(Self)
            .map_err(|error| error.to_string())
    }

    pub async fn get(&self, key: &str) -> Result<Value, String> {
        self.0
            .read_parameter(key)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| format!("application configuration key '{key}' does not exist"))
    }

    pub async fn set(&self, key: String, value: Value) -> Result<ApplicationConfigurationUpdateStatus, String> {
        let value = validate_application_configuration_value(value)?;
        let commit_status = self
            .0
            .add_parameter(key, value)
            .map_err(|error| error.to_string())?
            .commit()
            .map_err(|error| error.to_string())?
            .wait()
            .await;

        match commit_status {
            infrastructure::ConfigurationCommitStatus::Succeeded => Ok(ApplicationConfigurationUpdateStatus::Success),
            infrastructure::ConfigurationCommitStatus::Pending => {
                Err("application configuration update is still pending".to_owned())
            }
            infrastructure::ConfigurationCommitStatus::Failed(message) => Err(message),
        }
    }
}

pub fn validate_application_configuration_value(value: Value) -> Result<Value, String> {
    if value.is_string() || value.is_number() {
        return Ok(value);
    }

    Err("application configuration values must be strings or numbers".to_owned())
}
