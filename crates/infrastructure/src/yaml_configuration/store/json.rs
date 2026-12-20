use super::super::YamlConfigurationError;
use super::super::document::{
    read_configuration_document, read_value_from_configuration_document, validate_configuration_key,
};
use super::{
    ConfigurationCommitHandle, ConfigurationCommitIdentifier, ConfigurationCommitStatus, YamlConfigurationStore,
    YamlConfigurationUpdate,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

impl YamlConfigurationStore {
    pub fn file_path(&self) -> &Path {
        &self.file.file_path
    }

    pub fn create_update(&self) -> YamlConfigurationUpdate {
        YamlConfigurationUpdate {
            configuration_store: self.clone(),
            parameters: BTreeMap::new(),
        }
    }

    pub fn add_parameter(
        &self,
        configuration_key: impl Into<String>,
        configuration_value: impl Into<Value>,
    ) -> Result<YamlConfigurationUpdate, YamlConfigurationError> {
        self.create_update()
            .add_parameter(configuration_key, configuration_value)
    }

    pub async fn read_parameter(&self, configuration_key: &str) -> Result<Option<Value>, YamlConfigurationError> {
        validate_configuration_key(configuration_key)?;
        let _coordinator_guard = self.file.coordinator.mutation_lock.lock().await;
        let configuration_document = read_configuration_document(&self.file.file_pointer).await?;

        Ok(read_value_from_configuration_document(
            &configuration_document,
            configuration_key,
        ))
    }

    pub fn commit_status(
        &self,
        operation_identifier: ConfigurationCommitIdentifier,
    ) -> Option<ConfigurationCommitStatus> {
        self.file.commit_status(operation_identifier)
    }

    pub fn acknowledge_commit(
        &self,
        operation_identifier: ConfigurationCommitIdentifier,
    ) -> Option<ConfigurationCommitStatus> {
        self.file.acknowledge_commit(operation_identifier)
    }
}
impl YamlConfigurationUpdate {
    pub fn add_parameter(
        mut self,
        configuration_key: impl Into<String>,
        configuration_value: impl Into<Value>,
    ) -> Result<Self, YamlConfigurationError> {
        let configuration_key = configuration_key.into();

        validate_configuration_key(&configuration_key)?;

        self.parameters.insert(configuration_key, configuration_value.into());

        Ok(self)
    }

    pub fn commit(self) -> Result<ConfigurationCommitHandle, YamlConfigurationError> {
        let configuration_file = self.configuration_store.file.clone();
        self.configuration_store
            .file
            .start_commit(async move { configuration_file.apply_parameters(self.parameters).await })
    }
}
