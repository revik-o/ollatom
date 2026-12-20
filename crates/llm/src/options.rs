use serde::{Deserialize, Serialize};
use std::str::FromStr;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasoningEffort {
    #[default]
    Auto,
    None,
    Minimal,
    Low,
    Medium,
    High,
    ExtraHigh,
    Max,
}

impl FromStr for ReasoningEffort {
    type Err = crate::LlmError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let effort_value = value.trim().to_ascii_lowercase().replace(['_', '-'], "");

        match effort_value.as_str() {
            "auto" => Ok(Self::Auto),
            "none" => Ok(Self::None),
            "minimal" => Ok(Self::Minimal),
            "low" => Ok(Self::Low),
            "medium" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            "extrahigh" => Ok(Self::ExtraHigh),
            "max" => Ok(Self::Max),
            _ => Err(crate::LlmError::UnsupportedEffort(value.into())),
        }
    }
}
impl TryFrom<&str> for ReasoningEffort {
    type Error = crate::LlmError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl TryFrom<String> for ReasoningEffort {
    type Error = crate::LlmError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReasoningOptions {
    pub effort: ReasoningEffort,
    pub budget_tokens: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextOverflowPolicy {
    Error,
    TruncateOldest,
    Summarize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ContextOptions {
    pub input_token_budget: Option<u32>,
    pub overflow_policy: Option<ContextOverflowPolicy>,
    #[serde(default)]
    pub optimization: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SamplingProfile {
    #[default]
    Auto,
    Precise,
    Balanced,
    Creative,
}

impl FromStr for SamplingProfile {
    type Err = crate::LlmError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "precise" => Ok(Self::Precise),
            "balanced" => Ok(Self::Balanced),
            "creative" => Ok(Self::Creative),
            _ => Err(crate::LlmError::InvalidRequest(format!(
                "unknown sampling profile: {value}"
            ))),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GenerationOptions {
    #[serde(default)]
    pub profile: SamplingProfile,
    pub max_output_tokens: Option<u32>,
    pub temperature: Option<f32>,
    pub max_token_choices: Option<u32>,
    pub diversity_threshold: Option<f32>,
    pub min_probability: Option<f32>,
    pub repeat_penalty: Option<f32>,
    pub stop_sequences: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalOptionPhase {
    PerRequest,
    ServerStartup,
    ModelLoad,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LocalRuntimeOptions {
    pub context_size: Option<u32>,
    pub evaluation_batch_size: Option<u32>,
    pub threads: Option<u32>,
    pub keep_alive_seconds: Option<u64>,
    pub required_phase: Option<LocalOptionPhase>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TransportOptions {
    pub connect_timeout_ms: Option<u64>,
    pub stream_idle_timeout_ms: Option<u64>,
    pub overall_timeout_ms: Option<u64>,
    pub event_delivery_timeout_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionHandlingMode {
    #[default]
    Strict,
    BestEffort,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LlmOptions {
    pub context: ContextOptions,
    pub generation: GenerationOptions,
    pub reasoning: ReasoningOptions,
    pub local: LocalRuntimeOptions,
    pub transport: TransportOptions,
    pub handling: OptionHandlingMode,
}

impl TransportOptions {
    pub fn validate(&self) -> Result<(), crate::LlmError> {
        let timeouts = [
            self.connect_timeout_ms,
            self.stream_idle_timeout_ms,
            self.overall_timeout_ms,
            self.event_delivery_timeout_ms,
        ];
        if timeouts.into_iter().flatten().any(|timeout| timeout == 0) {
            return Err(crate::LlmError::InvalidRequest(
                "transport timeouts must be greater than zero".into(),
            ));
        }
        Ok(())
    }
}

pub const GENERATION_OPTION_KEYS: [&str; 7] = [
    "max_output_tokens",
    "temperature",
    "diversity_threshold",
    "max_token_choices",
    "min_probability",
    "repeat_penalty",
    "stop_sequences",
];
pub const LOCAL_RUNTIME_OPTION_KEYS: [&str; 4] =
    ["context_size", "evaluation_batch_size", "threads", "keep_alive_seconds"];
