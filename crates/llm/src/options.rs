use crate::LlmError;
use serde::{Deserialize, Deserializer, Serialize, de::Error as DeError};
use std::fmt;
use std::str::FromStr;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct ReasoningLevel(String);

impl ReasoningLevel {
    pub fn new(reasoning_level: impl AsRef<str>) -> Result<Self, LlmError> {
        let normalized_reasoning_level = reasoning_level.as_ref().trim().to_ascii_lowercase();

        if normalized_reasoning_level.is_empty()
            || matches!(
                normalized_reasoning_level.as_str(),
                "auto" | "none" | "true" | "false" | "enabled" | "disabled"
            )
            || !normalized_reasoning_level
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-'))
        {
            return Err(LlmError::UnsupportedReasoning(format!(
                "invalid reasoning level: {}",
                reasoning_level.as_ref()
            )));
        }

        Ok(Self(normalized_reasoning_level))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ReasoningLevel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for ReasoningLevel {
    type Err = LlmError;

    fn from_str(reasoning_level: &str) -> Result<Self, Self::Err> {
        Self::new(reasoning_level)
    }
}

impl<'de> Deserialize<'de> for ReasoningLevel {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let reasoning_level = String::deserialize(deserializer)?;
        Self::new(reasoning_level).map_err(DeError::custom)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum ReasoningMode {
    #[default]
    Auto,
    Disabled,
    Enabled,
    Level {
        level: ReasoningLevel,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReasoningOptions {
    #[serde(default)]
    pub mode: ReasoningMode,
    pub budget_tokens: Option<u32>,
}

impl FromStr for ReasoningMode {
    type Err = LlmError;

    fn from_str(reasoning_mode: &str) -> Result<Self, Self::Err> {
        let normalized_reasoning_mode = reasoning_mode.trim().to_ascii_lowercase();
        match normalized_reasoning_mode.as_str() {
            "auto" => Ok(Self::Auto),
            "disabled" => Ok(Self::Disabled),
            "enabled" => Ok(Self::Enabled),
            _ => Ok(Self::Level {
                level: ReasoningLevel::new(
                    normalized_reasoning_mode
                        .strip_prefix("level:")
                        .unwrap_or(&normalized_reasoning_mode),
                )?,
            }),
        }
    }
}

impl TryFrom<&str> for ReasoningMode {
    type Error = LlmError;

    fn try_from(reasoning_mode: &str) -> Result<Self, Self::Error> {
        reasoning_mode.parse()
    }
}

impl TryFrom<String> for ReasoningMode {
    type Error = LlmError;

    fn try_from(reasoning_mode: String) -> Result<Self, Self::Error> {
        reasoning_mode.parse()
    }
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
    type Err = LlmError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "precise" => Ok(Self::Precise),
            "balanced" => Ok(Self::Balanced),
            "creative" => Ok(Self::Creative),
            _ => Err(LlmError::InvalidRequest(format!("unknown sampling profile: {value}"))),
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
    pub presence_penalty: Option<f32>,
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
    pub gpu_usage_percentage: Option<u8>,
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
    pub fn validate(&self) -> Result<(), LlmError> {
        let timeouts = [
            self.connect_timeout_ms,
            self.stream_idle_timeout_ms,
            self.overall_timeout_ms,
            self.event_delivery_timeout_ms,
        ];
        if timeouts.into_iter().flatten().any(|timeout| timeout == 0) {
            return Err(LlmError::InvalidRequest(
                "transport timeouts must be greater than zero".into(),
            ));
        }
        Ok(())
    }
}

pub const GENERATION_OPTION_KEYS: [&str; 8] = [
    "max_output_tokens",
    "temperature",
    "diversity_threshold",
    "max_token_choices",
    "min_probability",
    "repeat_penalty",
    "presence_penalty",
    "stop_sequences",
];
pub const LOCAL_RUNTIME_OPTION_KEYS: [&str; 5] = [
    "context_size",
    "evaluation_batch_size",
    "threads",
    "gpu_usage_percentage",
    "keep_alive_seconds",
];
