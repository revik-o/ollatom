#[path = "../src/api/application_llm.rs"]
#[allow(dead_code)]
mod application_llm;

use application_llm::ModelReasoningCapabilities;
use llm::{GranularReasoningDefault, ReasoningControlCapabilities, ReasoningLevel, ValueProvenance};

#[test]
fn granular_reasoning_capabilities_preserve_the_desktop_serialization_contract() {
    let reasoning_level = ReasoningLevel::new("medium").unwrap();
    for (reasoning_default, serialized_default) in [
        (
            GranularReasoningDefault::Disabled,
            serde_json::json!({"mode": "disabled"}),
        ),
        (
            GranularReasoningDefault::Level {
                level: reasoning_level.clone(),
            },
            serde_json::json!({"mode": "level", "level": "medium"}),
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
            serde_json::to_value(reasoning_capabilities).unwrap(),
            serde_json::json!({
                "kind": "granular",
                "levels": ["medium"],
                "canDisable": true,
                "default": serialized_default,
                "provenance": "api_reported"
            })
        );
    }
}
