#[path = "../common/mod.rs"]
mod common;

use common::{ProviderBehavior, ScriptedProvider};
use llm::{
    BuiltInProvider, CapabilitySupport, ContentBlock, GenerationOptions, LlmError, LlmOptions, LlmRunOutcome,
    LlmRuntime, LocalRuntimeOptions, ModelCapability, ModelId, OptionHandlingMode, ProviderCapabilities, ProviderId,
    ReasoningControlCapabilities, ReasoningLevel, ReasoningMode, RunEvent, SamplingProfile, Usage, UsageSource,
};

fn local_runtime_without_default() -> LlmRuntime {
    LlmRuntime::builder()
        .provider(ScriptedProvider::new(
            BuiltInProvider::LmStudio,
            ProviderBehavior::Complete,
        ))
        .build()
        .unwrap()
}

mod provider_capabilities;
mod registration;
