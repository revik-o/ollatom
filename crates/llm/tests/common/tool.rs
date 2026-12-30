use llm::{
    AuthorizationGrant, BoxFuture, Tool, ToolAuthorizationRequirement, ToolCall, ToolDefinition, ToolFailure,
    ToolOutput, ToolPlan,
};
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

pub struct EchoTool {
    pub execution_count: Arc<AtomicUsize>,
}

impl Tool for EchoTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: "echo".into(),
            description: "echo".into(),
            input_schema: json!({
                "type": "object",
                "properties": {"value": {"type": "string"}},
                "required": ["value"]
            }),
            authorization_requirement: ToolAuthorizationRequirement::CapabilityPolicy,
        }
    }

    fn plan(&self, call: &ToolCall) -> Result<ToolPlan, ToolFailure> {
        Ok(ToolPlan {
            call: call.clone(),
            normalized_arguments: call.arguments.clone(),
            required_capabilities: vec![],
            filesystem_capability: None,
            timeout: None,
        })
    }

    fn execute(
        &self,
        plan: ToolPlan,
        _authorization_grant: AuthorizationGrant,
    ) -> BoxFuture<'static, Result<ToolOutput, ToolFailure>> {
        self.execution_count.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move { Ok(ToolOutput::success(plan.call.id, plan.normalized_arguments)) })
    }
}
