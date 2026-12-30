use super::host::RunHost;
use crate::{
    CommandBasicTool, ControlledFutureOutcome, FilesystemAccess, LlmError, RequiredCapability, RunEvent, ToolCall,
    ToolEvent, ToolFailure, ToolOutput, ToolPlan,
    builtins::built_in_tool_definition,
    cancellation::{StopOnDrop, stop_pair},
    policy_matching::normalize_command,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::time::{Instant, timeout as with_timeout};

impl RunHost {
    pub(super) async fn validate_tool_round(&self, round: u16, tool_calls: &[ToolCall]) -> Result<(), LlmError> {
        self.ensure_active()?;

        if tool_calls.iter().any(|tool_call| tool_call.id.trim().is_empty()) {
            return Err(LlmError::ToolProtocol("tool call ID must be non-empty".into()));
        }

        let mut host_state = self.state.lock().await;

        if round != host_state.round {
            return Err(LlmError::ProviderProtocol(format!(
                "tool calls for unopened round {round}"
            )));
        }

        let tool_call_count =
            u16::try_from(tool_calls.len()).map_err(|_| LlmError::LoopLimit("tool calls per round".into()))?;

        if tool_call_count > self.limits.tool_calls_per_round {
            return Err(LlmError::LoopLimit("tool calls per round".into()));
        }

        let new_call_count = u16::try_from(
            tool_calls
                .iter()
                .filter(|call| !host_state.completed_calls.contains_key(&call.id))
                .map(|call| call.id.as_str())
                .collect::<BTreeSet<_>>()
                .len(),
        )
        .map_err(|_| LlmError::LoopLimit("total tool calls".into()))?;

        let projected_total_calls = host_state
            .total_calls
            .checked_add(new_call_count)
            .ok_or_else(|| LlmError::LoopLimit("total tool calls".into()))?;

        if projected_total_calls > self.limits.total_tool_calls {
            return Err(LlmError::LoopLimit("total tool calls".into()));
        }

        host_state.total_calls = projected_total_calls;

        Ok(())
    }

    pub(super) async fn preflight_tool_round(&self, tool_calls: &[ToolCall]) -> Result<(), LlmError> {
        let mut calls_by_id = BTreeMap::new();
        for tool_call in tool_calls {
            self.ensure_active()?;
            if let Some(previous) = calls_by_id.insert(&tool_call.id, tool_call)
                && previous != tool_call
            {
                return Err(LlmError::ToolProtocol(format!(
                    "duplicate call id {} changed tool name or arguments",
                    tool_call.id
                )));
            }

            if self.cached_tool_output(tool_call).await?.is_some() {
                continue;
            }

            if built_in_tool_definition(&tool_call.name).is_some() {
                if !self.is_tool_selected(&tool_call.name) {
                    return Err(LlmError::ToolProtocol(format!("unadvertised tool {}", tool_call.name)));
                }
                continue;
            }

            if !self.is_tool_selected(&tool_call.name) {
                return Err(LlmError::ToolProtocol(format!("unadvertised tool {}", tool_call.name)));
            }

            let Some(tool) = self.tools.get(&tool_call.name) else {
                return Err(LlmError::ToolProtocol(format!("unknown tool {}", tool_call.name)));
            };

            let _ = tool;
        }

        Ok(())
    }

    pub(super) async fn execute_tool_call(&self, tool_call: ToolCall) -> Result<ToolOutput, LlmError> {
        self.ensure_active()?;

        if let Some(cached_output) = self.cached_tool_output(&tool_call).await? {
            self.emit_undelivered_finished_event(&tool_call).await?;
            return Ok(cached_output);
        }

        if !self.is_tool_selected(&tool_call.name) {
            return Err(LlmError::ToolProtocol(format!("unadvertised tool {}", tool_call.name)));
        }

        if built_in_tool_definition(&tool_call.name).is_some() {
            return self.execute_builtin_tool(tool_call).await;
        }

        let Some(tool) = self.tools.get(&tool_call.name) else {
            return Err(LlmError::ToolProtocol(format!("unknown tool {}", tool_call.name)));
        };

        let argument_validation = self.tools.validate_arguments(&tool_call.name, &tool_call.arguments);

        if let Err(failure) = argument_validation {
            return self.finish_tool_failure(&tool_call, failure).await;
        }

        let tool_plan = match tool.plan(&tool_call) {
            Ok(tool_plan) => tool_plan,
            Err(failure) => return self.finish_tool_failure(&tool_call, failure).await,
        };

        if tool_plan.call != tool_call {
            return Err(LlmError::ToolProtocol(format!(
                "tool {} changed the call while planning",
                tool_call.name
            )));
        }

        self.emit_tool_planned(&tool_call).await?;

        let (tool_token, tool_stop) = stop_pair();
        let tool_stop = StopOnDrop::new(tool_stop);
        let authorization_grant = match self.authorize(&tool_plan, tool_token).await? {
            Some(authorization_grant) => authorization_grant,
            None => {
                return self
                    .finish_tool_failure(&tool_call, self.denied_tool_failure(&tool_plan))
                    .await;
            }
        };

        self.ensure_active()?;
        self.emit_tool_started(&tool_call).await?;

        let requested_timeout = tool_plan
            .timeout
            .unwrap_or_else(|| Duration::from_millis(self.limits.tool_timeout_ms));

        let timeout = self
            .overall_deadline
            .map(|deadline| deadline.saturating_duration_since(Instant::now()))
            .map_or(requested_timeout, |remaining| requested_timeout.min(remaining));

        let is_command = tool_call.name == CommandBasicTool::ExecuteCommand.as_str();
        let _command_execution_guard = CommandExecutionGuard::new(&self.command_execution_active, is_command);
        let mutation_path = if matches!(tool_call.name.as_str(), "write_file" | "edit_file") {
            tool_plan
                .required_capabilities
                .iter()
                .find_map(|capability| match capability {
                    RequiredCapability::Filesystem {
                        path,
                        access: FilesystemAccess::Modify,
                    } => Some(path.clone()),
                    _ => None,
                })
        } else {
            None
        };
        let mut execution_future = tool.execute(tool_plan, authorization_grant);

        let outcome = self
            .stop
            .run_until_cancelled_or_timeout(timeout, &mut execution_future)
            .await;
        let mut tool_output = match outcome {
            ControlledFutureOutcome::Cancelled => {
                tool_stop.stop();

                if is_command {
                    let _ = with_timeout(Duration::from_secs(8), &mut execution_future).await;
                }

                let _ = self
                    .events
                    .emit(RunEvent::Tool(ToolEvent::Cancelled {
                        call_id: tool_call.id.clone(),
                        reason: "run cancelled".into(),
                    }))
                    .await;

                return Err(LlmError::Cancelled);
            }
            ControlledFutureOutcome::TimedOut => {
                tool_stop.stop();

                if is_command {
                    let _ = with_timeout(Duration::from_secs(8), &mut execution_future).await;
                }

                if self.overall_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                    return Err(LlmError::Timeout("LLM run exceeded its overall deadline".into()));
                }

                ToolOutput::failure(
                    tool_call.id.clone(),
                    ToolFailure::Timeout(format!("tool exceeded {timeout:?}")),
                )
            }
            ControlledFutureOutcome::Completed(execution_result) => match execution_result {
                Ok(tool_output) => tool_output,
                Err(failure) => ToolOutput::failure(tool_call.id.clone(), failure),
            },
        };

        let mut loop_limit = None;

        if let ToolOutput::Success { call_id, content, .. } = &mut tool_output
            && call_id == &tool_call.id
        {
            let mut state = self.state.lock().await;

            if is_command {
                state.file_mutations = FileMutationHistory::default();
            } else if let Some(path) = mutation_path
                && let Some(hash) = content.as_object_mut().and_then(|object| object.remove("content_hash"))
                && let Some(hash) = hash.as_u64()
            {
                let (warning, exceeded) = state.file_mutations.record(path, hash);

                if let Some(warning) = warning {
                    let existing_warning = content["warning"].as_str().unwrap_or_default();

                    content["warning"] = Value::String(if existing_warning.is_empty() {
                        warning.clone()
                    } else {
                        format!("{existing_warning} {warning}")
                    });

                    if exceeded {
                        loop_limit = Some(warning);
                    }
                }
            }
        }

        let output = self.finish_tool_output(&tool_call, tool_output).await?;

        if let Some(message) = loop_limit {
            return Err(LlmError::LoopLimit(message));
        }

        Ok(output)
    }
}

struct CommandExecutionGuard<'a> {
    active: &'a AtomicBool,
    is_command: bool,
}

impl<'a> CommandExecutionGuard<'a> {
    fn new(active: &'a AtomicBool, is_command: bool) -> Self {
        if is_command {
            active.store(true, Ordering::Release);
        }

        Self { active, is_command }
    }
}

impl Drop for CommandExecutionGuard<'_> {
    fn drop(&mut self) {
        if self.is_command {
            self.active.store(false, Ordering::Release);
        }
    }
}

fn append_authorized_commands(message: &mut String, patterns: &[crate::CommandPattern]) {
    const MAXIMUM_PATTERN_BYTES: usize = 384;

    let mut remaining_bytes = MAXIMUM_PATTERN_BYTES;
    let mut separator = ". Authorized command patterns: ";

    for pattern in patterns {
        message.push_str(separator);
    
        if pattern.source().len() > remaining_bytes {
            message.push('…');
            break;
        }

        message.push_str(pattern.source());
        separator = ", ";
        remaining_bytes = remaining_bytes
            .saturating_sub(pattern.source().len())
            .saturating_sub(separator.len());
    }
}

impl RunHost {
    fn denied_tool_failure(&self, plan: &ToolPlan) -> ToolFailure {
        for capability in &plan.required_capabilities {
            if let RequiredCapability::Command { program, arguments } = capability {
                let mut message = format!("not authorized: command {}", normalize_command(program, arguments));

                append_authorized_commands(&mut message, self.policy.trusted_commands());

                if program.contains(char::is_whitespace)
                    || arguments
                        .iter()
                        .any(|argument| argument == program || argument.contains(char::is_whitespace))
                {
                    message.push_str(". Use a single executable name in program. Pass each argument separately without repeating program. For npm run build, use program: npm, arguments: [run, build]. Keep spaces inside an argument only when they are part of it.");
                }

                let alternative_tools = self
                    .selected_tools
                    .iter()
                    .filter(|tool_name| tool_name.as_str() != plan.call.name)
                    .map(String::as_str)
                    .collect::<Vec<_>>();

                if !alternative_tools.is_empty() {
                    message.push_str(
                        ". Do not retry denied shell commands; use dedicated tools instead (available tools: ",
                    );
                    message.push_str(&alternative_tools.join(", "));
                    message.push(')');
                } else {
                    message
                        .push_str(". Do not retry denied commands; only explicitly authorized commands are permitted");
                }

                return ToolFailure::Denied(message);
            }
        }

        ToolFailure::Denied("not authorized".into())
    }
}

#[derive(Default)]
pub(super) struct FileMutationHistory {
    states: BTreeMap<PathBuf, BTreeSet<u64>>,
    repeated_states: BTreeMap<PathBuf, u16>,
    last_path: Option<PathBuf>,
    consecutive_mutations: u16,
}

impl FileMutationHistory {
    fn record(&mut self, path: PathBuf, hash: u64) -> (Option<String>, bool) {
        if self.last_path.as_ref() == Some(&path) {
            self.consecutive_mutations = self.consecutive_mutations.saturating_add(1);
        } else {
            self.last_path = Some(path.clone());
            self.consecutive_mutations = 1;
        }

        let repeated = !self.states.entry(path.clone()).or_default().insert(hash);
        let repetitions = self.repeated_states.entry(path.clone()).or_default();

        if repeated {
            *repetitions = repetitions.saturating_add(1);
        }

        let exceeded = *repetitions >= 3 || self.consecutive_mutations >= 6;
        let warning = if repeated || self.consecutive_mutations >= 3 {
            let reason = if repeated {
                "This exact file content was already written"
            } else {
                "This file has been modified repeatedly"
            };

            Some(format!(
                "{reason} at {} without an intervening command. Run a build or check to verify the current state, or change strategy before editing again.",
                path.display()
            ))
        } else {
            None
        };

        (warning, exceeded)
    }
}
