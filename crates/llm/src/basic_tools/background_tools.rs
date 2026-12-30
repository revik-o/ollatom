use super::{
    BasicToolConfiguration, CommandBasicTool,
    command_tool::{command_capabilities, parse_command_arguments},
    tool_support,
};
use crate::{AuthorizationGrant, BoxFuture, Tool, ToolCall, ToolDefinition, ToolFailure, ToolOutput, ToolPlan};
use os::{BackgroundProcessHandle, BackgroundProcessSnapshot, CommandError, start_background_command};
use serde_json::{Value, json};
use std::{collections::BTreeMap, mem, sync::Arc, time::Duration};
use tokio::time::timeout;

const MAXIMUM_BACKGROUND_PROCESS_COUNT: usize = 2;
const DEFAULT_READINESS_TIMEOUT_MILLISECONDS: u64 = 15_000;
const MAXIMUM_READINESS_TIMEOUT_MILLISECONDS: u64 = 30_000;

#[derive(Default)]
pub(crate) struct BackgroundProcesses {
    next_process_identifier: u64,
    processes: BTreeMap<String, BackgroundProcessHandle>,
}

impl BackgroundProcesses {
    pub(crate) async fn shutdown_all(&mut self) {
        for (_, mut background_process) in mem::take(&mut self.processes) {
            let _ = timeout(Duration::from_secs(6), background_process.stop()).await;
        }
    }

    fn next_identifier(&mut self) -> Result<String, ToolFailure> {
        self.next_process_identifier = self
            .next_process_identifier
            .checked_add(1)
            .ok_or_else(|| ToolFailure::Execution("background process identifier space exhausted".into()))?;
        Ok(format!("bg_{}", self.next_process_identifier))
    }
}

pub(super) struct BackgroundCommandTool {
    configuration: Arc<BasicToolConfiguration>,
    operation: CommandBasicTool,
    definition: ToolDefinition,
}

impl BackgroundCommandTool {
    pub(super) fn create_all(configuration: Arc<BasicToolConfiguration>) -> [Self; 3] {
        [
            CommandBasicTool::StartBackgroundCommand,
            CommandBasicTool::StopBackgroundCommand,
            CommandBasicTool::ReadBackgroundCommandOutput,
        ]
        .map(|operation| Self::new(configuration.clone(), operation))
    }

    fn new(configuration: Arc<BasicToolConfiguration>, operation: CommandBasicTool) -> Self {
        let definition = match operation {
            CommandBasicTool::StartBackgroundCommand => tool_support::create_tool_definition(
                operation.as_str(),
                "Start an authorized long-running server command in the workspace (e.g. program: \"npm\", arguments: [\"run\", \"dev\", \"--\", \"--host\", \"127.0.0.1\", \"--port\", \"5173\", \"--strictPort\"]). Pass each argument separately without repeating program. Returns a process_id and detected local URLs. Always call stop_background_command before finishing.",
                json!({
                    "program": {
                        "type": "string",
                        "minLength": 1,
                        "description": "Single executable name only (no spaces), e.g. \"npm\"."
                    },
                    "arguments": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "Separate array elements for each argument without repeating program.",
                        "default": []
                    },
                    "ready_timeout_ms": {
                        "type": "integer",
                        "minimum": 0,
                        "maximum": MAXIMUM_READINESS_TIMEOUT_MILLISECONDS,
                        "default": DEFAULT_READINESS_TIMEOUT_MILLISECONDS,
                        "description": "Maximum milliseconds to wait for the server to listen on an authorized local port."
                    }
                }),
                &["program"],
            ),
            CommandBasicTool::StopBackgroundCommand | CommandBasicTool::ReadBackgroundCommandOutput => {
                let description = if operation == CommandBasicTool::StopBackgroundCommand {
                    "Stop a background process started during this run and return its final logs."
                } else {
                    "Read recent stdout/stderr logs and running status of a background process started during this run."
                };
                tool_support::create_tool_definition(
                    operation.as_str(),
                    description,
                    json!({
                        "process_id": {
                            "type": "string",
                            "minLength": 1,
                            "description": "The process_id returned by start_background_command, e.g. \"bg_1\"."
                        }
                    }),
                    &["process_id"],
                )
            }
            _ => unreachable!(),
        };
        Self {
            configuration,
            operation,
            definition,
        }
    }
}

impl Tool for BackgroundCommandTool {
    fn definition(&self) -> ToolDefinition {
        self.definition.clone()
    }

    fn plan(&self, tool_call: &ToolCall) -> Result<ToolPlan, ToolFailure> {
        if self.operation == CommandBasicTool::StartBackgroundCommand {
            let (program, arguments) = parse_command_arguments(&tool_call.arguments)?;
            let readiness_timeout = tool_call.arguments["ready_timeout_ms"]
                .as_u64()
                .unwrap_or(DEFAULT_READINESS_TIMEOUT_MILLISECONDS);
            let normalized_arguments =
                json!({"program": program, "arguments": arguments, "ready_timeout_ms": readiness_timeout});

            Ok(tool_support::create_tool_plan(
                tool_call,
                normalized_arguments,
                command_capabilities(&self.configuration, program, arguments),
                Some(Duration::from_millis(readiness_timeout).saturating_add(Duration::from_secs(5))),
            ))
        } else {
            Ok(tool_support::create_tool_plan(
                tool_call,
                tool_call.arguments.clone(),
                Vec::new(),
                Some(Duration::from_secs(8)),
            ))
        }
    }

    fn execute(
        &self,
        tool_plan: ToolPlan,
        authorization_grant: AuthorizationGrant,
    ) -> BoxFuture<'static, Result<ToolOutput, ToolFailure>> {
        let configuration = self.configuration.clone();
        let operation = self.operation;

        Box::pin(async move {
            let mut background_processes = authorization_grant.background_processes.lock().await;

            let (process_identifier, process_snapshot) = match operation {
                CommandBasicTool::StartBackgroundCommand => {
                    let (program, arguments) = parse_command_arguments(&tool_plan.normalized_arguments)?;

                    authorization_grant.claim_capabilities(&command_capabilities(
                        &configuration,
                        program.clone(),
                        arguments.clone(),
                    ))?;

                    let running_process_count = background_processes
                        .processes
                        .values_mut()
                        .filter_map(|background_process| background_process.snapshot().ok())
                        .filter(|process_snapshot| process_snapshot.running)
                        .count();

                    if running_process_count >= MAXIMUM_BACKGROUND_PROCESS_COUNT {
                        return Err(ToolFailure::Execution(
                            "background process limit reached; stop a previous process first".into(),
                        ));
                    }

                    let process_identifier = background_processes.next_identifier()?;

                    let mut background_process = start_background_command(
                        configuration.root_directory(),
                        program,
                        arguments,
                        configuration.command_options.clone(),
                    )
                    .map_err(command_error)?;

                    let readiness_timeout = Duration::from_millis(
                        tool_plan.normalized_arguments["ready_timeout_ms"]
                            .as_u64()
                            .unwrap_or(DEFAULT_READINESS_TIMEOUT_MILLISECONDS),
                    );

                    let process_snapshot = background_process
                        .wait_until_ready(readiness_timeout, &authorization_grant.authorized_local_ports)
                        .await
                        .map_err(command_error)?;

                    if process_snapshot.running {
                        background_processes
                            .processes
                            .insert(process_identifier.clone(), background_process);
                    }

                    (process_identifier, process_snapshot)
                }
                CommandBasicTool::StopBackgroundCommand | CommandBasicTool::ReadBackgroundCommandOutput => {
                    let process_identifier = tool_plan.normalized_arguments["process_id"]
                        .as_str()
                        .ok_or_else(|| ToolFailure::InvalidArguments("process_id must be a string".into()))?
                        .to_owned();

                    let process_snapshot = if operation == CommandBasicTool::StopBackgroundCommand {
                        let mut background_process = background_processes
                            .processes
                            .remove(&process_identifier)
                            .ok_or_else(|| {
                                ToolFailure::InvalidArguments("unknown background process in this run".into())
                            })?;

                        background_process.stop().await.map_err(command_error)?
                    } else {
                        background_processes
                            .processes
                            .get_mut(&process_identifier)
                            .ok_or_else(|| {
                                ToolFailure::InvalidArguments("unknown background process in this run".into())
                            })?
                            .snapshot()
                            .map_err(command_error)?
                    };
                    (process_identifier, process_snapshot)
                }
                _ => unreachable!(),
            };
            Ok(ToolOutput::success(
                tool_plan.call.id,
                snapshot_content(
                    process_identifier,
                    process_snapshot,
                    operation,
                    configuration.maximum_command_output_bytes,
                ),
            ))
        })
    }
}

fn snapshot_content(
    process_identifier: String,
    process_snapshot: BackgroundProcessSnapshot,
    operation: CommandBasicTool,
    output_byte_budget: usize,
) -> Value {
    let stdout_tail = &process_snapshot.stdout_tail[process_snapshot.stdout_tail.ceil_char_boundary(
        process_snapshot
            .stdout_tail
            .len()
            .saturating_sub(output_byte_budget / 2),
    )..];

    let stderr_tail = &process_snapshot.stderr_tail[process_snapshot.stderr_tail.ceil_char_boundary(
        process_snapshot
            .stderr_tail
            .len()
            .saturating_sub(output_byte_budget / 2),
    )..];

    let mut content = json!({
        "process_id": process_identifier,
        "running": process_snapshot.running,
        "exit_code": process_snapshot.exit_code,
        "detected_urls": process_snapshot.detected_local_urls,
        "detected_local_ports": process_snapshot.detected_local_ports,
        "stdout_tail": stdout_tail,
        "stderr_tail": stderr_tail,
    });

    if operation == CommandBasicTool::StopBackgroundCommand {
        content["stopped"] = json!(!process_snapshot.running);
    }

    content
}

fn command_error(command_error: CommandError) -> ToolFailure {
    ToolFailure::Execution(command_error.to_string())
}
