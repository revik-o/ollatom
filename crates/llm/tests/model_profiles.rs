use llm::{GenerationOptions, ModelId, ModelProfileCatalog, SamplingProfile};

fn model(name: &str) -> ModelId {
    ModelId::new(name).unwrap()
}

fn generation(profile: SamplingProfile) -> GenerationOptions {
    GenerationOptions {
        profile,
        ..Default::default()
    }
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
fn precise_bonsai_thinking_penalties_allow_explicit_overrides() {
    let catalog = ModelProfileCatalog::built_in().unwrap();
    let model_id = model("bonsai-2:4b");
    let mut options = generation(SamplingProfile::Precise);
    let thinking = catalog.resolve(&model_id, true, &options);
    assert_eq!(thinking.presence_penalty, Some(1.0));
    assert_eq!(thinking.repeat_penalty, Some(1.05));
    assert_eq!(catalog.resolve(&model_id, false, &options).presence_penalty, None);

    for presence_penalty in [-0.5, 0.0] {
        options.presence_penalty = Some(presence_penalty);
        assert_eq!(
            catalog.resolve(&model_id, true, &options).presence_penalty,
            Some(presence_penalty)
        );
    }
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
        "{presence_penalty: .nan}",
        "{presence_penalty: .inf}",
        "{presence_penalty: -.inf}",
        "{presence_penalty: -2.1}",
        "{presence_penalty: 2.1}",
        "{typo: 0.5}",
    ] {
        let invalid = family_yaml("invalid", 100, "[invalid]", parameters);
        assert!(
            ModelProfileCatalog::from_yaml(&[default, ("invalid.yaml", &invalid)]).is_err(),
            "{parameters}"
        );
    }

    for presence_penalty in [-2.0, 0.0, 2.0] {
        let parameters = format!("{{presence_penalty: {presence_penalty}}}");
        let valid = family_yaml("valid", 100, "[valid]", &parameters);
        assert!(ModelProfileCatalog::from_yaml(&[default, ("valid.yaml", &valid)]).is_ok());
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

#[test]
fn thinking_history_rules_apply_only_to_matching_family_and_tag_prefixes() {
    let profile = family_yaml("example", 100, "[example]", "{temperature: 0.5}");
    let configured = format!("{profile}omit_thinking_history_for_tags: [Small, large]\n");
    let catalog =
        ModelProfileCatalog::from_yaml(&[("default.yaml", DEFAULT_YAML), ("example.yaml", &configured)]).unwrap();

    assert!(catalog.omit_thinking_history(&model("example:small")));
    assert!(catalog.omit_thinking_history(&model("org/EXAMPLE:LARGE-q4")));
    assert!(!catalog.omit_thinking_history(&model("example")));
    assert!(!catalog.omit_thinking_history(&model("example:medium")));
    assert!(!catalog.omit_thinking_history(&model("unrelated:small")));

    let invalid = format!("{profile}omit_thinking_history_for_tags: [' ']\n");
    assert!(ModelProfileCatalog::from_yaml(&[("default.yaml", DEFAULT_YAML), ("example.yaml", &invalid)]).is_err());
}
