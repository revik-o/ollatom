use crate::{InteractionId, ModelId, ProviderId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Error)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum LlmError {
    #[error("invalid provider: {0}")]
    InvalidProvider(String),
    #[error("invalid model: {0}")]
    InvalidModel(String),
    #[error("no global LLM runtime is installed")]
    MissingRuntime,
    #[error("the global LLM runtime is already installed")]
    GlobalRuntimeAlreadyInstalled,
    #[error("provider is not registered: {0}")]
    ProviderNotRegistered(ProviderId),
    #[error("provider is registered twice: {0}")]
    DuplicateProvider(ProviderId),
    #[error("provider {0} has no configured default model")]
    ModelRequired(ProviderId),
    #[error("model was not found: {0}")]
    ModelNotFound(ModelId),
    #[error("provider is unavailable: {0}")]
    Unavailable(String),
    #[error("unsupported reasoning configuration: {0}")]
    UnsupportedReasoning(String),
    #[error("unsupported option: {0}")]
    UnsupportedOption(String),
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("invalid tool definition: {0}")]
    InvalidToolDefinition(String),
    #[error("invalid tool arguments: {0}")]
    InvalidToolArguments(String),
    #[error("{0} identifier space is exhausted")]
    IdentifierExhausted(String),
    #[error("tool protocol error: {0}")]
    ToolProtocol(String),
    #[error("provider protocol error: {0}")]
    ProviderProtocol(String),
    #[error("interaction was not found: {0}")]
    InteractionNotFound(InteractionId),
    #[error("interaction was already resolved: {0}")]
    InteractionAlreadyResolved(InteractionId),
    #[error("authorization failed: {0}")]
    Authorization(String),
    #[error("event sink failed: {0}")]
    EventSink(String),
    #[error("agent loop limit reached: {0}")]
    LoopLimit(String),
    #[error("operation timed out: {0}")]
    Timeout(String),
    #[error("run was cancelled")]
    Cancelled,
    #[error("provider failed: {0}")]
    Provider(String),
}
