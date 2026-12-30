use super::output::snapshot_logs;
#[cfg(unix)]
use super::process::signal_process_group;
use super::*;
#[cfg(unix)]
use nix::sys::signal::Signal;
#[cfg(unix)]
use std::time::Duration;
#[cfg(unix)]
use tokio::time::timeout;
use tokio::{pin, select, time::sleep};

pub(super) trait PlatformProcess {
    async fn wait(&mut self) -> Result<Option<i32>, CommandError>;
    async fn terminate(&mut self) -> Result<(), CommandError>;
    fn terminate_descendants(&mut self) -> Result<(), CommandError>;
}

pub(super) async fn monitor_command(
    command_text: String,
    authorization: SandboxedCommandAuthorization,
    terminal_logs: Arc<Mutex<TerminalOutputBuffer>>,
    mut termination_receiver: watch::Receiver<bool>,
    background_process: bool,
) -> Result<CommandOutcome, CommandError> {
    let concurrency_permit = if background_process {
        None
    } else {
        Some(select! {
            biased;
            termination_change = termination_receiver.changed() => {
                let _ = termination_change;
                return Ok(CommandOutcome {
                    command: command_text,
                    exit_code: None,
                    status: CommandStatus::Terminated,
                    terminal_logs: TerminalLogs::default(),
                });
            }
            concurrency_permit = command_semaphore().clone().acquire_owned() => {
                concurrency_permit.map_err(|_| CommandError::CompletionDisconnected)?
            }
        })
    };

    if *termination_receiver.borrow() {
        return Ok(CommandOutcome {
            command: command_text,
            exit_code: None,
            status: CommandStatus::Terminated,
            terminal_logs: TerminalLogs::default(),
        });
    }

    #[cfg(windows)]
    let result =
        command_windows::monitor_command(command_text, authorization, terminal_logs, termination_receiver).await;

    #[cfg(not(windows))]
    let result = monitor_unix(command_text, authorization, terminal_logs, termination_receiver).await;

    drop(concurrency_permit);
    result
}

#[cfg(not(windows))]
struct UnixProcess {
    child: Child,
    identifier: Option<u32>,
    background_process: bool,
}

#[cfg(not(windows))]
impl Drop for UnixProcess {
    fn drop(&mut self) {
        let _ = terminate_remaining_descendants(self.identifier);
    }
}

#[cfg(not(windows))]
impl PlatformProcess for UnixProcess {
    async fn wait(&mut self) -> Result<Option<i32>, CommandError> {
        self.child
            .wait()
            .await
            .map(|status| status.code())
            .map_err(|error| CommandError::Output(error.to_string()))
    }

    async fn terminate(&mut self) -> Result<(), CommandError> {
        #[cfg(unix)]
        if self.background_process {
            signal_process_group(self.identifier, Signal::SIGTERM)?;
            if timeout(Duration::from_secs(3), self.child.wait()).await.is_ok() {
                return self.terminate_descendants();
            }
        }

        terminate_process_tree(self.identifier, &mut self.child).await
    }

    fn terminate_descendants(&mut self) -> Result<(), CommandError> {
        let process_identifier = self.identifier.take();
        terminate_remaining_descendants(process_identifier)
    }
}

#[cfg(not(windows))]
async fn monitor_unix(
    command_text: String,
    authorization: SandboxedCommandAuthorization,
    terminal_logs: Arc<Mutex<TerminalOutputBuffer>>,
    termination_receiver: watch::Receiver<bool>,
) -> Result<CommandOutcome, CommandError> {
    let background_process = terminal_logs
        .lock()
        .map_err(|_| CommandError::Output("terminal log lock was poisoned".into()))?
        .is_background_process();
    let pinned_workspace = open_authorized_workspace(&authorization)?;
    let pinned_executable = open_authorized_executable(&authorization)?;
    let mut process_command = build_sandbox_process(&authorization, &pinned_executable)?;

    process_command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    configure_process_group(&mut process_command);
    validate_pinned_workspace_path(&authorization, &pinned_workspace)?;
    validate_pinned_executable_path(&authorization, &pinned_executable)?;

    let mut child_process = process_command
        .spawn()
        .map_err(|error| CommandError::Spawn(error.to_string()))?;

    let process_identifier = child_process.id();
    let standard_output = child_process
        .stdout
        .take()
        .ok_or_else(|| CommandError::Output("standard output pipe was unavailable".into()))?;

    let standard_error = child_process
        .stderr
        .take()
        .ok_or_else(|| CommandError::Output("standard error pipe was unavailable".into()))?;

    let (output_sender, output_receiver) = mpsc::channel(64);

    let standard_output_reader = spawn_output_reader(
        standard_output,
        OutputDestination::StandardOutput,
        output_sender.clone(),
    );

    let standard_error_reader = spawn_output_reader(standard_error, OutputDestination::StandardError, output_sender);

    monitor_process(
        command_text,
        terminal_logs,
        termination_receiver,
        UnixProcess {
            child: child_process,
            identifier: process_identifier,
            background_process,
        },
        output_receiver,
        standard_output_reader,
        standard_error_reader,
    )
    .await
}

#[derive(Default)]
struct OutputAccounting {
    standard_output: usize,
    standard_error: usize,
    combined: usize,
}

impl OutputAccounting {
    fn charge(&mut self, destination: OutputDestination, bytes: usize) -> Result<(), CommandError> {
        let (count, limit) = match destination {
            OutputDestination::StandardOutput => (&mut self.standard_output, MAXIMUM_STANDARD_OUTPUT_BYTES),
            OutputDestination::StandardError => (&mut self.standard_error, MAXIMUM_STANDARD_ERROR_BYTES),
        };

        *count = count.checked_add(bytes).ok_or(CommandError::OutputLimitExceeded)?;

        self.combined = self
            .combined
            .checked_add(bytes)
            .ok_or(CommandError::OutputLimitExceeded)?;

        if *count > limit || self.combined > MAXIMUM_COMBINED_OUTPUT_BYTES {
            return Err(CommandError::OutputLimitExceeded);
        }

        Ok(())
    }
}

pub(super) async fn monitor_process(
    command_text: String,
    terminal_logs: Arc<Mutex<TerminalOutputBuffer>>,
    mut termination_receiver: watch::Receiver<bool>,
    mut process: impl PlatformProcess,
    mut output_receiver: mpsc::Receiver<OutputMessage>,
    standard_output_reader: JoinHandle<()>,
    standard_error_reader: JoinHandle<()>,
) -> Result<CommandOutcome, CommandError> {
    let mut closed_stream_count = 0_usize;
    let mut accounting = OutputAccounting::default();
    let background_process = terminal_logs
        .lock()
        .map_err(|_| CommandError::Output("terminal log lock was poisoned".into()))?
        .is_background_process();
    let mut process_status = None;
    let mut terminated = false;
    let mut output_failure = None;

    let output_drain_timeout = sleep(OUTPUT_DRAIN_TIMEOUT);
    pin!(output_drain_timeout);

    while process_status.is_none() || closed_stream_count < 2 {
        select! {
            biased;
            termination_change = termination_receiver.changed(), if process_status.is_none() && !terminated => {
                if termination_change.is_err() || *termination_receiver.borrow() {
                    terminated = true;
                    process.terminate().await?;
                }
            }
            status = process.wait(), if process_status.is_none() => {
                match status {
                    Ok(exit_code) => process_status = Some(exit_code),
                    Err(error) => {
                        process_status = Some(None);
                        output_failure.get_or_insert(error);
                    }
                }
                process.terminate_descendants()?;
                output_drain_timeout.as_mut().reset(output_drain_deadline()?);
            }
            output_message = output_receiver.recv(), if closed_stream_count < 2 => {
                match output_message {
                    Some(OutputMessage::Chunk { destination, bytes }) => {
                        if output_failure.is_some() {
                            continue;
                        }

                        if !background_process && let Err(error) = accounting.charge(destination, bytes.len()) {
                            output_failure = Some(error);

                            if process_status.is_none() && !terminated {
                                terminated = true;
                                process.terminate().await?;
                            }
                        } else {
                            append_output(&terminal_logs, destination, &bytes)?;
                        }
                    }
                    Some(OutputMessage::Closed) => closed_stream_count = closed_stream_count.saturating_add(1),
                    None => closed_stream_count = 2,
                    Some(OutputMessage::Failed(error)) => {
                        output_failure.get_or_insert(CommandError::Output(error));

                        if process_status.is_none() && !terminated {
                            terminated = true;
                            process.terminate().await?;
                        }

                        closed_stream_count = closed_stream_count.saturating_add(1);
                    }
                }
            }
            _ = &mut output_drain_timeout, if process_status.is_some() && closed_stream_count < 2 => {
                process.terminate_descendants()?;
                standard_output_reader.abort();
                standard_error_reader.abort();
                closed_stream_count = 2;
                output_failure.get_or_insert(CommandError::Output(
                    "output pipes remained open after process-tree termination".into(),
                ));
            }
        }
    }

    join_output_reader(standard_output_reader).await?;
    join_output_reader(standard_error_reader).await?;

    if let Some(output_failure) = output_failure {
        return Err(output_failure);
    }

    let exit_code = process_status.ok_or_else(|| CommandError::Output("process status was unavailable".into()))?;

    Ok(CommandOutcome {
        command: command_text,
        exit_code,
        status: CommandStatus::from_exit(terminated, exit_code == Some(0)),
        terminal_logs: snapshot_logs(&terminal_logs),
    })
}
