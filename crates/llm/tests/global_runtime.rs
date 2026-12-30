mod common;

use common::{ProviderBehavior, ScriptedProvider};
use llm::{BuiltInProvider, Llm, LlmError, LlmRunOutcome, LlmRuntime};
use tokio::test as async_test;

#[async_test]
async fn global_runtime_can_be_installed_once() {
    let missing = Llm::init(BuiltInProvider::Ollama)
        .user_message("hello")
        .send()
        .unwrap()
        .await;
    assert!(matches!(missing, Err(LlmError::MissingRuntime)));

    let runtime = LlmRuntime::builder()
        .provider_with_default(
            ScriptedProvider::new(BuiltInProvider::Ollama, ProviderBehavior::Complete),
            "model",
        )
        .build()
        .unwrap();
    Llm::install_global(runtime.clone()).unwrap();
    assert!(matches!(
        Llm::install_global(runtime),
        Err(LlmError::GlobalRuntimeAlreadyInstalled)
    ));
    let result = Llm::init(BuiltInProvider::Ollama)
        .user_message("hello")
        .send()
        .unwrap()
        .await
        .unwrap();
    assert!(matches!(result, LlmRunOutcome::Completed(_)));
}
