use crate::{
    metadata::ModelInformationSources,
    metadata_normalization::normalized_context_window,
    request::{build_options, context_input_limit, validate_model_features},
};
use llm::{
    ContentBlock, ContextOverflowPolicy, LlmError, LlmOptions, ModelId, ProviderId, ProviderRunRequest, RunId,
    RunLimits, UserMessage,
};
use serde_json::json;

fn request() -> ProviderRunRequest {
    ProviderRunRequest {
        run_id: RunId(1),
        provider: ProviderId::new("ollama").unwrap(),
        model: ModelId::new("test-model").unwrap(),
        system_prompt: None,
        context: Vec::new(),
        user_message: UserMessage::new([ContentBlock::Binary {
            media_type: " image/png; charset=binary".into(),
            filename: None,
            data: vec![1],
        }]),
        options: LlmOptions::default(),
        tools: Vec::new(),
        limits: RunLimits::default(),
    }
}

#[test]
fn media_capability_uses_normalized_media_type() {
    let request = request();
    let error = validate_model_features(&json!({"capabilities": ["completion"]}), &request).unwrap_err();
    assert!(matches!(error, LlmError::UnsupportedOption(option) if option == "images"));
}

#[test]
fn metadata_and_runtime_use_the_same_discovered_context_length() {
    let model =
        json!({"context_length": 2048, "details": {"context_length": 1024}, "model_info": {"context_length": 512}});
    let sources = ModelInformationSources::new(&model, None, None);
    let reported = normalized_context_window(&sources).value.map(u64::from);
    assert_eq!(reported, Some(512));
    assert_eq!(context_input_limit(&request(), &model, None), reported);
}

#[test]
fn strict_summarization_is_supported_with_context_optimization() {
    let mut request = request();
    request.options.context.overflow_policy = Some(ContextOverflowPolicy::Summarize);
    request.options.context.optimization = true;
    let options = build_options(&request, &json!({})).unwrap();
    assert!(options.warnings.is_empty());
    assert_eq!(options.native_options["truncate"], json!(false));
}
