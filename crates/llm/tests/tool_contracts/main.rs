#[path = "../common/mod.rs"]
mod common;

use common::{ProviderBehavior, ScriptedProvider, tool::EchoTool};
use llm::{
    AuthorizationGrant, BoxFuture, BuiltInProvider, ContentBlock, ConversationRole, FailedRun, LlmError, LlmRunOutcome,
    LlmRuntime, RunLimits, Tool, ToolAttachment, ToolAuthorizationRequirement, ToolCall, ToolDefinition, ToolFailure,
    ToolOutput, ToolPlan, ToolRegistry, append_tool_round_to_history,
};
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

struct NamedEchoTool {
    name: &'static str,
    execution_count: Arc<AtomicUsize>,
}
impl Tool for NamedEchoTool {
    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name.into(),
            description: "named echo".into(),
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
        _grant: AuthorizationGrant,
    ) -> BoxFuture<'static, Result<ToolOutput, ToolFailure>> {
        self.execution_count.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move { Ok(ToolOutput::success(plan.call.id, plan.normalized_arguments)) })
    }
}

mod call_validation;
mod tool_results;
