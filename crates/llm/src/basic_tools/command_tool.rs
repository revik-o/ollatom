use super::{BasicToolConfiguration, tool_support};
use crate::{
    AuthorizationGrant, BoxFuture, FilesystemAccess, RequiredCapability, Tool, ToolCall, ToolDefinition, ToolFailure,
    ToolOutput, ToolPlan,
};
use os::execute_command_in_directory_with_arguments_and_options;
use serde_json::{Value, json};
use std::{ffi::OsString, sync::Arc};

#[derive(Clone)]
pub(super) struct CommandExecutionTool {
    configuration: Arc<BasicToolConfiguration>,
    definition: ToolDefinition,
}

impl CommandExecutionTool {
    pub(super) fn new(configuration: Arc<BasicToolConfiguration>) -> Self {
        Self {
            configuration,
            definition: tool_support::create_tool_definition(
                super::CommandBasicTool::ExecuteCommand.as_str(),
                "Run a non-interactive command in the configured working directory.",
                json!({
                    "program": {"type": "string", "minLength": 1},
                    "arguments": {
                        "type": "array",
                        "items": {"type": "string"},
                        "default": []
                    }
                }),
                &["program"],
            ),
        }
    }
}

impl Tool for CommandExecutionTool {
    fn definition(&self) -> ToolDefinition {
        self.definition.clone()
    }

    fn plan(&self, tool_call: &ToolCall) -> Result<ToolPlan, ToolFailure> {
        let (program, arguments) = parse_command_arguments(&tool_call.arguments)?;
        let normalized_arguments = json!({
            "program": program,
            "arguments": arguments,
        });

        Ok(tool_support::create_tool_plan(
            tool_call,
            normalized_arguments,
            vec![
                tool_support::filesystem_capability(
                    self.configuration.root_directory().to_owned(),
                    FilesystemAccess::Modify,
                ),
                tool_support::filesystem_capability(
                    self.configuration.root_directory().to_owned(),
                    FilesystemAccess::Delete,
                ),
                RequiredCapability::Command { program, arguments },
            ],
            Some(self.configuration.command_timeout),
        ))
    }

    fn execute(
        &self,
        tool_plan: ToolPlan,
        authorization_grant: AuthorizationGrant,
    ) -> BoxFuture<'static, Result<ToolOutput, ToolFailure>> {
        let configuration = self.configuration.clone();

        Box::pin(async move {
            let (program, arguments) = parse_command_arguments(&tool_plan.normalized_arguments)?;

            authorization_grant.claim_capabilities(&[
                RequiredCapability::Filesystem {
                    path: configuration.root_directory().to_owned(),
                    access: FilesystemAccess::Modify,
                },
                RequiredCapability::Filesystem {
                    path: configuration.root_directory().to_owned(),
                    access: FilesystemAccess::Delete,
                },
                RequiredCapability::Command {
                    program: program.clone(),
                    arguments: arguments.clone(),
                },
            ])?;

            let command_entity = execute_command_in_directory_with_arguments_and_options(
                configuration.root_directory(),
                OsString::from(program),
                arguments.into_iter().map(OsString::from),
                configuration.command_options.clone(),
            )
            .map_err(|error| ToolFailure::Execution(error.to_string()))?;

            let mut command_entity = command_entity;

            tokio::select! {
                biased;
                () = authorization_grant.stop_token().cancelled() => {
                    let _ = command_entity.terminate_and_wait().await.map_err(|error| ToolFailure::Execution(error.to_string()))?;
                    Err(ToolFailure::Cancelled("command cancelled".into()))
                }
                command_result = &mut command_entity => {
                    let command_outcome = command_result.map_err(|error| ToolFailure::Execution(error.to_string()))?;
                    let logs = &command_outcome.terminal_logs;
                    let budget = configuration.maximum_command_output_bytes;
                    let stderr_budget = logs.standard_error.len().min(budget / 2);
                    let stdout_budget = logs.standard_output.len().min(budget.saturating_sub(stderr_budget));
                    let (stdout, stdout_omitted) = bounded_output(&logs.standard_output, stdout_budget);
                    let (stderr, stderr_omitted) = bounded_output(&logs.standard_error, budget.saturating_sub(stdout_budget));

                    Ok(ToolOutput::success(tool_plan.call.id, json!({
                        "tool": super::CommandBasicTool::ExecuteCommand.as_str(),
                        "result": {
                            "command": command_outcome.command,
                            "exit_code": command_outcome.exit_code,
                            "status": command_outcome.status,
                            "terminal_logs": {
                                "standard_output": stdout,
                                "standard_error": stderr,
                                "standard_output_omitted_bytes": stdout_omitted,
                                "standard_error_omitted_bytes": stderr_omitted,
                            }
                        }
                    })))
                }
            }
        })
    }
}
fn parse_command_arguments(tool_arguments: &Value) -> Result<(String, Vec<String>), ToolFailure> {
    let program = tool_arguments
        .get("program")
        .and_then(Value::as_str)
        .filter(|program| !program.trim().is_empty())
        .ok_or_else(|| ToolFailure::InvalidArguments("program must be a string".into()))?
        .to_owned();

    let arguments = tool_arguments.get("arguments").map_or(Ok(Vec::new()), |arguments| {
        arguments
            .as_array()
            .ok_or_else(|| ToolFailure::InvalidArguments("arguments must be an array".into()))?
            .iter()
            .map(|argument| {
                argument
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| ToolFailure::InvalidArguments("every command argument must be a string".into()))
            })
            .collect()
    })?;

    Ok((program, arguments))
}

pub(crate) fn bounded_output(output: &str, budget: usize) -> (String, usize) {
    if output.len() <= budget {
        return (output.to_owned(), 0);
    }

    let head_end = output.floor_char_boundary(budget / 2);
    let tail_start = output.ceil_char_boundary(output.len().saturating_sub(budget.saturating_sub(head_end)));
    let omitted_bytes = tail_start.saturating_sub(head_end);
    (
        format!(
            "{}\n[... {omitted_bytes} bytes omitted ...]\n{}",
            &output[..head_end],
            &output[tail_start..]
        ),
        omitted_bytes,
    )
}
