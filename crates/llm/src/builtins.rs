use crate::{AskUserRequest, InvokeSubagentRequest, LlmError, ToolDefinition};

pub const ASK_USER_TOOL_NAME: &str = "ask_user";
pub const INVOKE_SUBAGENT_TOOL_NAME: &str = "invoke_subagent";

pub fn built_in_tool_definition(name: &str) -> Option<ToolDefinition> {
    match name {
        ASK_USER_TOOL_NAME => Some(ToolDefinition {
            name: ASK_USER_TOOL_NAME.into(),
            description: "Ask the user one or more typed questions and wait for their answers.".into(),
            input_schema: serde_json::json!({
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
            authorization_requirement: crate::ToolAuthorizationRequirement::CapabilityPolicy,
        }),
        INVOKE_SUBAGENT_TOOL_NAME => Some(ToolDefinition {
            name: INVOKE_SUBAGENT_TOOL_NAME.into(),
            description: "Invoke a developer-configured subagent profile for a bounded task.".into(),
            input_schema: serde_json::json!({"type":"object","required":["task","profile"],"properties":{"task":{"type":"string"},"profile":{"type":"string"}}}),
            authorization_requirement: crate::ToolAuthorizationRequirement::CapabilityPolicy,
        }),
        _ => None,
    }
}

pub fn parse_ask_user_request(arguments: serde_json::Value) -> Result<AskUserRequest, LlmError> {
    let request: AskUserRequest =
        serde_json::from_value(arguments).map_err(|error| LlmError::InvalidToolArguments(error.to_string()))?;
    request.validate()?;
    Ok(request)
}

pub fn parse_invoke_subagent_request(arguments: serde_json::Value) -> Result<InvokeSubagentRequest, LlmError> {
    let request: InvokeSubagentRequest =
        serde_json::from_value(arguments).map_err(|error| LlmError::InvalidToolArguments(error.to_string()))?;
    request.validate()?;
    Ok(request)
}
