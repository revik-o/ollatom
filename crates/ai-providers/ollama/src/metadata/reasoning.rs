use crate::metadata_values::NativeCapabilities;
use llm::{
    CapabilitySupport, GranularReasoningDefault, NormalizedValue, ReasoningControlCapabilities, ReasoningLevel,
    ReasoningMode,
};
use serde_json::{Map, Value};

pub(crate) fn extract_reasoning_capabilities(model_details: &Value) -> NormalizedValue<ReasoningControlCapabilities> {
    if let Some(thinking_metadata) = model_details.get("thinking").and_then(Value::as_object) {
        let reasoning_capabilities = parse_native_thinking_object(thinking_metadata);
        
        if reasoning_capabilities.value.is_some() {
            return reasoning_capabilities;
        }
    }

    let native_capabilities = NativeCapabilities::from_model(model_details);

    if native_capabilities.support_for("thinking") == CapabilitySupport::Unsupported {
        return NormalizedValue::api_reported(ReasoningControlCapabilities::Unsupported);
    }

    NormalizedValue::unknown()
}

fn parse_native_thinking_object(thinking: &Map<String, Value>) -> NormalizedValue<ReasoningControlCapabilities> {
    let Some(thinking_values) = thinking.get("values").and_then(Value::as_array) else {
        return NormalizedValue::unknown();
    };

    let mut can_disable = false;
    let mut can_enable = false;
    let mut levels = Vec::new();

    for reasoning_mode in thinking_values.iter().filter_map(parse_thinking_value) {
        match reasoning_mode {
            ReasoningMode::Disabled => can_disable = true,
            ReasoningMode::Enabled => can_enable = true,
            ReasoningMode::Level { level } if !levels.contains(&level) => levels.push(level),
            _ => {}
        }
    }

    let default_mode = thinking.get("default").and_then(parse_thinking_value);
    let can_disable_with_default = can_disable || matches!(&default_mode, Some(ReasoningMode::Disabled));

    if !levels.is_empty() {
        let default = match default_mode {
            Some(ReasoningMode::Disabled) => Some(GranularReasoningDefault::Disabled),
            Some(ReasoningMode::Level { level }) => {
                if !levels.contains(&level) {
                    levels.push(level.clone());
                }
                Some(GranularReasoningDefault::Level { level })
            }
            _ => None,
        };
        return NormalizedValue::api_reported(ReasoningControlCapabilities::Granular {
            levels,
            can_disable: can_disable_with_default,
            default,
        });
    }

    if can_enable {
        let default_enabled = match default_mode {
            Some(ReasoningMode::Enabled) => Some(true),
            Some(ReasoningMode::Disabled) => Some(false),
            _ => None,
        };
        return NormalizedValue::api_reported(ReasoningControlCapabilities::Boolean {
            can_disable: can_disable_with_default,
            default_enabled,
        });
    }

    if can_disable {
        return NormalizedValue::api_reported(ReasoningControlCapabilities::Unsupported);
    }

    NormalizedValue::unknown()
}

fn parse_thinking_value(thinking_value: &Value) -> Option<ReasoningMode> {
    match thinking_value {
        Value::Bool(false) => Some(ReasoningMode::Disabled),
        Value::Bool(true) => Some(ReasoningMode::Enabled),
        Value::String(thinking_level) => match thinking_level.trim().to_ascii_lowercase().as_str() {
            "false" | "none" => Some(ReasoningMode::Disabled),
            "true" => Some(ReasoningMode::Enabled),
            _ => ReasoningLevel::new(thinking_level)
                .ok()
                .map(|level| ReasoningMode::Level { level }),
        },
        _ => None,
    }
}
