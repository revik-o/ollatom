use super::output::snapshot_logs;
use super::*;
use shlex::try_quote;
use std::iter;
use tokio::{runtime::Handle, spawn};

pub fn execute_sandboxed_command(authorization: SandboxedCommandAuthorization) -> Result<CommandEntity, CommandError> {
    start_sandboxed_command(authorization, false)
}

pub(super) fn start_sandboxed_command(
    authorization: SandboxedCommandAuthorization,
    background_process: bool,
) -> Result<CommandHandle, CommandError> {
    Handle::try_current().map_err(|_| CommandError::MissingRuntime)?;
    validate_authorization_identity(&authorization)?;

    let command_text = format_command_display(&authorization.executable_path, &authorization.arguments);
    let entity_command_text = command_text.clone();
    let terminal_logs = Arc::new(Mutex::new(if background_process {
        TerminalOutputBuffer::for_background_process()
    } else {
        TerminalOutputBuffer::default()
    }));
    let (termination_sender, termination_receiver) = watch::channel(false);
    let (completion_sender, completion_receiver) = oneshot::channel();
    let monitor_terminal_logs = terminal_logs.clone();

    let monitor_task = spawn(async move {
        let result = monitor_command(
            command_text,
            authorization,
            monitor_terminal_logs,
            termination_receiver,
            background_process,
        )
        .await;
        let _ = completion_sender.send(result);
    });

    Ok(CommandHandle {
        command: entity_command_text,
        terminal_logs,
        termination_sender,
        completion: Some(completion_receiver),
        monitor_abort_handle: monitor_task.abort_handle(),
    })
}

impl CommandHandle {
    #[must_use]
    pub fn command(&self) -> &str {
        &self.command
    }

    pub fn terminal_logs(&self) -> TerminalLogs {
        snapshot_logs(&self.terminal_logs)
    }

    pub async fn terminate_and_wait(self) -> Result<CommandOutcome, CommandError> {
        let _ = self.terminate();
        self.await
    }

    pub fn terminate(&self) -> Result<(), CommandError> {
        let _ = self.termination_sender.send(true);
        Ok(())
    }
}

impl Drop for CommandHandle {
    fn drop(&mut self) {
        let _ = self.termination_sender.send(true);
    }
}

impl Future for CommandHandle {
    type Output = Result<CommandOutcome, CommandError>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let Some(completion_receiver) = self.completion.as_mut() else {
            return Poll::Ready(Err(CommandError::CompletionDisconnected));
        };

        match Pin::new(completion_receiver).poll(context) {
            Poll::Ready(Ok(result)) => {
                self.completion.take();
                Poll::Ready(result)
            }
            Poll::Ready(Err(_)) => {
                self.completion.take();
                Poll::Ready(Err(CommandError::CompletionDisconnected))
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

fn format_command_display(executable: &Path, arguments: &[OsString]) -> String {
    iter::once(executable.as_os_str())
        .chain(arguments.iter().map(OsString::as_os_str))
        .map(|part| {
            let text = part.to_string_lossy();
            try_quote(&text).map_or_else(|_| format!("{part:?}"), |quoted| quoted.into_owned())
        })
        .collect::<Vec<_>>()
        .join(" ")
}
