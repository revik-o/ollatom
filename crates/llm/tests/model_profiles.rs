use llm::{GenerationOptions, ModelId, ModelProfileCatalog, ModelThinkingMode, SamplingParameters, SamplingProfile};

fn model(name: &str) -> ModelId {
    ModelId::new(name).unwrap()
}

fn generation(profile: SamplingProfile) -> GenerationOptions {
    GenerationOptions {
        profile,
        ..Default::default()
    }
}

#[test]
fn built_in_catalog_resolves_auto_gemma4_qwen3_and_default_recipes() {
    let catalog = ModelProfileCatalog::built_in().unwrap();
    assert!(std::ptr::eq(catalog, ModelProfileCatalog::built_in().unwrap()));

    let gemma4 = model("gemma4:e2b");
    for thinking in [false, true] {
        assert_eq!(
            catalog.resolve(&gemma4, thinking, &generation(SamplingProfile::Auto)),
            SamplingParameters::default()
        );
    }

    let precise = generation(SamplingProfile::Precise);
    let thinking = catalog.resolve(&gemma4, true, &precise);
    let non_thinking = catalog.resolve(&gemma4, false, &precise);
    assert_eq!(
        thinking,
        SamplingParameters {
            temperature: Some(0.3),
            diversity_threshold: Some(0.9),
            max_token_choices: Some(64),
            min_probability: Some(0.05),
            repeat_penalty: Some(1.05),
        }
    );
    assert_eq!(
        non_thinking,
        SamplingParameters {
            temperature: Some(0.1),
            max_token_choices: Some(40),
            ..thinking.clone()
        }
    );
    assert_eq!(catalog.thinking_mode(&gemma4), ModelThinkingMode::Boolean);

    let qwen3 = model("Qwen3:4b");
    assert_eq!(
        catalog.resolve(&qwen3, true, &precise),
        SamplingParameters {
            temperature: Some(0.6),
            diversity_threshold: Some(0.95),
            max_token_choices: Some(20),
            min_probability: Some(0.0),
            repeat_penalty: None,
        }
    );
    assert_eq!(
        catalog.resolve(&qwen3, false, &precise),
        SamplingParameters {
            temperature: Some(0.3),
            diversity_threshold: Some(0.8),
            max_token_choices: Some(20),
            min_probability: Some(0.05),
            repeat_penalty: None,
        }
    );

    assert_eq!(
        catalog.resolve(&model("unknown-model"), false, &precise),
        SamplingParameters {
            temperature: Some(0.2),
            diversity_threshold: Some(0.9),
            max_token_choices: Some(40),
            min_probability: Some(0.05),
            repeat_penalty: Some(1.08),
        }
    );
    assert_eq!(
        catalog
            .resolve(&gemma4, false, &generation(SamplingProfile::Balanced))
            .temperature,
        Some(0.6)
    );
    assert_eq!(
        catalog
            .resolve(&gemma4, true, &generation(SamplingProfile::Creative))
            .temperature,
        Some(1.0)
    );
}

#[test]
fn catalog_recognizes_namespaced_reasoning_model_families() {
    let catalog = ModelProfileCatalog::built_in().unwrap();
    let deepseek_r1 = model("deepseek-ai/DeepSeek-R1");
    let gpt_oss = model("openai/gpt-oss-20b");

    assert_eq!(catalog.thinking_mode(&deepseek_r1), ModelThinkingMode::Boolean);
    assert_eq!(catalog.thinking_mode(&gpt_oss), ModelThinkingMode::Granular);
    assert_eq!(
        catalog.resolve(&deepseek_r1, true, &generation(SamplingProfile::Balanced)),
        SamplingParameters {
            temperature: Some(0.6),
            diversity_threshold: Some(0.95),
            ..Default::default()
        }
    );
    assert_eq!(
        catalog.resolve(&gpt_oss, true, &generation(SamplingProfile::Precise)),
        SamplingParameters {
            temperature: Some(1.0),
            diversity_threshold: Some(1.0),
            ..Default::default()
        }
    );
}

#[test]
fn explicit_sampling_overrides_are_field_specific_and_auto_preserves_them() {
    let catalog = ModelProfileCatalog::built_in().unwrap();
    let model = model("gemma4:e2b");
    let mut options = generation(SamplingProfile::Precise);
    options.temperature = Some(0.35);
    options.min_probability = Some(0.07);
    assert_eq!(
        catalog.resolve(&model, true, &options),
        SamplingParameters {
            temperature: Some(0.35),
            diversity_threshold: Some(0.9),
            max_token_choices: Some(64),
            min_probability: Some(0.07),
            repeat_penalty: Some(1.05),
        }
    );
    options.profile = SamplingProfile::Auto;
    assert_eq!(
        catalog.resolve(&model, true, &options),
        SamplingParameters {
            temperature: Some(0.35),
            min_probability: Some(0.07),
            ..Default::default()
        }
    );
    options.diversity_threshold = Some(0.8);
    options.max_token_choices = Some(10);
    options.repeat_penalty = Some(1.02);
    options.profile = SamplingProfile::Creative;
    assert_eq!(
        catalog.resolve(&model, false, &options),
        SamplingParameters {
            temperature: Some(0.35),
            diversity_threshold: Some(0.8),
            max_token_choices: Some(10),
            min_probability: Some(0.07),
            repeat_penalty: Some(1.02),
        }
    );
}

const DEFAULT_YAML: &str = include_str!("../profiles/default.yaml");

fn family_yaml(family: &str, priority: i32, prefixes: &str, parameters: &str) -> String {
    format!(
        "family: {family}\npriority: {priority}\nmatch_prefixes: {prefixes}\nthinking: auto\nprofiles:\n  precise:\n    default: {parameters}\n  balanced:\n    default: {parameters}\n  creative:\n    default: {parameters}\n"
    )
}

#[test]
fn priority_then_matching_prefix_length_and_family_name_define_resolution_order() {
    let lower = family_yaml("long", 100, "[qwen3-coder]", "{temperature: 0.1}");
    let higher = family_yaml("higher", 200, "[qwen3]", "{temperature: 0.2}");
    let general = family_yaml("general", 100, "[qwen3, irrelevant-long-prefix]", "{temperature: 0.3}");
    let model_id = model("qwen3-coder:32b");
    let precise = generation(SamplingProfile::Precise);
    let entries = [
        ("default.yaml", DEFAULT_YAML),
        ("long.yaml", lower.as_str()),
        ("higher.yaml", higher.as_str()),
        ("general.yaml", general.as_str()),
    ];
    for ordered in [entries, [entries[3], entries[2], entries[1], entries[0]]] {
        let catalog = ModelProfileCatalog::from_yaml(&ordered).unwrap();
        assert_eq!(catalog.resolve(&model_id, false, &precise).temperature, Some(0.2));
    }
    let catalog = ModelProfileCatalog::from_yaml(&[entries[0], entries[1], entries[3]]).unwrap();
    assert_eq!(catalog.resolve(&model_id, false, &precise).temperature, Some(0.1));

    let alphabetically_first = family_yaml("alpha", 100, "[name]", "{temperature: 0.4}");
    let alphabetically_last = family_yaml("omega", 100, r#"["org/"]"#, "{temperature: 0.9}");
    let catalog = ModelProfileCatalog::from_yaml(&[
        ("default.yaml", DEFAULT_YAML),
        ("omega.yaml", &alphabetically_last),
        ("alpha.yaml", &alphabetically_first),
    ])
    .unwrap();
    assert_eq!(
        catalog.resolve(&model("org/name"), false, &precise).temperature,
        Some(0.4)
    );
}

#[test]
fn catalog_rejects_unknown_fields_invalid_sampling_values_and_ambiguous_families() {
    let default = ("default.yaml", DEFAULT_YAML);
    for parameters in [
        "{temperature: -0.1}",
        "{temperature: .nan}",
        "{temperature: .inf}",
        "{top_p: -0.1}",
        "{top_p: 1.1}",
        "{top_k: 0}",
        "{min_p: -0.1}",
        "{min_p: 1.1}",
        "{repeat_penalty: 0.0}",
        "{repeat_penalty: -0.5}",
        "{typo: 0.5}",
    ] {
        let invalid = family_yaml("invalid", 100, "[invalid]", parameters);
        assert!(
            ModelProfileCatalog::from_yaml(&[default, ("invalid.yaml", &invalid)]).is_err(),
            "{parameters}"
        );
    }

    let valid = family_yaml(
        "family",
        100,
        "[model]",
        "{temperature: 0.0, top_p: 1.0, top_k: 1, min_p: 0.0, repeat_penalty: 1.0}",
    );
    let duplicate_family = family_yaml("Family", 200, "[other]", "{temperature: 0.5}");
    let duplicate_prefix = family_yaml("other", 100, "[MODEL]", "{temperature: 0.5}");
    assert!(ModelProfileCatalog::from_yaml(&[default, ("valid.yaml", &valid)]).is_ok());
    assert!(
        ModelProfileCatalog::from_yaml(&[default, ("valid.yaml", &valid), ("duplicate.yaml", &duplicate_family)])
            .is_err()
    );
    assert!(
        ModelProfileCatalog::from_yaml(&[default, ("valid.yaml", &valid), ("collision.yaml", &duplicate_prefix)])
            .is_err()
    );
    assert!(ModelProfileCatalog::from_yaml(&[("valid.yaml", &valid)]).is_err());

    let unknown_field = format!("{valid}unexpected: true\n");
    assert!(ModelProfileCatalog::from_yaml(&[default, ("unknown.yaml", &unknown_field)]).is_err());
}
