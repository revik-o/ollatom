mod basic_tools;
mod builtins;
mod cancellation;
mod content;
mod context_optimization;
mod context_optimization_selection;
mod conversation_history;
mod error;
mod event_queue;
mod events;
mod ids;
mod interaction;
mod metadata;
mod model_profiles;
mod options;
mod outcome;
mod policy;
mod policy_access;
mod policy_matching;
mod provider;
mod request;
mod runtime;
mod schema;
mod subagent;
mod tools;

pub use basic_tools::{
    BasicTool, BasicToolConfiguration, BasicToolDomains, CommandBasicTool, FilesystemBasicTool, WebBasicTool,
    register_basic_tools, register_basic_tools_in_domains,
};
pub use cancellation::{ControlledFutureOutcome, StopHandle, StopToken};
pub use content::{ContentBlock, ConversationMessage, ConversationRole, UserMessage};
pub use context_optimization::{ContextOptimizationOutcome, ContextOptimizationRequest};
pub use conversation_history::append_tool_round_to_history;
pub use error::LlmError;
pub use events::{
    CoalescedRunDelta, EventCallback, EventCallbacks, RunEvent, RunEventDeliveryFailure, RunEventSink, RunEventStream,
    RunStreamItem, RunStreamLag, SequencedEvent, ToolEvent,
};
pub use ids::{BuiltInProvider, IntoModelId, IntoProviderId, ModelId, ProviderId, RunId};
pub use interaction::{
    ApprovalDecision, ApprovalRequest, AskUserRequest, InteractionId, InteractionReply, InteractionRequest, Question,
    QuestionAnswer, QuestionKind,
};
pub use metadata::{
    AvailabilityReport, AvailabilityState, CapabilitySupport, GranularReasoningDefault, ModelCapability, ModelInfo,
    ModelScope, ModelState, NormalizedValue, ProviderCapabilities, ReasoningControlCapabilities, ValueProvenance,
};
pub use model_profiles::{ModelProfileCatalog, ModelThinkingMode, SamplingParameters};
pub use options::{
    ContextOptions, ContextOverflowPolicy, GENERATION_OPTION_KEYS, GenerationOptions, LOCAL_RUNTIME_OPTION_KEYS,
    LlmOptions, LocalOptionPhase, LocalRuntimeOptions, OptionHandlingMode, ReasoningLevel, ReasoningMode,
    ReasoningOptions, SamplingProfile, TransportOptions,
};
pub use outcome::{
    AssistantRound, FailedRun, FinishReason, LlmResponse, LlmRunOutcome, PartialResponse, ToolExecutionRecord, Usage,
    UsageOverflow, UsageSource,
};
pub use policy::{
    ALL_FILESYSTEM_ACCESS, ALL_USER_COMMANDS, AllowedPermissions, ApprovalHandler, CommandPattern, FilesystemAccess,
    RequiredCapability, RunPolicy, ToolAuthorizer, TrustedFolder,
};
pub use provider::{LlmProvider, ProviderRunHost, ProviderRunOutcome, ProviderRunRequest, RunLimits};
pub use request::{HasUserMessage, LlmRun, MissingUserMessage, RequestBuilder};
pub use runtime::{Llm, LlmRuntime, LlmRuntimeBuilder};
use std::{future::Future, pin::Pin};
pub use subagent::{
    InvokeSubagentRequest, SubagentOutcome, SubagentProfile, SubagentProfileId, SubagentProfileRegistry, SubagentRunner,
};
pub use tools::{
    AuthorizationGrant, Tool, ToolAttachment, ToolAuthorizationRequirement, ToolCall, ToolDefinition, ToolFailure,
    ToolOutput, ToolPlan, ToolRegistry,
};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeExamples;
