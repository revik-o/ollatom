use crate::{LlmError, ModelId, ProviderId, ToolCall, ToolOutput};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageSource {
    ApiReported,
    Estimated,
    #[default]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    #[serde(default)]
    pub source: UsageSource,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
    pub cache_read_tokens: Option<u64>,
    pub cache_write_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
    pub child_usage: Vec<Usage>,
}

impl Usage {
    pub fn own_total_tokens(&self) -> Result<u64, UsageOverflow> {
        match self.total_tokens {
            Some(total) => Ok(total),
            None => self
                .input_tokens
                .unwrap_or(0)
                .checked_add(self.output_tokens.unwrap_or(0))
                .and_then(|total| total.checked_add(self.reasoning_tokens.unwrap_or(0)))
                .ok_or(UsageOverflow),
        }
    }

    pub fn accumulate_reported_tokens(&mut self, round: &Usage) -> Result<(), UsageOverflow> {
        fn sum(left: Option<u64>, right: Option<u64>) -> Result<Option<u64>, UsageOverflow> {
            match right {
                Some(value) => left.unwrap_or(0).checked_add(value).map(Some).ok_or(UsageOverflow),
                None => Ok(left),
            }
        }
        let mut accumulated = Self {
            source: UsageSource::ApiReported,
            input_tokens: sum(self.input_tokens, round.input_tokens)?,
            output_tokens: sum(self.output_tokens, round.output_tokens)?,
            reasoning_tokens: sum(self.reasoning_tokens, round.reasoning_tokens)?,
            ..Self::default()
        };
        accumulated.total_tokens = Some(accumulated.own_total_tokens()?);
        self.source = accumulated.source;
        self.input_tokens = accumulated.input_tokens;
        self.output_tokens = accumulated.output_tokens;
        self.reasoning_tokens = accumulated.reasoning_tokens;
        self.total_tokens = accumulated.total_tokens;
        Ok(())
    }

    pub fn total_tokens_including_children(&self) -> Result<u64, UsageOverflow> {
        let mut total = 0_u64;
        let mut pending_usage = vec![self];

        while let Some(usage) = pending_usage.pop() {
            let own_token_count = usage.own_total_tokens()?;

            total = total.checked_add(own_token_count).ok_or(UsageOverflow)?;
            pending_usage.extend(&usage.child_usage);
        }
        Ok(total)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("token usage exceeds the supported range")]
pub struct UsageOverflow;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishReason {
    Stop,
    ToolCalls,
    Length,
    ContentFilter,
    Error,
    Cancelled,
    #[default]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AssistantRound {
    pub round_number: u16,
    pub text: String,
    pub visible_reasoning: Option<String>,
    pub tool_calls: Vec<ToolCall>,
    pub finish_reason: FinishReason,
    pub usage: Usage,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolExecutionRecord {
    pub name: String,
    pub output: ToolOutput,
}

impl ToolExecutionRecord {
    pub fn call_id(&self) -> &str {
        self.output.call_id()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LlmResponse {
    pub provider: ProviderId,
    pub model: ModelId,
    pub assistant_rounds: Vec<AssistantRound>,
    pub tool_executions: Vec<ToolExecutionRecord>,
    pub usage: Usage,
}

pub type PartialResponse = LlmResponse;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FailedRun {
    pub error: LlmError,
    pub partial_response: PartialResponse,
    pub terminal_event_delivered: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", content = "response", rename_all = "snake_case")]
pub enum LlmRunOutcome {
    Completed(LlmResponse),
    Cancelled(PartialResponse),
    Failed(FailedRun),
}
