use super::metadata::NativeModelListEntry;
use llm::{CapabilitySupport, ModelCapability, ModelScope, ProviderCapabilities};
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) fn model_info_value<'a>(model_info: &'a Value, suffix: &str) -> Option<&'a Value> {
    let model_information = model_info.as_object()?;

    if let Some(exact_value) = model_information.get(suffix) {
        return Some(exact_value);
    }

    if let Some(preferred_architecture) = model_information.get("general.architecture").and_then(Value::as_str)
        && let Some(preferred_value) = model_information.get(&format!("{preferred_architecture}.{suffix}"))
    {
        return Some(preferred_value);
    }

    let mut suffix_matches = model_information
        .iter()
        .filter_map(|(key, value)| key.ends_with(&format!(".{suffix}")).then_some(value));

    let unique_match = suffix_matches.next()?;

    suffix_matches.next().is_none().then_some(unique_match)
}

pub(super) fn derive_owner_from_model_id(model_id: &str) -> Option<String> {
    let mut components = model_id.split('/');
    let first_component = components.next()?;

    if first_component == "hf.co" {
        components.next().map(ToString::to_string)
    } else if model_id.contains('/') {
        Some(first_component.to_string())
    } else {
        None
    }
}

pub(super) fn native_model_is_remote(
    model_tag: Option<&NativeModelListEntry>,
    running_model: Option<&NativeModelListEntry>,
) -> bool {
    [
        model_tag.map(NativeModelListEntry::raw_value),
        running_model.map(NativeModelListEntry::raw_value),
    ]
    .into_iter()
    .flatten()
    .any(|value| {
        value.as_object().is_some_and(|object| {
            ["remote", "remote_model", "remote_host", "remote_url", "cloud"]
                .iter()
                .any(|key| {
                    object.get(*key).is_some_and(|entry| match entry {
                        Value::Bool(value) => *value,
                        Value::String(value) => !value.is_empty(),
                        Value::Null => false,
                        _ => true,
                    })
                })
        })
    })
}

pub(super) fn model_matches_scope(scope: ModelScope, is_remote: bool, is_loaded: bool) -> bool {
    match scope {
        ModelScope::All => true,
        ModelScope::Local => !is_remote,
        ModelScope::Remote => is_remote,
        ModelScope::Loaded => is_loaded,
    }
}

pub(super) fn first_unsigned_integer<'a>(values: impl IntoIterator<Item = Option<&'a Value>>) -> Option<u64> {
    values.into_iter().flatten().find_map(parse_unsigned_integer)
}

pub(super) fn parse_unsigned_integer(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|string| string.parse().ok()))
}

pub(super) fn parse_parameter_value(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(parse_parameter_count))
}

pub(super) fn first_string<'a>(values: impl IntoIterator<Item = Option<&'a Value>>) -> Option<String> {
    values
        .into_iter()
        .flatten()
        .find_map(|value| value.as_str().map(ToString::to_string))
}

fn parse_parameter_count(value: &str) -> Option<u64> {
    let normalized = value.trim().to_ascii_uppercase().replace(',', "");
    let (numeric_text, multiplier) = match normalized.chars().last() {
        Some('T') => (normalized.strip_suffix('T')?, 1_000_000_000_000_u128),
        Some('B') => (normalized.strip_suffix('B')?, 1_000_000_000_u128),
        Some('M') => (normalized.strip_suffix('M')?, 1_000_000_u128),
        Some('K') => (normalized.strip_suffix('K')?, 1_000_u128),
        Some(_) => (normalized.as_str(), 1_u128),
        None => return None,
    };

    parse_scaled_parameter_count(numeric_text.trim(), multiplier)
}

fn parse_scaled_parameter_count(numeric_text: &str, multiplier: u128) -> Option<u64> {
    let mut decimal_parts = numeric_text.split('.');
    let integer_text = decimal_parts.next()?;
    let fractional_text = decimal_parts.next();

    if decimal_parts.next().is_some() || integer_text.is_empty() && fractional_text.is_none_or(str::is_empty) {
        return None;
    }

    let integer_value = if integer_text.is_empty() {
        0
    } else {
        integer_text.parse::<u128>().ok()?
    };

    let scaled_integer = integer_value.checked_mul(multiplier)?;

    let scaled_fraction = match fractional_text {
        Some("") | None => 0,
        Some(fractional_text) => {
            let fractional_value = fractional_text.parse::<u128>().ok()?;
            let fractional_digit_count = u32::try_from(fractional_text.len()).ok()?;
            let fractional_scale = 10_u128.checked_pow(fractional_digit_count)?;
            fractional_value
                .checked_mul(multiplier)?
                .checked_add(fractional_scale.checked_div(2)?)?
                .checked_div(fractional_scale)?
        }
    };

    u64::try_from(scaled_integer.checked_add(scaled_fraction)?).ok()
}

pub(super) struct NativeCapabilities {
    reported: bool,
    valid_array: bool,
    names: Vec<String>,
}

impl NativeCapabilities {
    pub(super) fn from_model(model: &Value) -> Self {
        Self::from_sources(model, None, None)
    }

    pub(super) fn from_sources(show: &Value, tag: Option<&Value>, running: Option<&Value>) -> Self {
        let value = show
            .get("capabilities")
            .or_else(|| tag.and_then(|value| value.get("capabilities")))
            .or_else(|| running.and_then(|value| value.get("capabilities")));
        let array = value
            .and_then(Value::as_array)
            .filter(|capabilities| capabilities.iter().all(Value::is_string));
        let names = array
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(ToString::to_string)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
            
        Self {
            reported: value.is_some(),
            valid_array: array.is_some(),
            names,
        }
    }

    pub(super) fn reported(&self) -> bool {
        self.reported
    }

    pub(super) fn support_for(&self, native_capability_name: &str) -> CapabilitySupport {
        if !self.valid_array {
            return CapabilitySupport::Unknown;
        }

        if self.contains(native_capability_name) {
            CapabilitySupport::Supported
        } else {
            CapabilitySupport::Unsupported
        }
    }

    pub(super) fn contains(&self, name: &str) -> bool {
        self.names.iter().any(|value| value.eq_ignore_ascii_case(name))
    }

    pub(super) fn names(&self) -> &[String] {
        &self.names
    }

    pub(super) fn apply(&self, capabilities: &mut ProviderCapabilities) {
        for (native_capability_name, model_capability) in [
            ("completion", ModelCapability::ChatCompletion),
            ("tools", ModelCapability::Tools),
            ("vision", ModelCapability::Images),
            ("audio", ModelCapability::Audio),
            ("thinking", ModelCapability::Reasoning),
        ] {
            capabilities
                .features
                .insert(model_capability, self.support_for(native_capability_name));
        }
    }
}
