use llm::{
    GranularReasoningDefault, LlmError, LlmRuntime, ModelId, ModelInfo, ModelScope, ProviderId,
    ReasoningControlCapabilities, ReasoningLevel, ValueProvenance,
};
use ollama::OllamaProvider;
use serde::Serialize;
use std::sync::Arc;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LlmModelSummary {
    provider: ProviderId,
    provider_name: String,
    id: ModelId,
    display_name: String,
}

impl From<ModelInfo> for LlmModelSummary {
    fn from(model_information: ModelInfo) -> Self {
        let provider_name = model_information.provider.display_name().to_owned();
        let display_name = model_information
            .display_name
            .value
            .unwrap_or_else(|| model_information.id.as_str().to_owned());

        Self {
            provider: model_information.provider,
            provider_name,
            id: model_information.id,
            display_name,
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "mode", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub(crate) enum GranularReasoningDefaultDto {
    Disabled,
    Level { level: ReasoningLevel },
}

impl From<GranularReasoningDefault> for GranularReasoningDefaultDto {
    fn from(reasoning_default: GranularReasoningDefault) -> Self {
        match reasoning_default {
            GranularReasoningDefault::Disabled => Self::Disabled,
            GranularReasoningDefault::Level { level } => Self::Level { level },
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub(crate) enum ModelReasoningCapabilities {
    Unknown {
        provenance: ValueProvenance,
    },
    Unsupported {
        provenance: ValueProvenance,
    },
    Boolean {
        can_disable: bool,
        default_enabled: Option<bool>,
        provenance: ValueProvenance,
    },
    Granular {
        levels: Vec<ReasoningLevel>,
        can_disable: bool,
        default: Option<GranularReasoningDefaultDto>,
        provenance: ValueProvenance,
    },
}

impl ModelReasoningCapabilities {
    pub(super) fn from_normalized(
        reasoning_control: Option<ReasoningControlCapabilities>,
        provenance: ValueProvenance,
    ) -> Self {
        match reasoning_control {
            None => Self::Unknown { provenance },
            Some(ReasoningControlCapabilities::Unsupported) => Self::Unsupported { provenance },
            Some(ReasoningControlCapabilities::Boolean {
                can_disable,
                default_enabled,
            }) => Self::Boolean {
                can_disable,
                default_enabled,
                provenance,
            },
            Some(ReasoningControlCapabilities::Granular {
                levels,
                can_disable,
                default,
            }) => Self::Granular {
                levels,
                can_disable,
                default: default.map(GranularReasoningDefaultDto::from),
                provenance,
            },
        }
    }
}

pub(crate) fn initialize() -> Result<LlmRuntime, LlmError> {
    LlmRuntime::builder()
        .provider(Arc::new(OllamaProvider::builder().build()?))
        .build()
}

#[tauri::command]
pub(crate) async fn list_local_models(runtime: State<'_, LlmRuntime>) -> Result<Vec<LlmModelSummary>, String> {
    let mut models = Vec::new();

    for provider_identifier in runtime.registered_provider_identifiers() {
        let provider_models = runtime
            .request(provider_identifier.clone())
            .list_models_in_scope(ModelScope::Local)
            .await
            .map_err(|error| error.to_string())?;

        models.extend(provider_models.into_iter().map(LlmModelSummary::from));
    }

    Ok(models)
}

#[tauri::command]
pub(crate) async fn get_model_reasoning_capabilities(
    runtime: State<'_, LlmRuntime>,
    provider: ProviderId,
    model: ModelId,
) -> Result<ModelReasoningCapabilities, String> {
    let model_information = runtime
        .request(provider)
        .model(model)
        .get_info()
        .await
        .map_err(|error| error.to_string())?;

    let reasoning = model_information.capabilities.reasoning;
    
    Ok(ModelReasoningCapabilities::from_normalized(
        reasoning.value,
        reasoning.provenance,
    ))
}
