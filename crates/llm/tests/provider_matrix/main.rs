#[path = "../common/mod.rs"]
mod common;
use common::{ProviderBehavior, ScriptedProvider};
use llm::*;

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
