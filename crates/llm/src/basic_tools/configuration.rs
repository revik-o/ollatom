use super::BasicToolDomains;
use crate::LlmError;
use filesystem::{WorkspaceDirectory, default_excluded_directories, is_valid_entry_name};
use os::SandboxedCommandOptions;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::sync::Mutex;

#[derive(Clone)]
#[must_use]
pub struct BasicToolConfiguration {
    pub(super) root_directory: PathBuf,
    pub(super) workspace_directory: Option<WorkspaceDirectory>,
    pub(super) maximum_file_size: u64,
    pub(super) file_mutation_lock: Arc<Mutex<()>>,
    pub(super) command_timeout: Duration,
    pub(super) maximum_command_output_bytes: usize,
    pub(super) command_options: SandboxedCommandOptions,
    pub(super) excluded_directory_names: BTreeSet<String>,
}

impl BasicToolConfiguration {
    pub fn new(root_directory: impl Into<PathBuf>) -> Self {
        Self {
            root_directory: root_directory.into(),
            workspace_directory: None,
            maximum_file_size: 4 * 1024 * 1024,
            file_mutation_lock: Default::default(),
            command_timeout: Duration::from_mins(15),
            maximum_command_output_bytes: 8192,
            command_options: SandboxedCommandOptions::default(),
            excluded_directory_names: default_excluded_directories(),
        }
    }

    #[must_use]
    pub fn root_directory(&self) -> &Path {
        &self.root_directory
    }

    pub fn maximum_file_size(mut self, maximum_file_size: u64) -> Self {
        self.maximum_file_size = maximum_file_size;
        self
    }

    pub fn maximum_command_output_bytes(mut self, maximum_command_output_bytes: usize) -> Self {
        self.maximum_command_output_bytes = maximum_command_output_bytes;
        self
    }

    pub fn command_timeout(mut self, command_timeout: Duration) -> Self {
        self.command_timeout = command_timeout;
        self
    }

    pub fn sandboxed_command_options(mut self, command_options: SandboxedCommandOptions) -> Self {
        self.command_options = command_options;
        self
    }

    pub fn exclude_directory(mut self, directory_name: impl Into<String>) -> Self {
        self.excluded_directory_names.insert(directory_name.into());
        self
    }

    pub fn clear_excluded_directories(mut self) -> Self {
        self.excluded_directory_names.clear();
        self
    }

    pub(super) fn excluded_directory_names(&self) -> &BTreeSet<String> {
        &self.excluded_directory_names
    }

    pub(super) fn workspace_directory(&self) -> &WorkspaceDirectory {
        self.workspace_directory
            .as_ref()
            .expect("basic tool configuration must be initialized during registration")
    }

    pub(super) fn validate(&self, domains: BasicToolDomains) -> Result<(), LlmError> {
        if !self.root_directory.is_absolute() {
            return Err(LlmError::InvalidRequest(
                "basic tool root must be an absolute path".into(),
            ));
        }

        if domains.contains(BasicToolDomains::FILESYSTEM) && self.maximum_file_size == 0 {
            return Err(LlmError::InvalidRequest(
                "basic tool maximum file size must be greater than zero".into(),
            ));
        }

        if domains.contains(BasicToolDomains::COMMAND) && self.maximum_command_output_bytes == 0 {
            return Err(LlmError::InvalidRequest(
                "maximum command output bytes must be positive".into(),
            ));
        }

        if domains.contains(BasicToolDomains::COMMAND) && self.command_timeout.is_zero() {
            return Err(LlmError::InvalidRequest(
                "basic tool command timeout must be greater than zero".into(),
            ));
        }

        if domains.contains(BasicToolDomains::COMMAND)
            && self
                .command_options
                .executable_search_directories
                .iter()
                .chain(self.command_options.additional_read_only_directories.iter())
                .any(|directory| !directory.is_absolute() || !directory.is_dir())
        {
            return Err(LlmError::InvalidRequest(
                "sandbox command directories must be absolute existing directories".into(),
            ));
        }

        if domains.contains(BasicToolDomains::FILESYSTEM)
            && self
                .excluded_directory_names
                .iter()
                .any(|directory_name| !is_valid_entry_name(directory_name))
        {
            return Err(LlmError::InvalidRequest(
                "excluded directories must be non-empty names without path separators".into(),
            ));
        }

        Ok(())
    }
}
