mod context_optimization_support;

use context_optimization_support::{OptimizationProvider, optimization_history};
use llm::{
    ContentBlock, ContextOptions, ConversationRole, FailedRun, FinishReason, LlmError, LlmOptions, LlmRunOutcome,
    LlmRuntime, OptionHandlingMode, ReasoningMode, RunEvent, Usage,
};
use serde_json::{from_value, json};
use tokio::test as async_test;

#[test]
fn context_options_without_the_optimization_field_remain_deserializable() {
    let context_options: ContextOptions = from_value(json!({
        "input_token_budget": null,
        "overflow_policy": null
    }))
    .unwrap();

    assert!(!context_options.optimization);
}

#[async_test]
async fn optimization_compacts_history_without_losing_the_active_goal_or_recent_tool_rounds() {
    let original_history = optimization_history();
    let provider = OptimizationProvider::new(original_history.clone());
    let runtime = LlmRuntime::builder()
        .provider_with_default(provider.clone(), "test-model")
        .build()
        .unwrap();
    let mut options = LlmOptions::default();
    options.context.optimization = true;
    let mut run = runtime
        .request("ollama")
        .options(options)
        .system_prompt("outer system")
        .user_message("start")
        .send()
        .expect("run should start");
    let mut events = run.take_event_stream().unwrap();
    let LlmRunOutcome::Completed(response) = run.await.unwrap() else {
        panic!("expected completion");
    };
    let mut context_optimized_event = None;
    let mut optimization_started = false;

    while let Some(sequenced_event) = events.next().await {
        if matches!(
            sequenced_event.event(),
            Some(RunEvent::ContextOptimizationStarted {
                original_message_count: 11,
                observed_input_tokens: 900,
                input_token_limit: 1_000,
            })
        ) {
            optimization_started = true;
        }
        if matches!(sequenced_event.event(), Some(RunEvent::ContextOptimized { .. })) {
            assert!(optimization_started);
            context_optimized_event = sequenced_event.into_event();
        }
    }

    let outcome = provider.optimization_outcome();
    assert!(outcome.optimized);
    assert_eq!(outcome.preserved_history, original_history);
    assert_eq!(outcome.model_visible_history.len(), 8);
    assert_eq!(outcome.model_visible_history[0].role, ConversationRole::User);
    assert_eq!(outcome.model_visible_history[1], original_history[2]);
    assert_eq!(&outcome.model_visible_history[2..], &original_history[5..]);
    let ContentBlock::Text { text: summary } = &outcome.model_visible_history[0].content[0] else {
        panic!("expected a text summary");
    };
    assert!(summary.contains("compact summary"));
    assert_eq!(outcome.usage.total_tokens, Some(7));
    assert_eq!(provider.summary_call_count(), 1);
    assert_eq!(response.usage.child_usage, vec![outcome.usage.clone()]);
    assert!(matches!(
        context_optimized_event,
        Some(RunEvent::ContextOptimized {
            original_message_count: 11,
            optimized_message_count: 8,
            observed_input_tokens: 900,
            input_token_limit: 1_000,
        })
    ));

    let recorded_requests = provider.recorded_requests();
    assert_eq!(recorded_requests.len(), 2);
    let optimizer_request = &recorded_requests[1];
    assert!(optimizer_request.tools.is_empty());
    assert_eq!(optimizer_request.options.generation.max_output_tokens, Some(250));
    assert!(optimizer_request.user_message.content.iter().any(|block| matches!(
        block, ContentBlock::Text { text } if text.contains("return fewer than 125 tokens")
    )));
    assert!(!optimizer_request.options.context.optimization);
    assert_eq!(optimizer_request.limits.provider_rounds, 1);
    assert_eq!(optimizer_request.limits.total_tool_calls, 0);
    assert_ne!(optimizer_request.system_prompt.as_deref(), Some("outer system"));
}

#[async_test]
async fn disabled_optimization_returns_lossless_history_without_a_child_request() {
    let original_history = optimization_history();
    let provider = OptimizationProvider::new(original_history.clone());
    let runtime = LlmRuntime::builder()
        .provider_with_default(provider.clone(), "test-model")
        .build()
        .unwrap();
    let mut run = runtime
        .request("ollama")
        .system_prompt("outer system")
        .user_message("start")
        .send()
        .expect("run should start");
    let mut events = run.take_event_stream().unwrap();
    let LlmRunOutcome::Completed(response) = run.await.unwrap() else {
        panic!("expected completion");
    };
    let mut optimization_event_was_emitted = false;

    while let Some(sequenced_event) = events.next().await {
        optimization_event_was_emitted |= matches!(
            sequenced_event.event(),
            Some(RunEvent::ContextOptimized { .. } | RunEvent::ContextOptimizationStarted { .. })
        );
    }

    let outcome = provider.optimization_outcome();
    assert!(!outcome.optimized);
    assert_eq!(outcome.model_visible_history, original_history);
    assert_eq!(outcome.model_visible_history, outcome.preserved_history);
    assert_eq!(outcome.usage, Usage::default());
    assert_eq!(provider.summary_call_count(), 0);
    assert_eq!(provider.recorded_requests().len(), 1);
    assert!(response.usage.child_usage.is_empty());
    assert!(!optimization_event_was_emitted);
}

#[async_test]
async fn non_stop_summary_is_rejected_without_committing_optimization() {
    let provider = OptimizationProvider::new(optimization_history());
    provider.set_summary_finish_reason(FinishReason::Length);
    let runtime = LlmRuntime::builder()
        .provider_with_default(provider.clone(), "test-model")
        .build()
        .unwrap();
    let mut options = LlmOptions::default();
    options.context.optimization = true;

    let result = runtime
        .request("ollama")
        .options(options)
        .user_message("start")
        .send()
        .expect("run should start")
        .await;

    assert!(matches!(
        result,
        Ok(LlmRunOutcome::Failed(FailedRun {
            error: LlmError::ProviderProtocol(message),
            ..
        })) if message.contains("finish_reason: Length") && message.contains("tool_calls: 0") && message.contains("tool_executions: 0")
    ));
    assert_eq!(provider.summary_call_count(), 1);
    assert!(!provider.has_optimization_outcome());
}

#[async_test]
async fn oversized_history_is_summarized_in_bounded_segments() {
    let mut history = optimization_history();
    history[1].content = vec![ContentBlock::text("long prior output ".repeat(300))];
    let provider = OptimizationProvider::new(history.clone());
    let runtime = LlmRuntime::builder()
        .provider_with_default(provider.clone(), "test-model")
        .build()
        .unwrap();
    let mut options = LlmOptions::default();
    options.context.optimization = true;
    let result = runtime
        .request("ollama")
        .options(options)
        .user_message("start")
        .send()
        .unwrap()
        .await
        .unwrap();
    let LlmRunOutcome::Completed(response) = result else {
        panic!("{result:?}");
    };
    let outcome = provider.optimization_outcome();
    assert!(outcome.optimized);
    assert_eq!(outcome.preserved_history, history);
    let requests = provider.recorded_requests();
    assert!(requests.len() > 2);
    for request in &requests[1..] {
        assert_eq!(request.options.generation.max_output_tokens, Some(250));
        assert_eq!(request.options.reasoning.mode, ReasoningMode::Disabled);
        assert_eq!(request.options.handling, OptionHandlingMode::BestEffort);
    }
    assert_eq!(
        response.usage.total_tokens_including_children().unwrap(),
        u64::try_from(provider.summary_call_count()).unwrap() * 7
    );
}
