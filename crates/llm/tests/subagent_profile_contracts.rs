mod common;

use common::{ProviderBehavior, ScriptedProvider};
use llm::{
    ALL_FILESYSTEM_ACCESS, ALL_USER_COMMANDS, AllowedPermissions, ApprovalDecision, BoxFuture, BuiltInProvider,
    ConversationMessage, GenerationOptions, InvokeSubagentRequest, LlmError, LlmOptions, LlmRunOutcome, LlmRuntime,
    ModelId, ProviderId, ReasoningLevel, ReasoningMode, ReasoningOptions, RunPolicy, StopToken, SubagentOutcome,
    SubagentProfile, SubagentProfileId, SubagentProfileRegistry, SubagentRunner, Usage,
};
use std::sync::Arc;
use tokio::test as async_test;

struct ProfileInspectingRunner;

impl SubagentRunner for ProfileInspectingRunner {
    fn invoke(
        &self,
        request: InvokeSubagentRequest,
        profile: SubagentProfile,
        inherited_context: Vec<ConversationMessage>,
        stop_token: StopToken,
        remaining_depth: u8,
    ) -> BoxFuture<'static, Result<SubagentOutcome, LlmError>> {
        Box::pin(async move {
            assert_eq!(request.task, "inspect");
            assert_eq!(profile.provider.as_str(), "gemini");
            assert_eq!(profile.policy.permissions(), AllowedPermissions::NONE);
            assert_eq!(
                profile.options.reasoning.mode,
                ReasoningMode::Level {
                    level: ReasoningLevel::new("low").unwrap()
                }
            );
            assert_eq!(profile.options.generation.max_output_tokens, Some(100));
            assert!(inherited_context.is_empty());
            assert!(!stop_token.is_stopped());
            assert_eq!(remaining_depth, 0);
            Ok(SubagentOutcome {
                text: "child result".into(),
                usage: Usage {
                    total_tokens: Some(5),
                    ..Default::default()
                },
            })
        })
    }
}

fn reviewer_profile() -> SubagentProfile {
    SubagentProfile {
        provider: ProviderId::new("gemini").unwrap(),
        model: Some(ModelId::new("gemini-test").unwrap()),
        system_prompt: Some("review".into()),
        tool_names: Default::default(),
        policy: RunPolicy::default(),
        timeout: None,
        allow_context: false,
        max_depth: 1,
        options: LlmOptions {
            reasoning: ReasoningOptions {
                mode: ReasoningMode::Level {
                    level: ReasoningLevel::new("low").unwrap(),
                },
                ..ReasoningOptions::default()
            },
            generation: GenerationOptions {
                max_output_tokens: Some(100),
                ..GenerationOptions::default()
            },
            ..LlmOptions::default()
        },
    }
}

#[async_test]
async fn named_subagent_profiles_are_fixed_and_usage_is_aggregated() {
    let profile_id = SubagentProfileId::new("reviewer").unwrap();
    let mut profile_registry = SubagentProfileRegistry::default();
    profile_registry
        .register(profile_id.clone(), reviewer_profile())
        .unwrap();
    let provider = ScriptedProvider::new(
        BuiltInProvider::ChatGpt,
        ProviderBehavior::InvokeSubagent(InvokeSubagentRequest {
            task: "inspect".into(),
            profile: profile_id,
        }),
    );
    let runtime = LlmRuntime::builder()
        .provider_with_default(provider, "gpt-test")
        .subagent_profiles(profile_registry)
        .subagent_runner(Arc::new(ProfileInspectingRunner))
        .build()
        .unwrap();

    let LlmRunOutcome::Completed(response) = runtime
        .request("chatgpt")
        .tools(["invoke_subagent"])
        .on_approval_request(|_| async { ApprovalDecision::AllowOnce })
        .allowed(ALL_FILESYSTEM_ACCESS | ALL_USER_COMMANDS)
        .user_message("delegate")
        .send()
        .expect("run should start")
        .await
        .unwrap()
    else {
        panic!("expected completion")
    };

    assert_eq!(response.usage.child_usage.len(), 1);
    assert_eq!(response.usage.total_tokens_including_children(), Ok(5));
}

#[test]
fn subagent_profiles_reject_invalid_tool_names() {
    let mut profile_registry = SubagentProfileRegistry::default();
    let profile_identifier = SubagentProfileId::new("reviewer").unwrap();
    let mut profile = reviewer_profile();
    profile.tool_names.insert("invalid tool name".into());

    assert!(matches!(
        profile_registry.register(profile_identifier, profile),
        Err(LlmError::InvalidRequest(_))
    ));
}
