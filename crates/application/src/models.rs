use futures_util::future::join_all;
use llm::{
    GranularReasoningDefault, LlmRuntime, ModelInfo, ReasoningControlCapabilities, ReasoningLevel, ValueProvenance,
};
pub use llm::{ModelId, ModelScope, ProviderId};
use serde::Serialize;
use std::time::Duration;
use tokio::time::timeout;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmModelSummary {
    pub provider: ProviderId,
    pub provider_name: String,
    pub id: ModelId,
    pub display_name: String,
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
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum ModelReasoningCapabilities {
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
        default: Option<GranularReasoningDefault>,
        provenance: ValueProvenance,
    },
}

impl ModelReasoningCapabilities {
    pub fn from_normalized(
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
                default,
                provenance,
            },
        }
    }
}

pub async fn list_models(runtime: &LlmRuntime, scope: ModelScope) -> Result<Vec<LlmModelSummary>, String> {
    let requests = runtime.registered_provider_identifiers().map(|provider| {
        let request = runtime.request(provider.clone());
        async move {
            timeout(Duration::from_secs(10), request.list_models_in_scope(scope))
                .await
                .map_err(|_| format!("{provider}: timed out"))?
                .map_err(|error| format!("{provider}: {error}"))
        }
    });
    let mut models = Vec::new();
    let mut failures = Vec::new();
    for result in join_all(requests).await {
        match result {
            Ok(batch) => {
                models.extend(batch.into_iter().map(LlmModelSummary::from));
            }
            Err(error) => failures.push(error),
        }
    }
    if models.is_empty() && !failures.is_empty() {
        return Err(failures.join("; "));
    }
    Ok(models)
}

pub async fn model_reasoning_capabilities(
    runtime: &LlmRuntime,
    provider: ProviderId,
    model: ModelId,
) -> Result<ModelReasoningCapabilities, String> {
    let provider_label = provider.to_string();
    let model_information = timeout(
        Duration::from_secs(10),
        runtime.request(provider).model(model).get_info(),
    )
    .await
    .map_err(|_| format!("{provider_label}: timed out"))?
    .map_err(|error| error.to_string())?;

    let reasoning = model_information.capabilities.reasoning;

    Ok(ModelReasoningCapabilities::from_normalized(
        reasoning.value,
        reasoning.provenance,
    ))
}
