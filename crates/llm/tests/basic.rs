use llm::{
    ALL_FILESYSTEM_ACCESS, ALL_USER_COMMANDS, GenerationOptions, Llm, LlmError, ReasoningLevel, ReasoningMode,
    SamplingProfile, Usage,
};
use serde_json::{from_value, json, to_value};

#[test]
fn fluent_request_builder_accepts_the_complete_developer_surface() {
    let _request = Llm::init("ollama")
        .model("qwen3:4b")
        .reasoning("medium")
        .sampling(SamplingProfile::Precise)
        .temperature(0.35)
        .min_p(0.05)
        .presence_penalty(1.0)
        .trusted_folders(["/tmp/work"])
        .trusted_commands(["cargo test(?: .*)?"])
        .allowed(ALL_FILESYSTEM_ACCESS | ALL_USER_COMMANDS)
        .on_reasoning_delta(|delta| async move {
            let _: String = delta;
        })
        .on_response_delta(|delta| async move {
            let _: String = delta;
        })
        .on_usage(|usage| async move {
            let _: Usage = usage;
        })
        .user_message("hello");
}

#[test]
fn generation_options_serialize_with_the_public_field_names() {
    let options = GenerationOptions {
        profile: SamplingProfile::Precise,
        max_output_tokens: Some(128),
        temperature: Some(0.2),
        max_token_choices: Some(40),
        diversity_threshold: Some(0.9),
        min_probability: Some(0.05),
        repeat_penalty: Some(1.1),
        presence_penalty: Some(-0.5),
        stop_sequences: Some(vec!["END".into()]),
    };
    let serialized = to_value(options).unwrap();
    assert_eq!(serialized["presence_penalty"], json!(-0.5));
    assert_eq!(serialized["profile"], json!("precise"));
    assert_eq!(serialized["max_token_choices"], json!(40));
    let serialized_diversity_threshold = serialized["diversity_threshold"].as_f64().unwrap();
    assert!((serialized_diversity_threshold - 0.9).abs() < 1e-6);
    assert!((serialized["min_probability"].as_f64().unwrap() - 0.05).abs() < 1e-6);
    assert!(serialized.get("top_p").is_none());
    assert!(serialized.get("top_k").is_none());
}

#[test]
fn existing_generation_options_without_a_sampling_profile_default_to_auto() {
    let options: GenerationOptions = from_value(json!({
        "temperature": 0.25,
        "min_probability": 0.05
    }))
    .unwrap();
    assert_eq!(options.profile, SamplingProfile::Auto);
    assert_eq!(options.temperature, Some(0.25));
    assert_eq!(options.min_probability, Some(0.05));
    assert_eq!(
        "Balanced".parse::<SamplingProfile>().unwrap(),
        SamplingProfile::Balanced
    );
    assert!("unknown".parse::<SamplingProfile>().is_err());
}

#[test]
fn boolean_reasoning_modes_cannot_be_granular_levels() {
    for reasoning_mode in ["enabled", "disabled", " Enabled ", "DISABLED"] {
        assert!(matches!(
            ReasoningLevel::new(reasoning_mode),
            Err(LlmError::UnsupportedReasoning(_))
        ));
        assert!(matches!(
            format!("level:{}", reasoning_mode.trim()).parse::<ReasoningMode>(),
            Err(LlmError::UnsupportedReasoning(_))
        ));
        assert!(from_value::<ReasoningLevel>(json!(reasoning_mode)).is_err());
    }
    assert_eq!("enabled".parse::<ReasoningMode>().unwrap(), ReasoningMode::Enabled);
    assert_eq!("disabled".parse::<ReasoningMode>().unwrap(), ReasoningMode::Disabled);
}
