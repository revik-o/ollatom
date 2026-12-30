use super::super::{
    CommandError, CommandOutcome, OutputDestination, SandboxedCommandAuthorization, TerminalOutputBuffer,
    monitor::{PlatformProcess, monitor_process},
    open_authorized_executable, open_authorized_workspace, spawn_output_reader, validate_pinned_executable_path,
    validate_pinned_workspace_path,
};
use super::{WorkspacePackageAccess, environment};
use rappct::launch::{JobLimits, LaunchOptions, StdioConfig, launch_in_container_with_io};
use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
};
use subc_jobobject::resume_main_thread;
use tempfile::Builder;
use tokio::{
    fs::File as AsyncFile,
    sync::{mpsc, watch},
    task::spawn_blocking,
};

struct WindowsProcess<Guard, Wait> {
    job_guard: Option<Guard>,
    wait: Pin<Box<Wait>>,
}

impl<Guard: Send, Wait: Future<Output = Result<Option<i32>, CommandError>> + Send> PlatformProcess
    for WindowsProcess<Guard, Wait>
{
    async fn wait(&mut self) -> Result<Option<i32>, CommandError> {
        self.wait.as_mut().await
    }

    async fn terminate(&mut self) -> Result<(), CommandError> {
        self.terminate_descendants()
    }

    fn terminate_descendants(&mut self) -> Result<(), CommandError> {
        drop(self.job_guard.take());
        Ok(())
    }
}

pub(super) async fn monitor_command(
    command_text: String,
    authorization: SandboxedCommandAuthorization,
    terminal_logs: Arc<Mutex<TerminalOutputBuffer>>,
    termination_receiver: watch::Receiver<bool>,
) -> Result<CommandOutcome, CommandError> {
    let pinned_workspace = open_authorized_workspace(&authorization)?;
    let pinned_executable = open_authorized_executable(&authorization)?;

    let temporary_directory = Builder::new()
        .prefix(".ollatom-command-")
        .tempdir_in(&authorization.filesystem_policy.workspace_directory)
        .map_err(|error| CommandError::Spawn(error.to_string()))?;
    let (mut workspace_access, security_capabilities) = WorkspacePackageAccess::grant(
        &authorization.filesystem_policy.workspace_directory,
        &authorization.filesystem_policy.additional_read_only_directories,
        authorization.network_policy,
    )?;

    validate_pinned_workspace_path(&authorization, &pinned_workspace)?;
    validate_pinned_executable_path(&authorization, &pinned_executable)?;

    let command_line =
        environment::build_windows_command_line(&authorization.executable_path, &authorization.arguments)?;

    let environment =
        environment::build_windows_environment(&authorization.environment, &authorization, temporary_directory.path())?;

    let launch_options = LaunchOptions {
        exe: authorization.executable_path.clone(),
        cmdline: Some(command_line),
        cwd: Some(authorization.filesystem_policy.workspace_directory.clone()),
        env: Some(environment),
        stdio: StdioConfig::Pipe,
        suspended: true,
        join_job: Some(JobLimits {
            memory_bytes: None,
            cpu_rate_percent: None,
            kill_on_job_close: true,
        }),
        startup_timeout: None,
    };

    let mut launched_process = launch_in_container_with_io(&security_capabilities, &launch_options)
        .map_err(|error| CommandError::Spawn(error.to_string()))?;

    drop(launched_process.stdin.take());

    let process_tree_guard = Some(
        launched_process
            .job_guard
            .take()
            .ok_or_else(|| CommandError::Spawn("Windows sandbox did not create a kill-on-close job".into()))?,
    );

    let process_identifier = launched_process.pid;

    spawn_blocking(move || resume_main_thread(process_identifier))
        .await
        .map_err(|error| CommandError::Spawn(error.to_string()))?
        .map_err(|error| CommandError::Spawn(error.to_string()))?;

    let standard_output = launched_process
        .stdout
        .take()
        .ok_or_else(|| CommandError::Output("standard output pipe was unavailable".into()))?;

    let standard_error = launched_process
        .stderr
        .take()
        .ok_or_else(|| CommandError::Output("standard error pipe was unavailable".into()))?;

    let process_wait = spawn_blocking(move || launched_process.wait(None));

    let (output_sender, output_receiver) = mpsc::channel(64);

    let standard_output_reader = spawn_output_reader(
        AsyncFile::from_std(standard_output),
        OutputDestination::StandardOutput,
        output_sender.clone(),
    );

    let standard_error_reader = spawn_output_reader(
        AsyncFile::from_std(standard_error),
        OutputDestination::StandardError,
        output_sender,
    );

    let process = WindowsProcess {
        job_guard: process_tree_guard,
        wait: Box::pin(async move {
            let exit_code = process_wait
                .await
                .map_err(|error| CommandError::Output(error.to_string()))?
                .map_err(|error| CommandError::Output(error.to_string()))?;
            Ok(Some(i32::from_ne_bytes(exit_code.to_ne_bytes())))
        }),
    };
    let result = monitor_process(
        command_text,
        terminal_logs,
        termination_receiver,
        process,
        output_receiver,
        standard_output_reader,
        standard_error_reader,
    )
    .await;
    workspace_access.revoke()?;
    result
}
