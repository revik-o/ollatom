use super::{context_optimization::ContextOptimizer, host_tools::FileMutationHistory, interactions::InteractionHub};
use crate::{
    ConversationMessage, InteractionId, InteractionReply, InteractionRequest, LlmError, RunId, RunLimits, RunPolicy,
    StopToken, SubagentProfileRegistry, ToolAuthorizer, ToolExecutionRecord, ToolOutput, ToolRegistry, Usage,
    basic_tools::background_tools::BackgroundProcesses, events::EventDispatcher, interaction::InteractionCallback,
    subagent::SharedSubagentRunner,
};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use tokio::{sync::Mutex, time::Instant};

mod provider;

pub(crate) struct RunHost {
    pub run_id: RunId,
    pub events: Arc<EventDispatcher>,
    pub tools: Arc<ToolRegistry>,
    pub selected_tools: BTreeSet<String>,
    pub policy: RunPolicy,
    pub stop: StopToken,
    pub limits: RunLimits,
    pub overall_deadline: Option<Instant>,
    pub interactions: Arc<InteractionHub>,
    pub interaction_callback: Option<InteractionCallback>,
    pub profiles: Arc<SubagentProfileRegistry>,
    pub subagent_runner: Option<SharedSubagentRunner>,
    pub authorizer: Option<Arc<dyn ToolAuthorizer>>,
    pub parent_context: Vec<ConversationMessage>,
    pub context_optimizer: ContextOptimizer,
    pub(super) state: Mutex<HostState>,
    pub(super) execution: Mutex<()>,
    pub(super) finalized: AtomicBool,
    pub(super) command_execution_active: AtomicBool,
    pub(super) background_processes: Arc<Mutex<BackgroundProcesses>>,
    pub(super) model_supports_images: AtomicBool,
}
#[derive(Default)]
pub(super) struct HostState {
    pub(super) round: u16,
    pub(super) tool_round_executed: bool,
    pub(super) total_calls: u16,
    pub(super) children: u8,
    pub(super) completed_calls: BTreeMap<String, CompletedToolCall>,
    pub(super) child_usage: Vec<Usage>,
    pub(super) tool_records: Vec<ToolExecutionRecord>,
    pub(super) file_mutations: FileMutationHistory,
}

pub(super) struct CompletedToolCall {
    pub(super) tool_name: String,
    pub(super) arguments: Value,
    pub(super) output: ToolOutput,
    pub(super) finished_event_was_delivered: bool,
}

impl RunHost {
    pub(super) async fn request_user_interaction(
        &self,
        create_request: impl FnOnce(InteractionId) -> InteractionRequest,
    ) -> Result<InteractionReply, LlmError> {
        if let Some(callback) = &self.interaction_callback {
            self.stop
                .await_unless_stopped(callback(create_request(InteractionId(0))))
                .await
        } else {
            self.interactions
                .request_interaction(create_request, &self.events, &self.stop)
                .await
        }
    }

    pub(super) async fn finalize(&self) {
        self.finalized.store(true, Ordering::Release);
        self.background_processes.lock().await.shutdown_all().await;
    }

    pub(super) fn ensure_active(&self) -> Result<(), LlmError> {
        if self.finalized.load(Ordering::Acquire) || self.stop.is_stopped() {
            return Err(LlmError::Cancelled);
        }
        Ok(())
    }

    pub(super) fn is_tool_selected(&self, tool_name: &str) -> bool {
        self.selected_tools.contains(tool_name)
    }
}
