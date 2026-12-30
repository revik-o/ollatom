use crate::{AskUserRequest, InvokeSubagentRequest, LlmError, ToolAuthorizationRequirement, ToolDefinition};
use serde_json::{Value, from_value, json};

pub const ASK_USER_TOOL_NAME: &str = "ask_user";
pub const INVOKE_SUBAGENT_TOOL_NAME: &str = "invoke_subagent";

pub fn built_in_tool_definition(name: &str) -> Option<ToolDefinition> {
    match name {
        ASK_USER_TOOL_NAME => Some(ToolDefinition {
            name: ASK_USER_TOOL_NAME.into(),
            description: "Ask the user one or more typed questions and wait for their answers.".into(),
            input_schema: json!({
                "type": "object",
                "required": ["questions"],
                "properties": {
                    "questions": {
                        "type": "array",
                        "minItems": 1,
                        "items": {
                            "type": "object",
                            "required": ["id", "prompt", "kind", "choices", "allow_free_form"],
                            "properties": {
                                "id": {"type": "string", "minLength": 1},
                                "prompt": {"type": "string", "minLength": 1},
                                "kind": {"enum": ["text", "single_choice", "multiple_choice", "confirmation"]},
                                "choices": {"type": "array", "items": {"type": "string"}, "uniqueItems": true},
                                "allow_free_form": {"type": "boolean"}
                            },
                            "additionalProperties": false
                        }
                    }
                },
                "additionalProperties": false
            }),
            authorization_requirement: ToolAuthorizationRequirement::CapabilityPolicy,
        }),
        INVOKE_SUBAGENT_TOOL_NAME => Some(ToolDefinition {
            name: INVOKE_SUBAGENT_TOOL_NAME.into(),
            description: "Invoke a developer-configured subagent profile for a bounded task.".into(),
            input_schema: json!({"type":"object","required":["task","profile"],"properties":{"task":{"type":"string"},"profile":{"type":"string"}}}),
            authorization_requirement: ToolAuthorizationRequirement::CapabilityPolicy,
        }),
        _ => None,
    }
}

pub fn parse_ask_user_request(arguments: Value) -> Result<AskUserRequest, LlmError> {
    let request: AskUserRequest =
        from_value(arguments).map_err(|error| LlmError::InvalidToolArguments(error.to_string()))?;
    request.validate()?;
    Ok(request)
}

pub fn parse_invoke_subagent_request(arguments: Value) -> Result<InvokeSubagentRequest, LlmError> {
    let request: InvokeSubagentRequest =
        from_value(arguments).map_err(|error| LlmError::InvalidToolArguments(error.to_string()))?;
    request.validate()?;
    Ok(request)
}
