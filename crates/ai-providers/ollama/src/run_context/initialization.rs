use super::ModelRunState;
use crate::{
    content::NativeTool,
    content_history::native_messages_from_history,
    provider::OllamaProvider,
    request::{
        RequestOptions, build_options, context_input_limit, model_parameter_context_length, validate_model_features,
    },
    run_request::{ConversationHistory, optimize_context_if_needed},
};
use llm::{ControlledFutureOutcome, LlmError, ProviderRunHost, ProviderRunRequest, RunEvent, StopToken};
use std::collections::BTreeSet;
use std::sync::Arc;

pub(crate) async fn prepare_model_run(
    provider: &OllamaProvider,
    request: &ProviderRunRequest,
    host: &Arc<dyn ProviderRunHost>,
    stop: &StopToken,
) -> Result<ModelRunState, LlmError> {
    let model_details = provider
        .fetch_model_details_with_stop(
            &request.model,
            false,
            stop,
            request
                .options
                .transport
                .connect_timeout_ms
                .map(std::time::Duration::from_millis),
        )
        .await?;

    validate_model_features(&model_details, request)?;
    let model_supports_images =
        crate::metadata_values::NativeCapabilities::from_model(&model_details).contains("vision");
    host.set_model_supports_images(model_supports_images);

    let RequestOptions {
        mut native_options,
        native_reasoning,
        omit_thinking_history,
        warnings,
    } = build_options(request, &model_details)?;

    for warning in warnings {
        host.emit(RunEvent::Warning(warning)).await?;
    }

    let runtime_context_length = if request.options.context.optimization && request.options.local.context_size.is_none()
    {
        running_context_length(provider, request, stop)
            .await?
            .or_else(|| model_parameter_context_length(&model_details))
    } else {
        None
    };
    let input_token_limit = context_input_limit(request, &model_details, runtime_context_length);

    if request.options.context.optimization
        && request.options.local.context_size.is_none()
        && runtime_context_length.is_none()
        && let Some(limit) = input_token_limit
    {
        native_options.insert("num_ctx".into(), serde_json::json!(limit));
    }

    let mut conversation_history = ConversationHistory::from_request(request);
    let initial_history_tokens =
        conversation_history.estimate_input_tokens(request.system_prompt.as_deref(), &request.tools)?;

    optimize_context_if_needed(
        request,
        host,
        &mut conversation_history,
        0,
        input_token_limit,
        initial_history_tokens,
        0,
    )
    .await?;

    let native_messages = native_messages_from_history(
        request.system_prompt.as_deref(),
        &conversation_history.model_visible,
        omit_thinking_history,
        model_supports_images,
    )
    .await?;

    Ok(ModelRunState {
        native_options,
        native_reasoning,
        native_tools: build_native_tools(request),
        native_messages,
        conversation_history,
        input_token_limit,
        omit_thinking_history,
        model_supports_images,
        observed_tool_call_identifiers: BTreeSet::new(),
    })
}

async fn running_context_length(
    provider: &OllamaProvider,
    request: &ProviderRunRequest,
    stop: &StopToken,
) -> Result<Option<u64>, LlmError> {
    let running_models = match stop
        .run_until_cancelled(provider.fetch_running_models(&request.options.transport))
        .await
    {
        ControlledFutureOutcome::Completed(Ok(models)) => models,
        ControlledFutureOutcome::Cancelled => return Err(LlmError::Cancelled),
        ControlledFutureOutcome::Completed(Err(_)) | ControlledFutureOutcome::TimedOut => return Ok(None),
    };

    let mut running_model = crate::models::select_model_entry(&running_models, &request.model)
        .ok()
        .flatten();

    if running_model.is_none()
        && !request
            .model
            .as_str()
            .rsplit('/')
            .next()
            .is_some_and(|name| name.contains(':'))
        && let Ok(normalized_model) = llm::ModelId::new(format!("{}:latest", request.model.as_str()))
    {
        running_model = crate::models::select_model_entry(&running_models, &normalized_model)
            .ok()
            .flatten();
    }

    Ok(running_model
        .and_then(|model| {
            model
                .raw_value()
                .get("context_length")
                .and_then(crate::metadata_values::parse_unsigned_integer)
        })
        .filter(|size| *size > 0))
}

fn build_native_tools(request: &ProviderRunRequest) -> Vec<NativeTool> {
    request
        .tools
        .iter()
        .map(|tool| NativeTool {
            r#type: "function".into(),
            function: crate::content::NativeToolFunction {
                name: tool.name.clone(),
                description: tool.description.clone(),
                parameters: tool.input_schema.clone(),
            },
        })
        .collect()
}
