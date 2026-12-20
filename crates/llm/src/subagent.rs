use crate::{BoxFuture, ConversationMessage, LlmOptions, ModelId, ProviderId, RunPolicy, StopToken, Usage};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, btree_map::Entry},
    sync::Arc,
    time::Duration,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct SubagentProfileId(String);

impl SubagentProfileId {
    pub fn new(value: impl AsRef<str>) -> Result<Self, crate::LlmError> {
        let value = value.as_ref().trim();

        if !crate::ids::is_valid_identifier(value) {
            return Err(crate::LlmError::InvalidRequest(format!(
                "invalid subagent profile ID: {value}"
            )));
        }

        Ok(Self(value.into()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for SubagentProfileId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl std::str::FromStr for SubagentProfileId {
    type Err = crate::LlmError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

impl<'de> Deserialize<'de> for SubagentProfileId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone)]
pub struct SubagentProfile {
    pub provider: ProviderId,
    pub model: Option<ModelId>,
    pub system_prompt: Option<String>,
    pub tool_names: BTreeSet<String>,
    pub policy: RunPolicy,
    pub timeout: Option<Duration>,
    pub allow_context: bool,
    pub max_depth: u8,
    pub options: LlmOptions,
}

#[derive(Clone, Default)]
pub struct SubagentProfileRegistry {
    profiles: BTreeMap<SubagentProfileId, SubagentProfile>,
}

impl SubagentProfileRegistry {
    pub fn register(&mut self, profile_id: SubagentProfileId, profile: SubagentProfile) -> Result<(), crate::LlmError> {
        if profile.timeout.is_some_and(|timeout| timeout.is_zero()) {
            return Err(crate::LlmError::InvalidRequest(
                "subagent profile timeout must be positive".into(),
            ));
        }

        if let Some(name) = profile
            .tool_names
            .iter()
            .find(|name| !crate::ids::is_valid_identifier(name))
        {
            return Err(crate::LlmError::InvalidRequest(format!(
                "invalid subagent tool name: {name}"
            )));
        }

        match self.profiles.entry(profile_id) {
            Entry::Vacant(entry) => {
                entry.insert(profile);
                Ok(())
            }
            Entry::Occupied(entry) => Err(crate::LlmError::InvalidRequest(format!(
                "duplicate subagent profile {}",
                entry.key()
            ))),
        }
    }

    pub fn get(&self, profile_id: &SubagentProfileId) -> Option<&SubagentProfile> {
        self.profiles.get(profile_id)
    }

    pub fn is_empty(&self) -> bool {
        self.profiles.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InvokeSubagentRequest {
    pub task: String,
    pub profile: SubagentProfileId,
}
impl InvokeSubagentRequest {
    pub fn validate(&self) -> Result<(), crate::LlmError> {
        if self.task.trim().is_empty() {
            return Err(crate::LlmError::InvalidToolArguments(
                "subagent task cannot be empty".into(),
            ));
        }

        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubagentOutcome {
    pub text: String,
    pub usage: Usage,
}

pub trait SubagentRunner: Send + Sync {
    fn invoke(
        &self,
        request: InvokeSubagentRequest,
        profile: SubagentProfile,
        inherited_context: Vec<ConversationMessage>,
        stop: StopToken,
        remaining_depth: u8,
    ) -> BoxFuture<'static, Result<SubagentOutcome, crate::LlmError>>;
}

pub(crate) type SharedSubagentRunner = Arc<dyn SubagentRunner>;
