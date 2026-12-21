#[test]
fn fluent_request_builder_accepts_the_complete_developer_surface() {
    let _request = llm::Llm::init("ollama")
        .model("qwen3:4b")
        .reasoning("medium")
        .sampling(llm::SamplingProfile::Precise)
        .temperature(0.35)
        .min_p(0.05)
        .trusted_folders(["/tmp/work"])
        .trusted_commands(["cargo test(?: .*)?"])
        .allowed(llm::ALL_FILESYSTEM_ACCESS | llm::ALL_USER_COMMANDS)
        .on_reasoning_delta(|delta| async move {
            let _: String = delta;
        })
        .on_response_delta(|delta| async move {
            let _: String = delta;
        })
        .on_usage(|usage| async move {
            let _: llm::Usage = usage;
        })
        .user_message("hello");
}

#[test]
fn generation_options_serialize_with_the_public_field_names() {
    let options = llm::GenerationOptions {
        profile: llm::SamplingProfile::Precise,
        max_output_tokens: Some(128),
        temperature: Some(0.2),
        max_token_choices: Some(40),
        diversity_threshold: Some(0.9),
        min_probability: Some(0.05),
        repeat_penalty: Some(1.1),
        stop_sequences: Some(vec!["END".into()]),
    };
    let serialized = serde_json::to_value(options).unwrap();
    assert_eq!(serialized["profile"], serde_json::json!("precise"));
    assert_eq!(serialized["max_token_choices"], serde_json::json!(40));
    let serialized_diversity_threshold = serialized["diversity_threshold"].as_f64().unwrap();
    assert!((serialized_diversity_threshold - 0.9).abs() < 1e-6);
    assert!((serialized["min_probability"].as_f64().unwrap() - 0.05).abs() < 1e-6);
    assert!(serialized.get("top_p").is_none());
    assert!(serialized.get("top_k").is_none());
}

#[test]
fn existing_generation_options_without_a_sampling_profile_default_to_auto() {
    let options: llm::GenerationOptions = serde_json::from_value(serde_json::json!({
        "temperature": 0.25,
        "min_probability": 0.05
    }))
    .unwrap();
    assert_eq!(options.profile, llm::SamplingProfile::Auto);
    assert_eq!(options.temperature, Some(0.25));
    assert_eq!(options.min_probability, Some(0.05));
    assert_eq!(
        "Balanced".parse::<llm::SamplingProfile>().unwrap(),
        llm::SamplingProfile::Balanced
    );
    assert!("unknown".parse::<llm::SamplingProfile>().is_err());
}

#[test]
fn boolean_reasoning_modes_cannot_be_granular_levels() {
    for reasoning_mode in ["enabled", "disabled", " Enabled ", "DISABLED"] {
        assert!(matches!(
            llm::ReasoningLevel::new(reasoning_mode),
            Err(llm::LlmError::UnsupportedReasoning(_))
        ));
        assert!(matches!(
            format!("level:{}", reasoning_mode.trim()).parse::<llm::ReasoningMode>(),
            Err(llm::LlmError::UnsupportedReasoning(_))
        ));
        assert!(serde_json::from_value::<llm::ReasoningLevel>(serde_json::json!(reasoning_mode)).is_err());
    }
    assert_eq!(
        "enabled".parse::<llm::ReasoningMode>().unwrap(),
        llm::ReasoningMode::Enabled
    );
    assert_eq!(
        "disabled".parse::<llm::ReasoningMode>().unwrap(),
        llm::ReasoningMode::Disabled
    );
}
