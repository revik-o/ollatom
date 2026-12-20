use super::super::YamlConfigurationError;
use super::{
    ConfigurationCommitHandle, ConfigurationCommitIdentifier, ConfigurationCommitRegistry, ConfigurationCommitStatus,
};
use filesystem::CommitCompletion;
use std::path::Path;
use tokio::sync::watch;

pub(crate) mod identifiers;

pub(super) use identifiers::next_configuration_commit_identifier;
pub(crate) const MAX_UNACKNOWLEDGED_CONFIGURATION_COMMITS: usize = 1_024;

impl ConfigurationCommitHandle {
    pub fn operation_identifier(&self) -> ConfigurationCommitIdentifier {
        self.operation_identifier
    }

    pub fn status(&self) -> ConfigurationCommitStatus {
        self.completion.status()
    }

    pub async fn wait(self) -> ConfigurationCommitStatus {
        let status = self.completion.wait().await;

        self.coordinator
            .commit_registry
            .acknowledge_identifier(self.operation_identifier);

        status
    }
}
impl ConfigurationCommitRegistry {
    pub(crate) fn register(
        &self,
        file_path: &Path,
    ) -> Result<
        (
            ConfigurationCommitIdentifier,
            watch::Sender<ConfigurationCommitStatus>,
            CommitCompletion,
        ),
        YamlConfigurationError,
    > {
        let mut statuses = self.statuses.lock().map_err(|_| YamlConfigurationError::Coordination {
            path: file_path.to_owned(),
            source: std::io::Error::other("commit result registry is poisoned"),
        })?;

        if statuses.len() >= MAX_UNACKNOWLEDGED_CONFIGURATION_COMMITS {
            return Err(YamlConfigurationError::ConfigurationCommitRegistryFull {
                path: file_path.to_owned(),
                capacity: MAX_UNACKNOWLEDGED_CONFIGURATION_COMMITS,
            });
        }

        let operation_identifier = next_configuration_commit_identifier(file_path)?;
        let (completion_sender, completion_receiver) =
            CommitCompletion::channel("configuration commit task disconnected");

        statuses.insert(operation_identifier, completion_receiver.clone());

        Ok((operation_identifier, completion_sender, completion_receiver))
    }

    pub(super) fn status(
        &self,
        operation_identifier: ConfigurationCommitIdentifier,
        file_path: &Path,
    ) -> Result<Option<ConfigurationCommitStatus>, YamlConfigurationError> {
        let statuses = self.statuses.lock().map_err(|_| YamlConfigurationError::Coordination {
            path: file_path.to_owned(),
            source: std::io::Error::other("commit result registry is poisoned"),
        })?;

        Ok(statuses.get(&operation_identifier).map(CommitCompletion::status))
    }

    pub(crate) fn acknowledge(
        &self,
        operation_identifier: ConfigurationCommitIdentifier,
        file_path: &Path,
    ) -> Result<Option<ConfigurationCommitStatus>, YamlConfigurationError> {
        let mut statuses = self.statuses.lock().map_err(|_| YamlConfigurationError::Coordination {
            path: file_path.to_owned(),
            source: std::io::Error::other("commit result registry is poisoned"),
        })?;

        let Some(status) = statuses.get(&operation_identifier).map(CommitCompletion::status) else {
            return Ok(None);
        };

        if status != ConfigurationCommitStatus::Pending {
            statuses.remove(&operation_identifier);
        }

        Ok(Some(status))
    }

    pub(super) fn acknowledge_identifier(&self, operation_identifier: ConfigurationCommitIdentifier) {
        let Ok(mut statuses) = self.statuses.lock() else {
            return;
        };
        let is_resolved = statuses
            .get(&operation_identifier)
            .is_some_and(|receiver| receiver.status() != ConfigurationCommitStatus::Pending);

        if is_resolved {
            statuses.remove(&operation_identifier);
        }
    }
}
