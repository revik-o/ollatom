#[allow(dead_code)]
mod support;

use llm::{
    CapabilitySupport, GranularReasoningDefault, LlmProvider, ModelCapability, ModelId, NormalizedValue,
    ReasoningControlCapabilities, ReasoningLevel, TransportOptions,
};
use ollama::OllamaProvider;
use serde_json::json;
use support::{ScriptedResponse, ScriptedServer};
use tokio::test as async_test;

#[async_test]
async fn model_information_preserves_alias_and_complete_native_metadata() {
    let scripted_server = ScriptedServer::start(vec![
        ScriptedResponse::json(
            200,
            "OK",
            json!({
                "details": {
                    "family": "gemma",
                    "parameter_size": "7.2B",
                    "quantization_level": "Q4_K_M"
                },
                "model_info": {"gemma.context_length": 131072},
                "capabilities": ["completion", "tools", "thinking"],
                "license": "test-license",
                "future_field": {"preserved": true}
            }),
        ),
        ScriptedResponse::json(
            200,
            "OK",
            json!({
                "models": [{
                    "name": "custom-alias",
                    "model": "canonical-model",
                    "digest": "test-digest",
                    "size": 1234
                }]
            }),
        ),
        ScriptedResponse::json(
            200,
            "OK",
            json!({
                "models": [{
                    "name": "custom-alias",
                    "model": "canonical-model",
                    "size_vram": 987
                }]
            }),
        ),
    ]);
    let provider = OllamaProvider::builder()
        .endpoint(scripted_server.endpoint())
        .build()
        .unwrap();
    let requested_model = ModelId::new("custom-alias").unwrap();

    let transport = TransportOptions::default();
    let model_information = provider.model_info(&requested_model, &transport).await.unwrap();

    assert_eq!(model_information.id, requested_model);
    assert_eq!(model_information.context_window.value, Some(131_072));
    assert_eq!(model_information.quantization.value.as_deref(), Some("Q4_K_M"));
    assert_eq!(
        model_information.capabilities.support_for(ModelCapability::Tools),
        CapabilitySupport::Supported
    );
    let native_metadata = &model_information.provider_metadata["ollama"];
    assert_eq!(native_metadata["parameter_count"], json!(7_200_000_000_u64));
    assert_eq!(native_metadata["show"]["license"], json!("test-license"));
    assert_eq!(native_metadata["show"]["future_field"]["preserved"], json!(true));
    assert_eq!(native_metadata["tag"]["digest"], json!("test-digest"));
    assert_eq!(native_metadata["running"]["size_vram"], json!(987));
    scripted_server.finish();
}

#[async_test]
async fn discovery_reports_exact_reasoning_controls_and_provenance() {
    for (model_details, expected_reasoning, expected_support) in [
        (
            json!({"capabilities": ["completion", "thinking"], "thinking": {"values": [false, true], "default": true}}),
            NormalizedValue::api_reported(ReasoningControlCapabilities::Boolean {
                can_disable: true,
                default_enabled: Some(true),
            }),
            CapabilitySupport::Supported,
        ),
        (
            json!({"capabilities": ["completion", "thinking"], "thinking": {"values": ["low", "medium", "high", "xhigh", "xhigh"], "default": "medium"}}),
            NormalizedValue::api_reported(ReasoningControlCapabilities::Granular {
                levels: ["low", "medium", "high", "xhigh"]
                    .into_iter()
                    .map(|level| ReasoningLevel::new(level).unwrap())
                    .collect(),
                can_disable: false,
                default: Some(GranularReasoningDefault::Level {
                    level: ReasoningLevel::new("medium").unwrap(),
                }),
            }),
            CapabilitySupport::Supported,
        ),
        (
            json!({"capabilities": ["completion", "thinking"], "thinking": {"values": ["low", "high"], "default": "medium"}}),
            NormalizedValue::api_reported(ReasoningControlCapabilities::Granular {
                levels: ["low", "high", "medium"]
                    .into_iter()
                    .map(|level| ReasoningLevel::new(level).unwrap())
                    .collect(),
                can_disable: false,
                default: Some(GranularReasoningDefault::Level {
                    level: ReasoningLevel::new("medium").unwrap(),
                }),
            }),
            CapabilitySupport::Supported,
        ),
        (
            json!({"capabilities": ["completion", "thinking"], "thinking": {"values": ["low", "high"], "default": false}}),
            NormalizedValue::api_reported(ReasoningControlCapabilities::Granular {
                levels: ["low", "high"]
                    .into_iter()
                    .map(|level| ReasoningLevel::new(level).unwrap())
                    .collect(),
                can_disable: true,
                default: Some(GranularReasoningDefault::Disabled),
            }),
            CapabilitySupport::Supported,
        ),
        (
            json!({"capabilities": ["completion", "thinking"], "thinking": {"values": [true], "default": false}}),
            NormalizedValue::api_reported(ReasoningControlCapabilities::Boolean {
                can_disable: true,
                default_enabled: Some(false),
            }),
            CapabilitySupport::Supported,
        ),
        (
            json!({"capabilities": ["completion", "thinking"], "thinking": {"values": [false, true], "default": "high"}}),
            NormalizedValue::api_reported(ReasoningControlCapabilities::Boolean {
                can_disable: true,
                default_enabled: None,
            }),
            CapabilitySupport::Supported,
        ),
        (
            json!({"capabilities": ["completion", "tools"]}),
            NormalizedValue::api_reported(ReasoningControlCapabilities::Unsupported),
            CapabilitySupport::Unsupported,
        ),
        (
            json!({"capabilities": ["completion", "thinking"]}),
            NormalizedValue::unknown(),
            CapabilitySupport::Supported,
        ),
    ] {
        let scripted_server = ScriptedServer::start(vec![
            ScriptedResponse::json(200, "OK", model_details),
            ScriptedResponse::json(200, "OK", json!({"models": []})),
            ScriptedResponse::json(200, "OK", json!({"models": []})),
        ]);
        let provider = OllamaProvider::builder()
            .endpoint(scripted_server.endpoint())
            .build()
            .unwrap();
        let model_information = provider
            .model_info(&ModelId::new("test-model").unwrap(), &TransportOptions::default())
            .await
            .unwrap();
        assert_eq!(model_information.capabilities.reasoning, expected_reasoning);
        assert_eq!(
            model_information.capabilities.support_for(ModelCapability::Reasoning),
            expected_support
        );
        scripted_server.finish();
    }
}
