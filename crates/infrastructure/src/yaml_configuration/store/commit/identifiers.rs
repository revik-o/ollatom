use super::super::super::YamlConfigurationError;
use super::super::ConfigurationCommitIdentifier;
use filesystem::allocate_monotonic_identifier;
use std::path::Path;
use std::sync::atomic::AtomicU64;

static NEXT_CONFIGURATION_COMMIT_IDENTIFIER: AtomicU64 = AtomicU64::new(1);

impl ConfigurationCommitIdentifier {
    pub fn is_valid(self) -> bool {
        self.0 != 0
    }

    pub fn as_u64(self) -> u64 {
        self.0
    }
}
pub(crate) fn next_configuration_commit_identifier(
    file_path: &Path,
) -> Result<ConfigurationCommitIdentifier, YamlConfigurationError> {
    allocate_configuration_commit_identifier(&NEXT_CONFIGURATION_COMMIT_IDENTIFIER, file_path)
}

pub(crate) fn allocate_configuration_commit_identifier(
    next_identifier: &AtomicU64,
    file_path: &Path,
) -> Result<ConfigurationCommitIdentifier, YamlConfigurationError> {
    allocate_monotonic_identifier(next_identifier)
        .map(ConfigurationCommitIdentifier)
        .ok_or_else(|| YamlConfigurationError::ConfigurationCommitIdentifierExhausted {
            path: file_path.to_owned(),
        })
}
