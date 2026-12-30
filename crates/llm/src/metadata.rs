use crate::{LocalOptionPhase, ModelId, ProviderId, ReasoningLevel, ReasoningMode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilitySupport {
    Supported,
    Unsupported,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueProvenance {
    ApiReported,
    StaticCatalog,
    Inferred,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NormalizedValue<T> {
    pub value: Option<T>,
    pub provenance: ValueProvenance,
}

impl<T> NormalizedValue<T> {
    pub fn api_reported(value: T) -> Self {
        Self {
            value: Some(value),
            provenance: ValueProvenance::ApiReported,
        }
    }
    pub fn inferred(value: T) -> Self {
        Self {
            value: Some(value),
            provenance: ValueProvenance::Inferred,
        }
    }
    pub fn unknown() -> Self {
        Self::default()
    }
    pub fn from_optional_api_reported(value: Option<T>) -> Self {
        value.map_or_else(Self::unknown, Self::api_reported)
    }
}

impl<T> Default for NormalizedValue<T> {
    fn default() -> Self {
        Self {
            value: None,
            provenance: ValueProvenance::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelCapability {
    ChatCompletion,
    Streaming,
    Tools,
    Images,
    Audio,
    Files,
    Reasoning,
    StructuredOutput,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum GranularReasoningDefault {
    Disabled,
    Level { level: ReasoningLevel },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReasoningControlCapabilities {
    Unsupported,

    Boolean {
        can_disable: bool,
        default_enabled: Option<bool>,
    },

    Granular {
        levels: Vec<ReasoningLevel>,
        can_disable: bool,
        default: Option<GranularReasoningDefault>,
    },
}

impl ReasoningControlCapabilities {
    pub fn supports_mode(&self, reasoning_mode: &ReasoningMode) -> CapabilitySupport {
        match (self, reasoning_mode) {
            (_, ReasoningMode::Auto) => CapabilitySupport::Supported,

            (Self::Unsupported, _) => CapabilitySupport::Unsupported,

            (Self::Boolean { .. } | Self::Granular { .. }, ReasoningMode::Disabled) => {
                capability_support_from_boolean(self.can_disable())
            }
            (Self::Boolean { .. }, ReasoningMode::Enabled) => CapabilitySupport::Supported,
            (Self::Boolean { .. }, ReasoningMode::Level { .. }) => CapabilitySupport::Unsupported,

            (Self::Granular { .. }, ReasoningMode::Enabled) => CapabilitySupport::Unsupported,
            (Self::Granular { levels, .. }, ReasoningMode::Level { level }) => {
                capability_support_from_boolean(levels.contains(level))
            }
        }
    }

    pub fn can_disable(&self) -> bool {
        match self {
            Self::Boolean { can_disable, .. } | Self::Granular { can_disable, .. } => *can_disable,
            Self::Unsupported => false,
        }
    }
}

const fn capability_support_from_boolean(supported: bool) -> CapabilitySupport {
    if supported {
        CapabilitySupport::Supported
    } else {
        CapabilitySupport::Unsupported
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProviderCapabilities {
    pub features: BTreeMap<ModelCapability, CapabilitySupport>,
    pub reasoning: NormalizedValue<ReasoningControlCapabilities>,
    pub reasoning_token_budget: CapabilitySupport,
    pub generation_options: BTreeMap<String, CapabilitySupport>,
    pub local_runtime_options: BTreeMap<String, CapabilitySupport>,
    pub local_option_phases: BTreeMap<String, LocalOptionPhase>,
}

impl ProviderCapabilities {
    pub fn support_for(&self, capability: ModelCapability) -> CapabilitySupport {
        self.features.get(&capability).copied().unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelState {
    Available,
    Loading,
    Unloaded,
    Missing,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub provider: ProviderId,
    pub id: ModelId,
    pub display_name: NormalizedValue<String>,
    pub context_window: NormalizedValue<u32>,
    pub max_output_tokens: NormalizedValue<u32>,
    pub state: NormalizedValue<ModelState>,
    pub quantization: NormalizedValue<String>,
    pub owner: NormalizedValue<String>,
    pub capabilities: ProviderCapabilities,
    #[serde(default)]
    pub provider_metadata: BTreeMap<String, Value>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelScope {
    #[default]
    All,
    Local,
    Remote,
    Loaded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AvailabilityState {
    Ready,
    MissingConfiguration,
    Unreachable,
    Unauthorized,
    ModelMissing,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AvailabilityReport {
    pub provider: ProviderId,
    pub state: AvailabilityState,
    pub endpoint: AvailabilityState,
    pub authentication: AvailabilityState,
    pub model: AvailabilityState,
    pub selected_model: Option<ModelId>,
    pub message: Option<String>,
}

impl AvailabilityReport {
    pub fn is_ready(&self) -> bool {
        self.state == AvailabilityState::Ready
    }
}
