use crate::{
    metadata::extract_reasoning_capabilities,
    metadata_values::{NativeCapabilities, model_info_value},
};
use llm::{
    CapabilitySupport, ContextOverflowPolicy, GranularReasoningDefault, LlmError, LocalOptionPhase, ModelProfileCatalog,
    ModelThinkingMode, OptionHandlingMode, ProviderRunRequest, ReasoningControlCapabilities, ReasoningMode,
};
use serde_json::{Map, Value, json};

pub(crate) struct RequestOptions {
    pub(crate) native_options: Map<String, Value>,
    pub(crate) native_reasoning: Option<Value>,
    pub(crate) omit_thinking_history: bool,
    pub(crate) warnings: Vec<String>,
}

pub(crate) fn build_options(request: &ProviderRunRequest, model_details: &Value) -> Result<RequestOptions, LlmError> {
    let catalog = ModelProfileCatalog::built_in()?;
    let options = &request.options;
    let mut warnings = Vec::new();
    let (native_reasoning, thinking_enabled) =
        resolve_native_think_parameter(request, model_details, catalog, &mut warnings)?;

    let sampling = catalog.resolve(&request.model, thinking_enabled, &options.generation);

    let mut native_options = Map::new();

    if let Some(value) = options.generation.max_output_tokens {
        native_options.insert("num_predict".into(), json!(value));
    }

    if let Some(value) = sampling.temperature {
        native_options.insert("temperature".into(), json!(value));
    }

    if let Some(value) = sampling.diversity_threshold {
        native_options.insert("top_p".into(), json!(value));
    }

    if let Some(value) = sampling.max_token_choices {
        native_options.insert("top_k".into(), json!(value));
    }

    if let Some(value) = sampling.min_probability {
        native_options.insert("min_p".into(), json!(value));
    }

    if let Some(value) = sampling.repeat_penalty {
        native_options.insert("repeat_penalty".into(), json!(value));
    }

    if let Some(presence_penalty) = sampling.presence_penalty {
        native_options.insert("presence_penalty".into(), json!(presence_penalty));
    }

    if let Some(value) = &options.generation.stop_sequences {
        native_options.insert("stop".into(), json!(value));
    }

    if let Some(value) = options.local.context_size {
        native_options.insert("num_ctx".into(), json!(value));
    }

    if let Some(value) = options.local.evaluation_batch_size {
        native_options.insert("num_batch".into(), json!(value));
    }

    if let Some(value) = options.local.threads {
        native_options.insert("num_thread".into(), json!(value));
    }

    if let Some(gpu_usage_percentage) = options.local.gpu_usage_percentage
        && let Some(native_gpu_layers) = resolve_native_gpu_layers(model_details, gpu_usage_percentage)
    {
        native_options.insert("num_gpu".into(), json!(native_gpu_layers));
    }

    let mut unsupported = |key: String, warning: &str| -> Result<(), LlmError> {
        if options.handling == OptionHandlingMode::Strict {
            return Err(LlmError::UnsupportedOption(key));
        }

        warnings.push(warning.into());
        Ok(())
    };

    if let Some(required_phase) = options.local.required_phase
        && required_phase != LocalOptionPhase::PerRequest
    {
        unsupported(
            format!("required_phase:{required_phase:?}"),
            "required option phase is not supported by Ollama and was omitted",
        )?;
    }

    if options.context.input_token_budget.is_some() {
        unsupported(
            "input_token_budget".into(),
            "input token budgets are not supported by Ollama and were omitted",
        )?;
    }

    if options.context.overflow_policy == Some(ContextOverflowPolicy::Summarize) && !options.context.optimization {
        unsupported(
            "context_overflow:summarize".into(),
            "context summarization is not supported by Ollama and was omitted",
        )?;
    }

    if options.reasoning.budget_tokens.is_some() {
        unsupported(
            "reasoning.budget_tokens".into(),
            "reasoning token budgets are not supported by Ollama and were omitted",
        )?;
    }

    configure_native_context_overflow(request, &mut native_options);

    Ok(RequestOptions {
        native_options,
        native_reasoning,
        omit_thinking_history: catalog.omit_thinking_history(&request.model),
        warnings,
    })
}

fn resolve_native_gpu_layers(model_details: &Value, gpu_usage_percentage: u8) -> Option<u32> {
    if gpu_usage_percentage == 0 {
        return Some(0);
    }

    let total_block_count = model_details
        .get("model_info")
        .and_then(|model_info| model_info_value(model_info, "block_count"))
        .and_then(Value::as_u64)?;

    if total_block_count == 0 {
        return None;
    }

    let scaled_layers = total_block_count
        .saturating_mul(u64::from(gpu_usage_percentage))
        .checked_div(100)?
        .max(1);

    u32::try_from(scaled_layers).ok()
}

fn configure_native_context_overflow(request: &ProviderRunRequest, native_options: &mut Map<String, Value>) {
    let context_options = &request.options.context;
    let native_truncation = match context_options.overflow_policy {
        Some(ContextOverflowPolicy::TruncateOldest) => Some(true),
        Some(ContextOverflowPolicy::Error) => Some(false),
        Some(ContextOverflowPolicy::Summarize) if context_options.optimization => Some(false),
        Some(ContextOverflowPolicy::Summarize) => None,
        None if context_options.optimization => Some(false),
        None => None,
    };

    if let Some(native_truncation) = native_truncation {
        native_options.insert("truncate".into(), json!(native_truncation));
        native_options.insert("shift".into(), json!(native_truncation));
    }
}

fn resolve_native_think_parameter(
    request: &ProviderRunRequest,
    model_details: &Value,
    catalog: &ModelProfileCatalog,
    warnings: &mut Vec<String>,
) -> Result<(Option<Value>, bool), LlmError> {
    let capabilities = extract_reasoning_capabilities(model_details).value;
    let reasoning_mode = &request.options.reasoning.mode;

    let reasoning_mode_support = capabilities
        .as_ref()
        .map_or(CapabilitySupport::Unknown, |reasoning_control| {
            reasoning_control.supports_mode(reasoning_mode)
        });

    let effective_reasoning_mode =
        if *reasoning_mode == ReasoningMode::Auto || reasoning_mode_support == CapabilitySupport::Supported {
            reasoning_mode
        } else {
            let reason = match reasoning_mode_support {
                CapabilitySupport::Unknown => "support is unknown",
                _ => "mode is unsupported",
            };

            let warning_message = format!("model {} reasoning mode {reasoning_mode:?}: {reason}", request.model);

            if request.options.handling == OptionHandlingMode::Strict {
                return Err(LlmError::UnsupportedReasoning(warning_message));
            }

            warnings.push(format!("{warning_message}, omitted"));

            &ReasoningMode::Auto
        };

    Ok(match effective_reasoning_mode {
        ReasoningMode::Auto => (
            None,
            default_thinking_enabled(capabilities.as_ref(), request, model_details, catalog),
        ),
        ReasoningMode::Disabled => (Some(json!(false)), false),
        ReasoningMode::Enabled => (Some(json!(true)), true),
        ReasoningMode::Level { level } => (Some(json!(level.as_str())), true),
    })
}

fn default_thinking_enabled(
    capabilities: Option<&ReasoningControlCapabilities>,
    request: &ProviderRunRequest,
    model_details: &Value,
    catalog: &ModelProfileCatalog,
) -> bool {
    match capabilities {
        None => {
            let native_capabilities = NativeCapabilities::from_model(model_details);
            match native_capabilities.support_for("thinking") {
                CapabilitySupport::Supported => true,
                CapabilitySupport::Unsupported => false,
                CapabilitySupport::Unknown => catalog.thinking_mode(&request.model) != ModelThinkingMode::Auto,
            }
        }
        Some(ReasoningControlCapabilities::Unsupported) => false,
        Some(ReasoningControlCapabilities::Boolean { default_enabled, .. }) => default_enabled.unwrap_or(true),
        Some(ReasoningControlCapabilities::Granular { default, .. }) => {
            !matches!(default, Some(GranularReasoningDefault::Disabled))
        }
    }
}
