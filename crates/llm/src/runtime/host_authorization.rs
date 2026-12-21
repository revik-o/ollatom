use super::host::RunHost;
use crate::{
    ApprovalDecision, ApprovalRequest, AuthorizationGrant, InteractionReply, InteractionRequest, LlmError, RunEvent,
    ToolEvent, ToolPlan,
};

impl RunHost {
    pub(super) async fn authorize(
        &self,
        tool_plan: &ToolPlan,
        execution_stop_token: crate::StopToken,
    ) -> Result<Option<AuthorizationGrant>, LlmError> {
        let requires_explicit_user_approval = self
            .tools
            .definition_for_name(&tool_plan.call.name)?
            .authorization_requirement
            .requires_explicit_user_approval();
        let missing_capabilities = tool_plan
            .required_capabilities
            .iter()
            .filter(|capability| !self.policy.permits(capability))
            .cloned()
            .collect::<Vec<_>>();
        let authorization_is_satisfied = missing_capabilities.is_empty() && !requires_explicit_user_approval;

        if authorization_is_satisfied {
            return Ok(Some(self.issue_authorization_grant(execution_stop_token, tool_plan)));
        }

        let approval_request = ApprovalRequest {
            run_id: self.run_id,
            tool_name: tool_plan.call.name.clone(),
            call_id: tool_plan.call.id.clone(),
            capabilities: tool_plan.required_capabilities.clone(),
            normalized_arguments: tool_plan.normalized_arguments.clone(),
            summary: approval_summary(&tool_plan.call.name, requires_explicit_user_approval),
        };

        let can_request_approval = self
            .policy
            .has_approval_path(self.authorizer.is_some(), self.interaction_callback.is_some());

        if can_request_approval {
            self.events
                .emit(RunEvent::Tool(ToolEvent::ApprovalRequested {
                    call_id: tool_plan.call.id.clone(),
                }))
                .await?;
        }

        let approval_decision = self.request_approval_decision(approval_request).await?;

        Ok((approval_decision == ApprovalDecision::AllowOnce)
            .then(|| self.issue_authorization_grant(execution_stop_token, tool_plan)))
    }

    fn issue_authorization_grant(
        &self,
        execution_stop_token: crate::StopToken,
        tool_plan: &ToolPlan,
    ) -> AuthorizationGrant {
        AuthorizationGrant::issue(
            execution_stop_token,
            tool_plan.required_capabilities.clone(),
            self.background_processes.clone(),
            self.policy.trusted_local_ports().clone(),
            self.model_supports_images.load(std::sync::atomic::Ordering::Acquire),
        )
    }

    pub(super) async fn request_approval_decision(
        &self,
        approval_request: ApprovalRequest,
    ) -> Result<ApprovalDecision, LlmError> {
        if let Some(authorizer) = &self.authorizer {
            return self
                .stop
                .await_unless_stopped(authorizer.authorize(approval_request.clone()))
                .await?;
        }

        if let Some(approval_handler) = self.policy.approval() {
            return self.stop.await_unless_stopped(approval_handler(approval_request)).await;
        }

        if !self
            .policy
            .has_approval_path(false, self.interaction_callback.is_some())
        {
            return Ok(ApprovalDecision::Deny);
        }

        let interaction_reply = self
            .request_user_interaction(|interaction_id| InteractionRequest::Approval {
                id: interaction_id,
                request: approval_request,
            })
            .await?;

        approval_decision_from(interaction_reply)
    }
}

fn approval_summary(tool_name: &str, requires_explicit_user_approval: bool) -> String {
    if requires_explicit_user_approval {
        format!("{tool_name} requires explicit approval")
    } else {
        format!("{tool_name} requests capabilities outside the run policy")
    }
}

fn approval_decision_from(interaction_reply: InteractionReply) -> Result<ApprovalDecision, LlmError> {
    match interaction_reply {
        InteractionReply::Approval(approval_decision) => Ok(approval_decision),
        InteractionReply::UserAnswers(_) => Err(LlmError::ProviderProtocol(
            "approval request received user answers".into(),
        )),
    }
}
