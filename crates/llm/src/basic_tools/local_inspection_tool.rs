use super::{CommandBasicTool, tool_support};
use crate::{
    AuthorizationGrant, BoxFuture, RequiredCapability, Tool, ToolAttachment, ToolCall, ToolDefinition, ToolFailure,
    ToolOutput, ToolPlan,
};
use os::{LocalInspectionOptions, inspect_local_url, local_inspection_port};
use serde_json::{json, to_value};
use std::time::Duration;

pub(super) struct LocalInspectionTool {
    definition: ToolDefinition,
}

impl LocalInspectionTool {
    pub(super) fn new() -> Self {
        Self {
            definition: tool_support::create_tool_definition(
                CommandBasicTool::InspectLocalUrl.as_str(),
                "Inspect an explicitly authorized local HTTP application in a headless browser (or HTTP fallback). Returns HTTP status, visible text, console/page errors, and a screenshot when available.",
                json!({
                    "url": {
                        "type": "string",
                        "minLength": 1,
                        "description": "Authorized loopback URL with port, e.g. \"http://127.0.0.1:5173/\"."
                    },
                    "wait_ms": {
                        "type": "integer",
                        "minimum": 0,
                        "maximum": 5000,
                        "default": 1000,
                        "description": "Milliseconds to wait after page load before capturing text and screenshot."
                    },
                    "click_text": {
                        "type": "string",
                        "minLength": 1,
                        "maxLength": 256,
                        "description": "Optional exact visible text of an element to click before capturing the resulting state."
                    }
                }),
                &["url"],
            ),
        }
    }
}

impl Tool for LocalInspectionTool {
    fn definition(&self) -> ToolDefinition {
        self.definition.clone()
    }

    fn plan(&self, tool_call: &ToolCall) -> Result<ToolPlan, ToolFailure> {
        let local_url = tool_call.arguments["url"]
            .as_str()
            .ok_or_else(|| ToolFailure::InvalidArguments("url must be a string".into()))?;
        let local_port =
            local_inspection_port(local_url).map_err(|error| ToolFailure::InvalidArguments(error.to_string()))?;
        Ok(tool_support::create_tool_plan(
            tool_call,
            tool_call.arguments.clone(),
            vec![RequiredCapability::LocalNetwork { port: local_port }],
            Some(Duration::from_secs(26)),
        ))
    }

    fn execute(
        &self,
        tool_plan: ToolPlan,
        authorization_grant: AuthorizationGrant,
    ) -> BoxFuture<'static, Result<ToolOutput, ToolFailure>> {
        Box::pin(async move {
            let local_url = tool_plan.normalized_arguments["url"]
                .as_str()
                .ok_or_else(|| ToolFailure::InvalidArguments("url must be a string".into()))?;
            let local_port =
                local_inspection_port(local_url).map_err(|error| ToolFailure::InvalidArguments(error.to_string()))?;

            authorization_grant.claim_capabilities(&[RequiredCapability::LocalNetwork { port: local_port }])?;

            if !authorization_grant.authorized_local_ports.contains(&local_port) {
                return Err(ToolFailure::Denied(
                    "local port must be explicitly authorized by the run policy".into(),
                ));
            }

            let wait_milliseconds = tool_plan.normalized_arguments["wait_ms"].as_u64().unwrap_or(1000);
            let mut inspection_options = LocalInspectionOptions::new()
                .wait_milliseconds(wait_milliseconds)
                .capture_screenshot(authorization_grant.model_supports_images());

            if let Some(click_text) = tool_plan.normalized_arguments["click_text"].as_str() {
                inspection_options = inspection_options.click_text(click_text);
            }

            let local_inspection = inspect_local_url(
                local_url,
                &authorization_grant.authorized_local_ports,
                inspection_options,
            )
            .await
            .map_err(|error| ToolFailure::Execution(error.to_string()))?;

            let content =
                to_value(local_inspection.inspection).map_err(|error| ToolFailure::Execution(error.to_string()))?;
            let attachments = local_inspection
                .screenshot
                .into_iter()
                .map(|screenshot| ToolAttachment {
                    media_type: "image/jpeg".into(),
                    filename: Some("screenshot.jpg".into()),
                    data: screenshot,
                })
                .collect();

            Ok(ToolOutput::success_with_attachments(
                tool_plan.call.id,
                content,
                attachments,
            ))
        })
    }
}
