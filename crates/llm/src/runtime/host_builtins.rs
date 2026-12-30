use super::host::RunHost;
use crate::{
    LlmError, ProviderRunHost, ToolCall, ToolFailure, ToolOutput,
    builtins::{ASK_USER_TOOL_NAME, INVOKE_SUBAGENT_TOOL_NAME, parse_ask_user_request, parse_invoke_subagent_request},
};
use serde_json::to_value;

impl RunHost {
    pub(super) async fn execute_builtin_tool(&self, tool_call: ToolCall) -> Result<ToolOutput, LlmError> {
        self.ensure_active()?;
        let output_content = match tool_call.name.as_str() {
            ASK_USER_TOOL_NAME => {
                let request = match parse_ask_user_request(tool_call.arguments.clone()) {
                    Ok(request) => request,
                    Err(error) => {
                        return self
                            .finish_tool_failure(&tool_call, ToolFailure::InvalidArguments(error.to_string()))
                            .await;
                    }
                };

                self.emit_tool_planned(&tool_call).await?;
                self.ensure_active()?;
                self.emit_tool_started(&tool_call).await?;
                to_value(self.ask_user(request).await?).map_err(|error| LlmError::ProviderProtocol(error.to_string()))?
            }
            INVOKE_SUBAGENT_TOOL_NAME => {
                let request = match parse_invoke_subagent_request(tool_call.arguments.clone()) {
                    Ok(request) => request,
                    Err(error) => {
                        return self
                            .finish_tool_failure(&tool_call, ToolFailure::InvalidArguments(error.to_string()))
                            .await;
                    }
                };

                self.emit_tool_planned(&tool_call).await?;
                self.ensure_active()?;
                self.emit_tool_started(&tool_call).await?;
                let outcome = match self.invoke_configured_subagent(request, &tool_call.id).await {
                    Ok(outcome) => outcome,
                    Err(LlmError::InvalidToolArguments(message)) => {
                        return self
                            .finish_tool_failure(&tool_call, ToolFailure::InvalidArguments(message))
                            .await;
                    }
                    Err(LlmError::Authorization(message)) => {
                        return self.finish_tool_failure(&tool_call, ToolFailure::Denied(message)).await;
                    }
                    Err(LlmError::Timeout(message)) => {
                        return self
                            .finish_tool_failure(&tool_call, ToolFailure::Timeout(message))
                            .await;
                    }
                    Err(error) => return Err(error),
                };

                to_value(outcome).map_err(|error| LlmError::ProviderProtocol(error.to_string()))?
            }
            _ => {
                return Err(LlmError::ToolProtocol(format!(
                    "unknown built-in tool {}",
                    tool_call.name
                )));
            }
        };

        self.finish_tool_output(&tool_call, ToolOutput::success(tool_call.id.clone(), output_content))
            .await
    }
}
