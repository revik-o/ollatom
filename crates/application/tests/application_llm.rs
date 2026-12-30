use ai_providers::BuiltInProviders;
use application::{LlmModelSummary, ModelReasoningCapabilities, list_models};
use llm::{
    AvailabilityReport, BoxFuture, GranularReasoningDefault, LlmError, LlmProvider, ModelId, ModelInfo, ModelScope,
    NormalizedValue, ProviderCapabilities, ProviderId, ProviderRunHost, ProviderRunOutcome, ProviderRunRequest,
    ReasoningControlCapabilities, ReasoningLevel, StopToken, TransportOptions, ValueProvenance,
};
use serde_json::{json, to_value};
use std::{sync::Arc, time::Duration};
use tokio::test as async_test;
use tokio::{sync::Barrier, time::timeout};

#[test]
fn granular_reasoning_capabilities_preserve_the_desktop_serialization_contract() {
    let reasoning_level = ReasoningLevel::new("medium").unwrap();
    for (reasoning_default, serialized_default) in [
        (GranularReasoningDefault::Disabled, json!({"mode": "disabled"})),
        (
            GranularReasoningDefault::Level {
                level: reasoning_level.clone(),
            },
            json!({"mode": "level", "level": "medium"}),
        ),
    ] {
        let reasoning_capabilities = ModelReasoningCapabilities::from_normalized(
            Some(ReasoningControlCapabilities::Granular {
                levels: vec![reasoning_level.clone()],
                can_disable: true,
                default: Some(reasoning_default),
            }),
            ValueProvenance::ApiReported,
        );
        assert_eq!(
            to_value(reasoning_capabilities).unwrap(),
            json!({
                "kind": "granular",
                "levels": ["medium"],
                "canDisable": true,
                "default": serialized_default,
                "provenance": "api_reported"
            })
        );
    }
}

fn provider_model_information(provider: ProviderId, model: &str) -> ModelInfo {
    ModelInfo {
        provider,
        id: ModelId::new(model).unwrap(),
        display_name: NormalizedValue::default(),
        context_window: NormalizedValue::default(),
        max_output_tokens: NormalizedValue::default(),
        state: NormalizedValue::default(),
        quantization: NormalizedValue::default(),
        owner: NormalizedValue::default(),
        capabilities: ProviderCapabilities::default(),
        provider_metadata: Default::default(),
    }
}

#[test]
fn model_summary_uses_provider_name_and_falls_back_to_the_id() {
    let mut model = provider_model_information(ProviderId::new("ollama").unwrap(), "test-model");
    let summary = LlmModelSummary::from(model.clone());
    assert_eq!(summary.display_name, "test-model");
    assert_eq!(summary.provider_name, "Ollama");
    model.display_name.value = Some("Test model".into());
    assert_eq!(LlmModelSummary::from(model).display_name, "Test model");
}

struct DiscoveryProvider {
    id: ProviderId,
    rendezvous: Arc<Barrier>,
    expected_scope: ModelScope,
}

impl LlmProvider for DiscoveryProvider {
    fn id(&self) -> &ProviderId {
        &self.id
    }
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::default()
    }

    fn availability<'a>(
        &'a self,
        _: Option<&'a ModelId>,
        _: &'a TransportOptions,
    ) -> BoxFuture<'a, Result<AvailabilityReport, LlmError>> {
        unreachable!()
    }

    fn list_models<'a>(
        &'a self,
        scope: ModelScope,
        _: &'a TransportOptions,
    ) -> BoxFuture<'a, Result<Vec<ModelInfo>, LlmError>> {
        Box::pin(async move {
            assert_eq!(scope, self.expected_scope);
            self.rendezvous.wait().await;
            if self.id.as_str() == "offline" {
                return Err(LlmError::InvalidRequest("unavailable".into()));
            }
            if self.id.as_str() == "empty" {
                return Ok(Vec::new());
            }
            Ok(vec![provider_model_information(self.id.clone(), "available-model")])
        })
    }

    fn model_info<'a>(&'a self, _: &'a ModelId, _: &'a TransportOptions) -> BoxFuture<'a, Result<ModelInfo, LlmError>> {
        unreachable!()
    }

    fn run(
        &self,
        _: ProviderRunRequest,
        _: Arc<dyn ProviderRunHost>,
        _: StopToken,
    ) -> BoxFuture<'_, Result<ProviderRunOutcome, LlmError>> {
        unreachable!()
    }
}

#[async_test]
async fn discovery_polls_providers_concurrently_and_preserves_healthy_results() {
    let rendezvous = Arc::new(Barrier::new(2));
    let provider = |name| {
        Arc::new(DiscoveryProvider {
            id: ProviderId::new(name).unwrap(),
            rendezvous: rendezvous.clone(),
            expected_scope: ModelScope::Local,
        })
    };
    let runtime = BuiltInProviders::builder()
        .provider(provider("offline"))
        .provider(provider("healthy"))
        .build()
        .unwrap();
    let models = timeout(Duration::from_secs(2), list_models(&runtime, ModelScope::Local))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].provider.as_str(), "healthy");
    assert_eq!(models[0].display_name, "available-model");
}

#[async_test]
async fn remote_discovery_reports_failure_when_no_provider_responds_successfully() {
    let provider = DiscoveryProvider {
        id: ProviderId::new("offline").unwrap(),
        rendezvous: Arc::new(Barrier::new(1)),
        expected_scope: ModelScope::Remote,
    };
    let runtime = BuiltInProviders::builder()
        .provider(Arc::new(provider))
        .build()
        .unwrap();
    let error = list_models(&runtime, ModelScope::Remote).await.err().unwrap();
    assert!(error.contains("offline"));
}

#[async_test]
async fn empty_provider_response_does_not_mask_offline_provider_failure() {
    let rendezvous = Arc::new(Barrier::new(2));
    let provider = |name| {
        Arc::new(DiscoveryProvider {
            id: ProviderId::new(name).unwrap(),
            rendezvous: rendezvous.clone(),
            expected_scope: ModelScope::Local,
        })
    };
    let runtime = BuiltInProviders::builder()
        .provider(provider("offline"))
        .provider(provider("empty"))
        .build()
        .unwrap();
    let error = list_models(&runtime, ModelScope::Local).await.err().unwrap();
    assert!(error.contains("offline"));
}
