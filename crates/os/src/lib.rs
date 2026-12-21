#![deny(clippy::undocumented_unsafe_blocks)]

mod command;
mod http;
mod local_inspection;
mod web_search;

pub use command::{
    BackgroundProcessHandle, BackgroundProcessSnapshot, CommandEntity, CommandError, CommandHandle, CommandInvocation,
    CommandOutcome, CommandStatus, DirectoryIdentity, ExecutableIdentity, SandboxFilesystemPolicy, SandboxNetworkPolicy,
    SandboxedCommandAuthorization, SandboxedCommandOptions, TerminalLogs, execute_command, execute_command_in_directory,
    execute_command_in_directory_with_arguments, execute_command_in_directory_with_arguments_and_options,
    execute_sandboxed_command, parse_posix_command, prepare_sandboxed_command, prepare_sandboxed_command_with_options,
    start_background_command,
};

pub use web_search::{WebSearchError, WebSearchResponse, search_target_host, web_search};

pub use http::{BoundedHttpBodyError, read_bounded_response_bytes};
pub use local_inspection::{
    LocalInspection, LocalInspectionError, LocalInspectionOptions, LocalInspectionResult, inspect_local_url,
    local_inspection_port,
};
