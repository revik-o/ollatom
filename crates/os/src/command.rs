use serde::{Deserialize, Serialize};

#[cfg(not(windows))]
use std::process::Stdio;

use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Arc, Mutex, OnceLock},
    task::{Context, Poll},
};
use thiserror::Error;

#[cfg(not(windows))]
use tokio::process::{Child, Command};

use tokio::{
    io::{AsyncRead, AsyncReadExt},
    sync::{Semaphore, mpsc, oneshot, watch},
    task::JoinHandle,
};

#[cfg(windows)]
#[path = "command_windows.rs"]
pub(crate) mod command_windows;

#[path = "command/api.rs"]
mod api;
#[path = "command/authorization.rs"]
mod authorization;
#[path = "command/background.rs"]
mod background;
#[path = "command/environment.rs"]
mod environment;
#[path = "command/execution.rs"]
mod execution;
#[path = "command/identity.rs"]
mod identity;
#[path = "command/monitor.rs"]
mod monitor;
#[path = "command/output.rs"]
mod output;
#[path = "command/process.rs"]
mod process;
#[path = "command/sandbox.rs"]
mod sandbox;

pub use api::{
    execute_command, execute_command_in_directory, execute_command_in_directory_with_arguments,
    execute_command_in_directory_with_arguments_and_options, parse_posix_command, prepare_sandboxed_command,
    prepare_sandboxed_command_with_options,
};
use authorization::{
    open_authorized_executable, open_authorized_workspace, open_directory_without_replacement,
    open_executable_without_replacement, resolve_trusted_executable, validate_authorization_identity,
    validate_pinned_executable_path, validate_pinned_workspace_path,
};
use environment::build_sanitized_environment;

#[cfg(windows)]
use environment::is_safe_environment_name;

pub use background::{BackgroundProcessHandle, BackgroundProcessSnapshot, start_background_command};
pub use execution::execute_sandboxed_command;

use identity::filesystem_identity;
use monitor::monitor_command;
use output::{append_output, command_semaphore, join_output_reader, output_drain_deadline, spawn_output_reader};

#[cfg(not(windows))]
use process::{configure_process_group, terminate_process_tree, terminate_remaining_descendants};

use process::{default_system_directories, trusted_executable_directories};
use sandbox::{build_sandbox_process, ensure_sandbox_backend_available};

const MAXIMUM_CONCURRENT_COMMAND_COUNT: usize = 4;
const MAXIMUM_STANDARD_OUTPUT_BYTES: usize = 8 * 1024 * 1024;
const MAXIMUM_STANDARD_ERROR_BYTES: usize = 8 * 1024 * 1024;

const MAXIMUM_COMBINED_OUTPUT_BYTES: usize = 16 * 1024 * 1024;

const OUTPUT_BUFFER_BYTE_COUNT: usize = 8192;
const OUTPUT_DRAIN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

#[non_exhaustive]
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CommandError {
    #[error("command must contain an executable")]
    EmptyCommand,
    #[error("command arguments could not be parsed")]
    InvalidCommand,
    #[error("command execution requires a Tokio runtime")]
    MissingRuntime,
    #[error("command sandbox is unavailable: {0}")]
    SandboxUnavailable(String),
    #[error("command authorization is invalid: {0}")]
    InvalidAuthorization(String),
    #[error("command could not be started: {0}")]
    Spawn(String),
    #[error("command output failed: {0}")]
    Output(String),
    #[error("command output exceeded the configured limit")]
    OutputLimitExceeded,
    #[error("command completion was disconnected")]
    CompletionDisconnected,
    #[error("command termination failed: {0}")]
    Termination(String),
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[must_use]
pub struct TerminalLogs {
    pub standard_output: String,
    pub standard_error: String,
    pub combined_output: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[must_use]
pub struct CommandOutcome {
    pub command: String,
    pub exit_code: Option<i32>,
    pub status: CommandStatus,
    pub terminal_logs: TerminalLogs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandStatus {
    Succeeded,
    Failed,
    Terminated,
}

impl CommandStatus {
    fn from_exit(terminated: bool, successful_exit: bool) -> Self {
        if terminated {
            Self::Terminated
        } else if successful_exit {
            Self::Succeeded
        } else {
            Self::Failed
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct CommandInvocation {
    pub executable: OsString,
    pub arguments: Vec<OsString>,
}

pub use filesystem::FilesystemIdentity as ExecutableIdentity;
pub use filesystem::FilesystemIdentity as DirectoryIdentity;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SandboxFilesystemPolicy {
    pub workspace_directory: PathBuf,
    pub read_only_system_directories: Vec<PathBuf>,
    pub executable_search_directories: Vec<PathBuf>,
    pub additional_read_only_directories: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SandboxNetworkPolicy {
    #[default]
    Denied,
    Allowed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct SandboxedCommandOptions {
    pub network_policy: SandboxNetworkPolicy,
    pub executable_search_directories: Vec<PathBuf>,
    pub additional_read_only_directories: Vec<PathBuf>,
    pub environment_variables: BTreeMap<OsString, OsString>,
}

impl SandboxedCommandOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn network_policy(mut self, network_policy: SandboxNetworkPolicy) -> Self {
        self.network_policy = network_policy;
        self
    }

    pub fn executable_search_directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.executable_search_directories.push(directory.into());
        self
    }

    pub fn additional_read_only_directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.additional_read_only_directories.push(directory.into());
        self
    }

    pub fn environment_variable(mut self, name: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.environment_variables.insert(name.into(), value.into());
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SandboxedCommandAuthorization {
    pub executable_path: PathBuf,
    pub executable_identity: ExecutableIdentity,
    pub arguments: Vec<OsString>,
    pub working_directory_identity: DirectoryIdentity,
    pub environment: BTreeMap<OsString, OsString>,
    pub filesystem_policy: SandboxFilesystemPolicy,
    pub network_policy: SandboxNetworkPolicy,
}

#[must_use]
pub struct CommandHandle {
    command: String,
    terminal_logs: Arc<Mutex<TerminalOutputBuffer>>,
    termination_sender: watch::Sender<bool>,
    completion: Option<oneshot::Receiver<Result<CommandOutcome, CommandError>>>,
    monitor_abort_handle: tokio::task::AbortHandle,
}

pub type CommandEntity = CommandHandle;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutputDestination {
    StandardOutput,
    StandardError,
}

#[derive(Clone, Default)]
pub(crate) struct TerminalOutputBuffer {
    blocks: Vec<Arc<OutputBlock>>,
    bounded_tails: Option<TerminalLogs>,
}

#[derive(Clone, Default)]
struct OutputBlock {
    text: String,
    spans: Vec<OutputSpan>,
}

#[derive(Clone)]
struct OutputSpan {
    destination: OutputDestination,
    end: u16,
}

impl TerminalOutputBuffer {
    fn for_background_process() -> Self {
        Self {
            bounded_tails: Some(TerminalLogs::default()),
            ..Self::default()
        }
    }

    fn is_background_process(&self) -> bool {
        self.bounded_tails.is_some()
    }

    pub(crate) fn append(&mut self, destination: OutputDestination, text: &str) -> Result<(), CommandError> {
        if text.is_empty() {
            return Ok(());
        }

        if let Some(terminal_logs) = &mut self.bounded_tails {
            let output_tail = match destination {
                OutputDestination::StandardOutput => &mut terminal_logs.standard_output,
                OutputDestination::StandardError => &mut terminal_logs.standard_error,
            };

            output_tail.push_str(text);
            
            let excess_bytes = output_tail
                .len()
                .saturating_sub(background::MAXIMUM_BACKGROUND_OUTPUT_BYTES);
            
            let drain_boundary = output_tail.ceil_char_boundary(excess_bytes);
            
            output_tail.drain(..drain_boundary);
            
            return Ok(());
        }

        if self
            .blocks
            .last()
            .is_none_or(|block| block.text.len().saturating_add(text.len()) > usize::from(u16::MAX))
        {
            self.blocks.push(Arc::new(OutputBlock::default()));
        }
        
        let block = Arc::make_mut(
            self.blocks
                .last_mut()
                .ok_or_else(|| CommandError::Output("missing terminal output block".into()))?,
        );

        let end = u16::try_from(block.text.len().saturating_add(text.len()))
            .map_err(|_| CommandError::Output("terminal output block is too large".into()))?;
            
        block.text.push_str(text);

        if let Some(span) = block.spans.last_mut()
            && span.destination == destination
        {
            span.end = end;
        } else {
            block.spans.push(OutputSpan { destination, end });
        }
        
        Ok(())
    }

    pub(crate) fn snapshot(&self) -> TerminalLogs {
        if let Some(terminal_logs) = &self.bounded_tails {
            return terminal_logs.clone();
        }

        let mut logs = TerminalLogs::default();

        for block in &self.blocks {
            let mut start = 0;

            for span in &block.spans {
                let end = usize::from(span.end);
                let text = &block.text[start..end];

                match span.destination {
                    OutputDestination::StandardOutput => logs.standard_output.push_str(text),
                    OutputDestination::StandardError => logs.standard_error.push_str(text),
                }

                start = end;
            }

            logs.combined_output.push_str(&block.text);
        }
        logs
    }
}

enum OutputMessage {
    Chunk {
        destination: OutputDestination,
        bytes: Vec<u8>,
    },
    Closed,
    Failed(String),
}

impl CommandOutcome {
    pub fn succeeded(&self) -> bool {
        self.status == CommandStatus::Succeeded
    }

    pub fn terminated(&self) -> bool {
        self.status == CommandStatus::Terminated
    }

    pub fn terminal_logs(&self) -> &TerminalLogs {
        &self.terminal_logs
    }
}
