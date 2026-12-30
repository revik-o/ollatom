// Compile the production modules in this test target so tests can use crate-private internals.
#[path = "../src/command.rs"]
mod command;

pub use command::{
    BackgroundProcessHandle, BackgroundProcessSnapshot, CommandEntity, CommandError, CommandHandle, CommandInvocation,
    CommandOutcome, CommandStatus, DirectoryIdentity, ExecutableIdentity, SandboxFilesystemPolicy, SandboxNetworkPolicy,
    SandboxedCommandAuthorization, SandboxedCommandOptions, TerminalLogs, execute_command, execute_command_in_directory,
    execute_command_in_directory_with_arguments, execute_command_in_directory_with_arguments_and_options,
    execute_sandboxed_command, parse_posix_command, prepare_sandboxed_command, prepare_sandboxed_command_with_options,
    start_background_command,
};

mod unit;
