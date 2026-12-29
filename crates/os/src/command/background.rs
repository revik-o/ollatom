use super::*;
use std::{collections::BTreeSet, time::Duration};
use tokio::time::Instant;

pub(super) const MAXIMUM_BACKGROUND_OUTPUT_BYTES: usize = 64 * 1024;
const READINESS_POLL_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackgroundProcessSnapshot {
    pub running: bool,
    pub exit_code: Option<i32>,
    pub detected_local_urls: Vec<String>,
    pub detected_local_ports: Vec<u16>,
    pub stdout_tail: String,
    pub stderr_tail: String,
}

#[must_use]
pub struct BackgroundProcessHandle {
    command_handle: Option<CommandHandle>,
    completed_outcome: Option<CommandOutcome>,
}

pub fn start_background_command<Arguments, Argument>(
    working_directory: impl AsRef<Path>,
    executable: impl Into<OsString>,
    arguments: Arguments,
    options: SandboxedCommandOptions,
) -> Result<BackgroundProcessHandle, CommandError>
where
    Arguments: IntoIterator<Item = Argument>,
    Argument: Into<OsString>,
{
    let authorization = prepare_sandboxed_command_with_options(
        working_directory,
        CommandInvocation {
            executable: executable.into(),
            arguments: arguments.into_iter().map(Into::into).collect(),
        },
        BTreeMap::new(),
        options,
    )?;

    Ok(BackgroundProcessHandle {
        command_handle: Some(execution::start_sandboxed_command(authorization, true)?),
        completed_outcome: None,
    })
}

impl BackgroundProcessHandle {
    pub fn snapshot(&mut self) -> Result<BackgroundProcessSnapshot, CommandError> {
        if let Some(command_handle) = &mut self.command_handle {
            let completion_receiver = command_handle
                .completion
                .as_mut()
                .ok_or(CommandError::CompletionDisconnected)?;

            match completion_receiver.try_recv() {
                Ok(command_outcome) => {
                    self.command_handle.take();
                    self.completed_outcome = Some(command_outcome?);
                }
                Err(oneshot::error::TryRecvError::Empty) => {}
                Err(oneshot::error::TryRecvError::Closed) => return Err(CommandError::CompletionDisconnected),
            }
        }

        let terminal_logs = if let Some(command_handle) = &self.command_handle {
            command_handle.terminal_logs()
        } else {
            self.completed_outcome
                .as_ref()
                .ok_or(CommandError::CompletionDisconnected)?
                .terminal_logs
                .clone()
        };
        let detected_local_urls = detected_urls(&terminal_logs);
        let detected_local_ports = detected_local_urls
            .iter()
            .filter_map(|local_url| url::Url::parse(local_url).ok()?.port())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        Ok(BackgroundProcessSnapshot {
            running: self.command_handle.is_some(),
            exit_code: self
                .completed_outcome
                .as_ref()
                .and_then(|command_outcome| command_outcome.exit_code),
            detected_local_urls,
            detected_local_ports,
            stdout_tail: terminal_logs.standard_output,
            stderr_tail: terminal_logs.standard_error,
        })
    }

    pub async fn wait_until_ready(
        &mut self,
        readiness_timeout: Duration,
        authorized_local_ports: &BTreeSet<u16>,
    ) -> Result<BackgroundProcessSnapshot, CommandError> {
        let readiness_deadline = Instant::now()
            .checked_add(readiness_timeout)
            .ok_or_else(|| CommandError::Output("readiness deadline overflowed".into()))?;

        loop {
            let process_snapshot = self.snapshot()?;

            if !process_snapshot.running || Instant::now() >= readiness_deadline {
                return Ok(process_snapshot);
            }

            for detected_url in &process_snapshot.detected_local_urls {
                let Ok(local_url) = url::Url::parse(detected_url) else {
                    continue;
                };

                let Some(local_port) = local_url.port_or_known_default() else {
                    continue;
                };

                if !authorized_local_ports.contains(&local_port) {
                    continue;
                }

                let local_addresses: &[std::net::IpAddr] = match local_url.host_str() {
                    Some("[::1]") => &[std::net::IpAddr::V6(std::net::Ipv6Addr::LOCALHOST)],
                    Some("localhost") => &[
                        std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
                        std::net::IpAddr::V6(std::net::Ipv6Addr::LOCALHOST),
                    ],
                    _ => &[std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)],
                };

                for local_address in local_addresses {
                    let connection_result = tokio::time::timeout_at(
                        readiness_deadline,
                        tokio::net::TcpStream::connect((*local_address, local_port)),
                    )
                    .await;

                    if matches!(connection_result, Ok(Ok(_))) {
                        return self.snapshot();
                    }
                }
            }

            let next_poll = Instant::now()
                .checked_add(READINESS_POLL_INTERVAL)
                .unwrap_or(readiness_deadline);
            
            tokio::time::sleep_until(next_poll.min(readiness_deadline)).await;
        }
    }

    pub async fn stop(&mut self) -> Result<BackgroundProcessSnapshot, CommandError> {
        if let Some(command_handle) = &mut self.command_handle {
            command_handle.terminate()?;
            self.completed_outcome = Some(command_handle.await?);
            self.command_handle.take();
        }

        self.snapshot()
    }
}

impl Drop for BackgroundProcessHandle {
    fn drop(&mut self) {
        if let Some(command_handle) = &self.command_handle {
            command_handle.monitor_abort_handle.abort();
        }
    }
}

fn detected_urls(terminal_logs: &TerminalLogs) -> Vec<String> {
    let mut local_urls = BTreeSet::new();

    for output_tail in [&terminal_logs.standard_output, &terminal_logs.standard_error] {
        let plain_output = strip_ansi_escape_sequences(output_tail);

        for output_word in plain_output.split_whitespace() {
            let Some(url_start) = output_word.find("http://") else {
                continue;
            };
            let candidate_url = output_word[url_start..].trim_end_matches([',', ')', ';']);
            let Ok(mut parsed_url) = url::Url::parse(candidate_url) else {
                continue;
            };

            if parsed_url.port().is_none() || !parsed_url.username().is_empty() || parsed_url.password().is_some() {
                continue;
            }

            if matches!(parsed_url.host_str(), Some("0.0.0.0" | "[::]"))
                && parsed_url.set_host(Some("127.0.0.1")).is_err()
            {
                continue;
            }

            if matches!(parsed_url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")) {
                local_urls.insert(parsed_url.to_string());
            }
        }
    }
    local_urls.into_iter().collect()
}

fn strip_ansi_escape_sequences(output: &str) -> String {
    let mut plain_output = String::with_capacity(output.len());
    let mut characters = output.chars();

    while let Some(character) = characters.next() {
        if character != '\u{1b}' {
            plain_output.push(character);
        } else if characters.next() == Some('[') {
            for escape_character in characters.by_ref() {
                if ('@'..='~').contains(&escape_character) {
                    break;
                }
            }
        }
    }
    plain_output
}
