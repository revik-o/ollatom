use super::host::RunHost;
use crate::{ApprovalDecision, ApprovalRequest, InvokeSubagentRequest, LlmError, RequiredCapability, SubagentOutcome};

impl RunHost {
    pub(super) async fn invoke_configured_subagent(
        &self,
        subagent_request: InvokeSubagentRequest,
        call_id: &str,
    ) -> Result<SubagentOutcome, LlmError> {
        self.ensure_active()?;

        let subagent_profile = self.profiles.get(&subagent_request.profile).cloned().ok_or_else(|| {
            LlmError::InvalidToolArguments(format!(
                "unknown subagent profile {}",
                subagent_request.profile.as_str()
            ))
        })?;
        let required_capability = RequiredCapability::InvokeSubagent {
            profile: subagent_request.profile.as_str().to_owned(),
        };

        if !self.policy.permits(&required_capability) {
            let approval_request = ApprovalRequest {
                run_id: self.run_id,
                tool_name: crate::builtins::INVOKE_SUBAGENT_TOOL_NAME.into(),
                call_id: call_id.to_owned(),
                capabilities: vec![required_capability],
                normalized_arguments: serde_json::to_value(&subagent_request)
                    .map_err(|error| LlmError::InvalidToolArguments(error.to_string()))?,
                summary: "invoke_subagent requests authorization to invoke a configured profile".into(),
            };

            if self.request_approval_decision(approval_request).await? != ApprovalDecision::AllowOnce {
                return Err(LlmError::Authorization("subagent invocation was not authorized".into()));
            }
        }

        self.ensure_active()?;

        {
            let mut host_state = self.state.lock().await;
            let reached_depth_limit = self.limits.subagent_depth == 0;
            let reached_child_limit = host_state.children >= self.limits.child_subagents;

            if reached_depth_limit || reached_child_limit {
                return Err(LlmError::LoopLimit("child subagent limit".into()));
            }

            host_state.children = host_state.children.saturating_add(1);
        }

        let subagent_runner = self
            .subagent_runner
            .as_ref()
            .ok_or_else(|| LlmError::InvalidRequest("subagent runner is not configured".into()))?;

        let (child_stop_token, child_stop_handle) = crate::cancellation::stop_pair();
        let child_stop_guard = crate::cancellation::StopOnDrop::new(child_stop_handle);

        let inherited_context = if subagent_profile.allow_context {
            self.parent_context.clone()
        } else {
            Vec::new()
        };

        let remaining_depth = self
            .limits
            .subagent_depth
            .min(subagent_profile.max_depth)
            .saturating_sub(1);

        let subagent_timeout = subagent_profile.timeout;
        let subagent_future = subagent_runner.invoke(
            subagent_request,
            subagent_profile,
            inherited_context,
            child_stop_token,
            remaining_depth,
        );

        let subagent_outcome = tokio::select! {
            biased;
            _ = self.stop.cancelled() => {
                child_stop_guard.stop();
                Err(LlmError::Cancelled)
            },
            _ = wait_for_timeout(subagent_timeout) => {
                child_stop_guard.stop();
                Err(LlmError::Timeout("subagent timed out".into()))
            },
            subagent_result = subagent_future => subagent_result,
        }?;

        self.state.lock().await.child_usage.push(subagent_outcome.usage.clone());

        Ok(subagent_outcome)
    }
}

async fn wait_for_timeout(timeout: Option<std::time::Duration>) {
    match timeout {
        Some(timeout) => tokio::time::sleep(timeout).await,
        None => std::future::pending::<()>().await,
    }
}
