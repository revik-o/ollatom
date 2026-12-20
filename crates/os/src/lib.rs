#![deny(clippy::undocumented_unsafe_blocks)]

mod command;
mod http;
mod web_search;

pub use command::{
    CommandEntity, CommandError, CommandHandle, CommandInvocation, CommandOutcome, CommandStatus, DirectoryIdentity,
    ExecutableIdentity, SandboxFilesystemPolicy, SandboxNetworkPolicy, SandboxedCommandAuthorization,
    SandboxedCommandOptions, TerminalLogs, execute_command, execute_command_in_directory,
    execute_command_in_directory_with_arguments, execute_command_in_directory_with_arguments_and_options,
    execute_sandboxed_command, parse_posix_command, prepare_sandboxed_command, prepare_sandboxed_command_with_options,
};

pub use web_search::{WebSearchError, WebSearchResponse, search_target_host, web_search};

pub use http::{BoundedHttpBodyError, read_bounded_response_bytes};
