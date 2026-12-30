pub(super) use super::provider_content_validation::{validate_context, validate_user_message};
use super::{ProviderRegistration, option_validation::validate_option_values};
use crate::{
    CapabilitySupport, GenerationOptions, LlmError, LlmOptions, LocalOptionPhase, LocalRuntimeOptions, ModelCapability,
    OptionHandlingMode, ProviderCapabilities, ReasoningMode,
};
use std::collections::BTreeMap;

pub(crate) fn negotiate_options(
    registration: &ProviderRegistration,
    options: &mut LlmOptions,
) -> Result<Vec<String>, LlmError> {
    validate_option_values(options)?;

    let provider_capabilities = registration.provider.capabilities();
    let mut warning_messages = Vec::new();

    negotiate_reasoning_options(options, &provider_capabilities, &mut warning_messages)?;
    negotiate_generation_options(options, &provider_capabilities, &mut warning_messages)?;
    negotiate_local_runtime_options(options, &provider_capabilities, &mut warning_messages)?;

    Ok(warning_messages)
}

fn negotiate_reasoning_options(
    options: &mut LlmOptions,
    provider_capabilities: &ProviderCapabilities,
    warning_messages: &mut Vec<String>,
) -> Result<(), LlmError> {
    let reasoning_capability_support = provider_capabilities.support_for(ModelCapability::Reasoning);
    let reasoning_is_unavailable = reasoning_capability_support == CapabilitySupport::Unsupported;

    if options.reasoning.mode != ReasoningMode::Auto && reasoning_is_unavailable {
        handle_unsupported_reasoning_mode(options, warning_messages)?;
    }

    let token_budget_is_unsupported = options.reasoning.budget_tokens.is_some()
        && (reasoning_is_unavailable || provider_capabilities.reasoning_token_budget == CapabilitySupport::Unsupported);

    if token_budget_is_unsupported {
        handle_unsupported_option(options.handling, "reasoning.budget_tokens", warning_messages)?;
        options.reasoning.budget_tokens = None;
    }

    Ok(())
}

fn handle_unsupported_reasoning_mode(
    options: &mut LlmOptions,
    warning_messages: &mut Vec<String>,
) -> Result<(), LlmError> {
    if options.handling == OptionHandlingMode::Strict {
        return Err(LlmError::UnsupportedReasoning(format!("{:?}", options.reasoning.mode)));
    }

    warning_messages.push(format!(
        "provider ignored unsupported reasoning mode {:?}",
        options.reasoning.mode
    ));
    options.reasoning.mode = ReasoningMode::Auto;
    Ok(())
}

fn negotiate_generation_options(
    options: &mut LlmOptions,
    provider_capabilities: &ProviderCapabilities,
    warning_messages: &mut Vec<String>,
) -> Result<(), LlmError> {
    let GenerationOptions {
        profile: _,
        max_output_tokens,
        temperature,
        diversity_threshold,
        max_token_choices,
        min_probability,
        repeat_penalty,
        presence_penalty,
        stop_sequences,
    } = &mut options.generation;

    macro_rules! negotiate {
        ($field:ident) => {
            negotiate_option(
                $field,
                stringify!($field),
                options.handling,
                &provider_capabilities.generation_options,
                false,
                warning_messages,
            )?
        };
    }
    negotiate!(max_output_tokens);
    negotiate!(temperature);
    negotiate!(diversity_threshold);
    negotiate!(max_token_choices);
    negotiate!(min_probability);
    negotiate!(repeat_penalty);
    negotiate!(presence_penalty);
    negotiate!(stop_sequences);
    Ok(())
}

fn negotiate_local_runtime_options(
    options: &mut LlmOptions,
    provider_capabilities: &ProviderCapabilities,
    warning_messages: &mut Vec<String>,
) -> Result<(), LlmError> {
    let LocalRuntimeOptions {
        context_size,
        evaluation_batch_size,
        threads,
        gpu_usage_percentage,
        keep_alive_seconds,
        required_phase,
    } = &mut options.local;

    let requested_phase_is_unsupported = required_phase.is_some_and(|phase| phase != LocalOptionPhase::PerRequest);

    macro_rules! negotiate {
        ($field:ident) => {
            negotiate_option(
                $field,
                stringify!($field),
                options.handling,
                &provider_capabilities.local_runtime_options,
                requested_phase_is_unsupported
                    || provider_capabilities
                        .local_option_phases
                        .get(stringify!($field))
                        .is_some_and(|phase| *phase != LocalOptionPhase::PerRequest),
                warning_messages,
            )?
        };
    }

    negotiate!(context_size);
    negotiate!(evaluation_batch_size);
    negotiate!(threads);
    negotiate!(gpu_usage_percentage);
    negotiate!(keep_alive_seconds);
    Ok(())
}

fn negotiate_option<T>(
    option: &mut Option<T>,
    name: &str,
    handling: OptionHandlingMode,
    supported: &BTreeMap<String, CapabilitySupport>,
    phase_is_unsupported: bool,
    warnings: &mut Vec<String>,
) -> Result<(), LlmError> {
    if option.is_some() && (supported.get(name) == Some(&CapabilitySupport::Unsupported) || phase_is_unsupported) {
        handle_unsupported_option(handling, name, warnings)?;
        *option = None;
    }
    Ok(())
}

fn handle_unsupported_option(
    option_handling_mode: OptionHandlingMode,
    option_name: &str,
    warning_messages: &mut Vec<String>,
) -> Result<(), LlmError> {
    match option_handling_mode {
        OptionHandlingMode::Strict => Err(LlmError::UnsupportedOption(option_name.into())),
        OptionHandlingMode::BestEffort => {
            warning_messages.push(format!("provider ignored unsupported option {option_name}"));
            Ok(())
        }
    }
}
