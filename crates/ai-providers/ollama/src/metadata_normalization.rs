use super::{
    metadata::ModelInformationSources,
    metadata_values::{first_string, first_unsigned_integer, model_info_value},
};
use llm::{ModelId, ModelState, NormalizedValue};

pub(super) fn normalized_display_name(
    model_identifier: &ModelId,
    sources: &ModelInformationSources<'_>,
) -> NormalizedValue<String> {
    let reported_display_name = first_string([
        sources.model_details.get("name"),
        sources.model_tag.and_then(|value| value.get("name")),
    ]);

    match reported_display_name {
        Some(display_name) => NormalizedValue::api_reported(display_name),
        None => NormalizedValue::inferred(model_identifier.as_str().to_string()),
    }
}

pub(super) fn normalized_context_window(sources: &ModelInformationSources<'_>) -> NormalizedValue<u32> {
    NormalizedValue::from_optional_api_reported(
        extract_context_length(sources).and_then(|value| u32::try_from(value).ok()),
    )
}

pub(super) fn extract_context_length(sources: &ModelInformationSources<'_>) -> Option<u64> {
    first_unsigned_integer([
        sources
            .architecture_information
            .and_then(|value| value.get("context_length")),
        sources.model_details.get("context_length"),
        sources.details.and_then(|value| value.get("context_length")),
        sources.model_tag.and_then(|value| value.get("context_length")),
    ])
    .or_else(|| {
        sources
            .architecture_information
            .and_then(|value| model_info_value(value, "context_length"))
            .and_then(super::metadata_values::parse_unsigned_integer)
    })
}

pub(super) fn normalized_maximum_output_tokens(sources: &ModelInformationSources<'_>) -> NormalizedValue<u32> {
    let maximum_output_tokens = first_unsigned_integer([
        sources
            .architecture_information
            .and_then(|value| value.get("max_output_tokens")),
        sources.model_details.get("max_output_tokens"),
        sources.details.and_then(|value| value.get("max_output_tokens")),
    ])
    .or_else(|| {
        sources
            .architecture_information
            .and_then(|value| model_info_value(value, "max_output_tokens"))
            .and_then(super::metadata_values::parse_unsigned_integer)
    })
    .and_then(|value| u32::try_from(value).ok());

    NormalizedValue::from_optional_api_reported(maximum_output_tokens)
}

pub(super) fn normalized_quantization(sources: &ModelInformationSources<'_>) -> NormalizedValue<String> {
    NormalizedValue::from_optional_api_reported(first_string([
        sources.details.and_then(|value| value.get("quantization_level")),
        sources.details.and_then(|value| value.get("quantization")),
        sources.model_tag.and_then(|value| value.get("quantization_level")),
    ]))
}

pub(super) fn normalized_owner(
    model_identifier: &ModelId,
    sources: &ModelInformationSources<'_>,
) -> NormalizedValue<String> {
    let reported_owner = first_string([
        sources.model_details.get("owner"),
        sources.details.and_then(|value| value.get("owner")),
        sources.details.and_then(|value| value.get("family")),
        sources
            .details
            .and_then(|value| value.get("families").and_then(|families| families.get(0))),
    ]);

    match reported_owner {
        Some(owner) => NormalizedValue::api_reported(owner),
        None => match super::metadata_values::derive_owner_from_model_id(model_identifier.as_str()) {
            Some(owner) => NormalizedValue::inferred(owner),
            None => NormalizedValue::unknown(),
        },
    }
}

pub(super) fn normalized_model_state(
    has_model_tag: bool,
    has_model_details: bool,
    is_running: bool,
) -> NormalizedValue<ModelState> {
    if is_running {
        NormalizedValue::api_reported(ModelState::Available)
    } else if has_model_tag || has_model_details {
        NormalizedValue::inferred(ModelState::Unloaded)
    } else {
        NormalizedValue::inferred(ModelState::Missing)
    }
}
