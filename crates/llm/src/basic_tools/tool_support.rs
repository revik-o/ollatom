use super::BasicToolConfiguration;
use crate::{
    FilesystemAccess, RequiredCapability, ToolAuthorizationRequirement, ToolCall, ToolDefinition, ToolFailure, ToolPlan,
};
use filesystem::{WorkspaceCapability, WorkspaceFile};
use serde_json::{Value, json};
use std::{path::PathBuf, time::Duration};

pub(super) fn create_tool_definition(
    name: &str,
    description: &str,
    properties: Value,
    required_property_names: &[&str],
) -> ToolDefinition {
    ToolDefinition {
        name: name.into(),
        description: description.into(),
        input_schema: json!({
            "type": "object",
            "properties": properties,
            "required": required_property_names,
            "additionalProperties": false
        }),
        authorization_requirement: ToolAuthorizationRequirement::CapabilityPolicy,
    }
}

pub(super) fn resolve_workspace_file_argument(
    configuration: &BasicToolConfiguration,
    tool_arguments: &Value,
    argument_name: &str,
) -> Result<WorkspaceFile, ToolFailure> {
    let relative_path = tool_arguments
        .get(argument_name)
        .and_then(Value::as_str)
        .ok_or_else(|| ToolFailure::InvalidArguments(format!("{argument_name} must be a string")))?;

    configuration
        .workspace_directory()
        .file(relative_path)
        .map_err(|error| ToolFailure::InvalidArguments(error.to_string()))
}

pub(super) fn filesystem_capability(
    filesystem_path: PathBuf,
    filesystem_access: FilesystemAccess,
) -> RequiredCapability {
    RequiredCapability::Filesystem {
        path: filesystem_path,
        access: filesystem_access,
    }
}

pub(super) fn create_tool_plan(
    tool_call: &ToolCall,
    normalized_arguments: Value,
    required_capabilities: Vec<RequiredCapability>,
    timeout: Option<Duration>,
) -> ToolPlan {
    create_tool_plan_with_filesystem_capability(tool_call, normalized_arguments, required_capabilities, timeout, None)
}

pub(super) fn create_tool_plan_with_filesystem_capability(
    tool_call: &ToolCall,
    normalized_arguments: Value,
    required_capabilities: Vec<RequiredCapability>,
    timeout: Option<Duration>,
    filesystem_capability: Option<WorkspaceCapability>,
) -> ToolPlan {
    ToolPlan {
        call: tool_call.clone(),
        normalized_arguments,
        required_capabilities,
        timeout,
        filesystem_capability,
    }
}
