use super::*;

#[tokio::test]
async fn image_and_audio_payloads_use_the_native_images_field() {
    let scripted_server = ScriptedServer::start(vec![
        ScriptedResponse::json(200, "OK", json!({"capabilities": ["completion", "vision", "audio"]})),
        ScriptedResponse::stream(
            json!({
                "message": {"role": "assistant", "content": "done"},
                "done": true,
                "done_reason": "stop"
            })
            .to_string(),
        ),
    ]);
    let provider = OllamaProvider::builder()
        .endpoint(scripted_server.endpoint())
        .build()
        .unwrap();
    let runtime = llm::LlmRuntime::builder()
        .provider_with_default(std::sync::Arc::new(provider), "test-model")
        .build()
        .unwrap();
    let user_message = UserMessage::new([
        ContentBlock::Binary {
            media_type: "image/png".into(),
            filename: Some("image.png".into()),
            data: vec![1, 2, 3],
        },
        ContentBlock::Binary {
            media_type: "audio/wav".into(),
            filename: Some("audio.wav".into()),
            data: vec![4, 5, 6],
        },
    ]);

    let outcome = runtime
        .request(BuiltInProvider::Ollama)
        .user_message(user_message)
        .send()
        .unwrap()
        .await
        .unwrap();

    assert!(matches!(outcome, LlmRunOutcome::Completed(_)));
    let requests = scripted_server.finish();
    let request_body = serde_json::from_str::<serde_json::Value>(&requests[1].body).unwrap();
    assert_eq!(request_body["messages"][0]["images"].as_array().unwrap().len(), 2);
    assert!(request_body["messages"][0].get("audio").is_none());
}

#[tokio::test]
async fn length_limited_tool_generation_retains_usage_and_retries_without_executing_partial_calls() {
    let scripted_server = ScriptedServer::start(vec![
        ScriptedResponse::json(
            200,
            "OK",
            json!({
                "capabilities": ["completion", "tools"], "model_info": {"gemma.context_length": 131072}
            }),
        ),
        ScriptedResponse::json(200, "OK", json!({"models": []})),
        ScriptedResponse::stream(
            json!({
                "message": {"tool_calls": [{"function": {"name": "write_file", "arguments": "{\"path\": "}}]},
                "done": true, "done_reason": "length", "prompt_eval_count": 2500, "eval_count": 1596
            })
            .to_string(),
        ),
        ScriptedResponse::stream(
            json!({
                "message": {"content": "done"}, "done": true, "done_reason": "stop",
                "prompt_eval_count": 10, "eval_count": 2
            })
            .to_string(),
        ),
    ]);
    let provider = OllamaProvider::builder()
        .endpoint(scripted_server.endpoint())
        .build()
        .unwrap();
    let runtime = llm::LlmRuntime::builder()
        .provider_with_default(std::sync::Arc::new(provider), "test-model")
        .build()
        .unwrap();
    let mut options = LlmOptions::default();
    options.context.optimization = true;
    let result = runtime
        .request(BuiltInProvider::Ollama)
        .options(options)
        .user_message("hello")
        .send()
        .unwrap()
        .await
        .unwrap();
    let LlmRunOutcome::Completed(response) = result else {
        panic!("{result:?}");
    };
    assert_eq!(response.assistant_rounds.len(), 2);
    assert_eq!(response.assistant_rounds[0].finish_reason, llm::FinishReason::Length);
    assert_eq!(response.assistant_rounds[0].usage.total_tokens, Some(4096));
    assert!(response.tool_executions.is_empty());
    assert_eq!(response.usage.total_tokens, Some(4108));
    let requests = scripted_server.finish();
    assert_eq!(requests[1].request_line, "GET /api/ps HTTP/1.1");
    let body: serde_json::Value = serde_json::from_str(&requests[2].body).unwrap();
    assert_eq!(body["options"]["num_ctx"], json!(4096));
    let retry: serde_json::Value = serde_json::from_str(&requests[3].body).unwrap();
    assert!(
        retry["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("shorter reasoning")
    );
}

#[tokio::test]
async fn repeated_compaction_summarizes_only_current_model_visible_history() {
    let details = json!({"capabilities": ["completion", "tools"]});
    let summary_frame = |content: &str| {
        ScriptedResponse::stream(
            json!({
                "message": {"content": content}, "done": true, "done_reason": "stop",
                "prompt_eval_count": 5, "eval_count": 3
            })
            .to_string(),
        )
    };
    let server = ScriptedServer::start(vec![
        ScriptedResponse::json(200, "OK", details.clone()),
        ScriptedResponse::stream(
            json!({"done": true, "done_reason": "length", "prompt_eval_count": 2500, "eval_count": 1596}).to_string(),
        ),
        ScriptedResponse::json(200, "OK", details.clone()),
        summary_frame("first summary"),
        ScriptedResponse::stream(
            json!({
                "message": {"tool_calls": [{"function": {"name": "read_file", "arguments": {"path": "note.txt"}}}]},
                "done": true, "done_reason": "stop", "prompt_eval_count": 4096, "eval_count": 2
            })
            .to_string(),
        ),
        ScriptedResponse::json(200, "OK", details),
        summary_frame("second summary"),
        summary_frame("done"),
    ]);
    let fixture = tempfile::tempdir().unwrap();
    std::fs::write(fixture.path().join("note.txt"), "latest tool result").unwrap();
    let provider = OllamaProvider::builder().endpoint(server.endpoint()).build().unwrap();
    let runtime = llm::LlmRuntime::builder()
        .provider_with_default(std::sync::Arc::new(provider), "test-model")
        .tools(llm::register_basic_tools(llm::BasicToolConfiguration::new(fixture.path())).unwrap())
        .build()
        .unwrap();
    let mut options = LlmOptions::default();
    options.context.optimization = true;
    options.local.context_size = Some(4096);
    let outcome = runtime
        .request(BuiltInProvider::Ollama)
        .options(options)
        .context([
            llm::ConversationMessage {
                role: llm::ConversationRole::User,
                content: vec![ContentBlock::text("old goal")],
            },
            llm::ConversationMessage {
                role: llm::ConversationRole::Assistant,
                content: vec![ContentBlock::text("old history marker ".repeat(20))],
            },
        ])
        .tools(["read_file"])
        .trusted_folder_grants([llm::TrustedFolder::full_access(fixture.path())])
        .deny_untrusted()
        .user_message("active goal")
        .send()
        .unwrap()
        .await
        .unwrap();
    let LlmRunOutcome::Completed(response) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(response.assistant_rounds.len(), 3);
    assert_eq!(response.tool_executions.len(), 1);
    assert_eq!(response.usage.child_usage.len(), 2);
    let requests = server.finish();
    let first_summary: serde_json::Value = serde_json::from_str(&requests[3].body).unwrap();
    assert!(
        first_summary["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains("old history marker")
    );
    let retried_request: serde_json::Value = serde_json::from_str(&requests[4].body).unwrap();
    assert_eq!(retried_request["messages"][1]["role"], json!("user"));
    assert!(
        retried_request["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains("first summary")
    );
    assert!(
        retried_request["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains("active goal")
    );
    let second_summary: serde_json::Value = serde_json::from_str(&requests[6].body).unwrap();
    let second_summary_input = second_summary["messages"][1]["content"].as_str().unwrap();
    assert!(second_summary_input.contains("first summary"));
    assert!(second_summary_input.contains("latest tool result"));
    assert!(!second_summary_input.contains("old history marker"));
    let final_request: serde_json::Value = serde_json::from_str(&requests[7].body).unwrap();
    assert_eq!(final_request["messages"][0]["role"], json!("user"));
    assert!(
        final_request["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("second summary")
    );
    assert!(
        final_request["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("active goal")
    );
}

#[tokio::test]
async fn length_recovery_compacts_recent_tool_rounds_only_under_high_prompt_pressure() {
    for (input_tokens, include_old_history, retain_recent_result) in
        [(2500, true, true), (16384, true, false), (13000, false, false)]
    {
        let details = if retain_recent_result {
            json!({"capabilities": ["completion", "tools", "thinking"], "thinking": {"values": ["low", "medium", "high"], "default": "medium"}})
        } else {
            json!({"capabilities": ["completion", "tools"]})
        };
        let server = ScriptedServer::start(vec![
            ScriptedResponse::json(200, "OK", details.clone()),
            ScriptedResponse::stream(
                json!({
                    "message": {"tool_calls": [{"function": {"name": "read_file", "arguments": {"path": "note.txt"}}}]},
                    "done": true, "done_reason": "stop", "prompt_eval_count": 100, "eval_count": 2
                })
                .to_string(),
            ),
            ScriptedResponse::stream(
                json!({"done": true, "done_reason": "length", "prompt_eval_count": input_tokens, "eval_count": 200})
                    .to_string(),
            ),
            ScriptedResponse::json(200, "OK", details),
            ScriptedResponse::stream(
                json!({"message": {"content": "compact summary"}, "done": true, "done_reason": "stop"}).to_string(),
            ),
            ScriptedResponse::stream(
                json!({"message": {"content": "done"}, "done": true, "done_reason": "stop"}).to_string(),
            ),
        ]);
        let fixture = tempfile::tempdir().unwrap();
        std::fs::write(fixture.path().join("note.txt"), "recent exact tool result").unwrap();
        let provider = OllamaProvider::builder().endpoint(server.endpoint()).build().unwrap();
        let runtime = llm::LlmRuntime::builder()
            .provider_with_default(std::sync::Arc::new(provider), "test-model")
            .tools(llm::register_basic_tools(llm::BasicToolConfiguration::new(fixture.path())).unwrap())
            .build()
            .unwrap();
        let mut options = LlmOptions::default();
        options.context.optimization = true;
        options.local.context_size = Some(16384);
        let history = if include_old_history {
            vec![
                llm::ConversationMessage {
                    role: llm::ConversationRole::User,
                    content: vec![ContentBlock::text("old goal")],
                },
                llm::ConversationMessage {
                    role: llm::ConversationRole::Assistant,
                    content: vec![ContentBlock::text("old history marker ".repeat(20))],
                },
            ]
        } else {
            Vec::new()
        };

        let outcome = runtime
            .request(BuiltInProvider::Ollama)
            .options(options)
            .context(history)
            .tools(["read_file"])
            .trusted_folder_grants([llm::TrustedFolder::full_access(fixture.path())])
            .deny_untrusted()
            .user_message("active goal")
            .send()
            .unwrap()
            .await
            .unwrap();
        let LlmRunOutcome::Completed(response) = outcome else {
            panic!("{outcome:?}");
        };
        assert_eq!(response.assistant_rounds.len(), 3);
        assert_eq!(response.assistant_rounds[1].finish_reason, llm::FinishReason::Length);
        assert_eq!(response.tool_executions.len(), 1);

        let requests = server.finish();
        let summary: serde_json::Value = serde_json::from_str(&requests[4].body).unwrap();
        assert!(summary.get("think").is_none());
        let summary_text = summary["messages"][1]["content"].as_str().unwrap();
        assert_eq!(summary_text.contains("recent exact tool result"), !retain_recent_result);
        let retry: serde_json::Value = serde_json::from_str(&requests[5].body).unwrap();
        let messages = retry["messages"].as_array().unwrap();
        let recent_result = messages.iter().find(|message| message["role"] == "tool");
        assert_eq!(recent_result.is_some(), retain_recent_result);
        if let Some(result) = recent_result {
            assert_eq!(result["tool_name"], "read_file");
            assert!(result["content"].as_str().unwrap().contains("recent exact tool result"));
        }
        assert!(messages.iter().any(|message| message["role"] == "user"
            && message["content"].as_str().unwrap().contains("active goal")));
    }
}

#[tokio::test]
async fn discovered_runtime_context_sizes_are_preserved_without_request_overrides() {
    for (running_response, observed_input_tokens) in [
        (
            ScriptedResponse::json(500, "Internal Server Error", json!({"error": "ps unavailable"})),
            5000,
        ),
        (
            ScriptedResponse::json(
                200,
                "OK",
                json!({"models": [
                    {"name": "other-model", "context_length": 4096},
                    {"name": "test-model:latest", "model": "test-model:latest", "context_length": 32768}
                ]}),
            ),
            17000,
        ),
    ] {
        let server = ScriptedServer::start(vec![
            ScriptedResponse::json(
                200,
                "OK",
                json!({
                    "capabilities": ["completion", "tools"],
                    "model_info": {"gemma.context_length": 131072},
                    "parameters": "temperature 0.5\nnum_ctx 16384"
                }),
            ),
            running_response,
            ScriptedResponse::stream(
                json!({
                    "message": {"tool_calls": [{"function": {"name": "list_files", "arguments": {}}}]},
                    "done": true, "done_reason": "stop", "prompt_eval_count": observed_input_tokens, "eval_count": 2
                })
                .to_string(),
            ),
            ScriptedResponse::stream(
                json!({
                    "done": true, "done_reason": "length", "prompt_eval_count": 2500, "eval_count": 200
                })
                .to_string(),
            ),
            ScriptedResponse::json(200, "OK", json!({"capabilities": ["completion", "tools"]})),
            ScriptedResponse::stream(
                json!({
                    "message": {"content": "compact summary"}, "done": true, "done_reason": "stop",
                    "prompt_eval_count": 5, "eval_count": 2
                })
                .to_string(),
            ),
            ScriptedResponse::stream(
                json!({
                    "message": {"content": "done"}, "done": true, "done_reason": "stop"
                })
                .to_string(),
            ),
        ]);
        let fixture = tempfile::tempdir().unwrap();
        let provider = OllamaProvider::builder().endpoint(server.endpoint()).build().unwrap();
        let runtime = llm::LlmRuntime::builder()
            .provider_with_default(std::sync::Arc::new(provider), "test-model")
            .tools(llm::register_basic_tools(llm::BasicToolConfiguration::new(fixture.path())).unwrap())
            .build()
            .unwrap();
        let mut options = LlmOptions::default();
        options.context.optimization = true;
        let result = runtime
            .request(BuiltInProvider::Ollama)
            .options(options)
            .context([
                llm::ConversationMessage {
                    role: llm::ConversationRole::User,
                    content: vec![ContentBlock::text("old goal")],
                },
                llm::ConversationMessage {
                    role: llm::ConversationRole::Assistant,
                    content: vec![ContentBlock::text("old history marker ".repeat(20))],
                },
            ])
            .tools(["list_files"])
            .trusted_folder_grants([llm::TrustedFolder::full_access(fixture.path())])
            .deny_untrusted()
            .user_message("current goal")
            .send()
            .unwrap()
            .await
            .unwrap();
        let LlmRunOutcome::Completed(response) = result else {
            panic!("{result:?}");
        };
        assert_eq!(response.tool_executions.len(), 1);
        assert_eq!(response.usage.child_usage.len(), 1);
        assert_eq!(response.assistant_rounds.len(), 3);
        let requests = server.finish();
        assert_eq!(requests[1].request_line, "GET /api/ps HTTP/1.1");
        assert_eq!(requests[4].request_line, "POST /api/show HTTP/1.1");
        for request in [&requests[2], &requests[3], &requests[5], &requests[6]] {
            assert_eq!(request.request_line, "POST /api/chat HTTP/1.1");
            let body: serde_json::Value = serde_json::from_str(&request.body).unwrap();
            assert!(body["options"].get("num_ctx").is_none());
        }
    }
}

#[tokio::test]
async fn sampling_profile_and_reasoning_mode_resolve_to_native_options_independently() {
    use llm::{ReasoningMode, SamplingProfile};
    for (reasoning_mode, expected_think, override_sampling, expected_temperature, expected_top_k, expected_min_p) in [
        (ReasoningMode::Enabled, Some(true), false, 0.3, 64, 0.1),
        (ReasoningMode::Disabled, Some(false), false, 0.1, 40, 0.15),
        (ReasoningMode::Auto, None, false, 0.1, 40, 0.15),
        (ReasoningMode::Enabled, Some(true), true, 0.35, 64, 0.07),
    ] {
        let server = ScriptedServer::start(vec![
            ScriptedResponse::json(
                200,
                "OK",
                json!({
                    "capabilities": ["completion", "thinking"],
                    "thinking": {"default": false, "values": [true, false]}
                }),
            ),
            ScriptedResponse::stream(
                json!({
                    "message": {"content": "done"}, "done": true, "done_reason": "stop"
                })
                .to_string(),
            ),
        ]);
        let provider = OllamaProvider::builder().endpoint(server.endpoint()).build().unwrap();
        let runtime = llm::LlmRuntime::builder()
            .provider_with_default(std::sync::Arc::new(provider), "medgemma2:e4b")
            .build()
            .unwrap();
        let mut request = runtime
            .request(BuiltInProvider::Ollama)
            .sampling(SamplingProfile::Precise)
            .reasoning(reasoning_mode);
        if override_sampling {
            request = request.temperature(0.35).min_p(0.07);
        }
        let result = request.user_message("hello").send().unwrap().await.unwrap();
        assert!(matches!(result, LlmRunOutcome::Completed(_)));

        let requests = server.finish();
        let body: serde_json::Value = serde_json::from_str(&requests[1].body).unwrap();
        let options = &body["options"];
        assert_eq!(body.get("think").and_then(serde_json::Value::as_bool), expected_think);
        assert!((options["temperature"].as_f64().unwrap() - expected_temperature).abs() < 1e-6);
        assert!((options["min_p"].as_f64().unwrap() - expected_min_p).abs() < 1e-6);
        assert!((options["top_p"].as_f64().unwrap() - 0.5).abs() < 1e-6);
        assert_eq!(options["top_k"], json!(expected_top_k));
        assert!((options["repeat_penalty"].as_f64().unwrap() - 1.08).abs() < 1e-6);
        assert!(options.get("profile").is_none());
    }
}

#[tokio::test]
async fn auto_sampling_never_sends_implicit_sampling_parameters() {
    let server = ScriptedServer::start(vec![
        ScriptedResponse::json(200, "OK", json!({"capabilities": ["completion", "thinking"]})),
        ScriptedResponse::stream(
            json!({
                "message": {"content": "done"}, "done": true, "done_reason": "stop"
            })
            .to_string(),
        ),
    ]);
    let provider = OllamaProvider::builder().endpoint(server.endpoint()).build().unwrap();
    let runtime = llm::LlmRuntime::builder()
        .provider_with_default(std::sync::Arc::new(provider), "medgemma2:e4b")
        .build()
        .unwrap();
    let result = runtime
        .request(BuiltInProvider::Ollama)
        .sampling(llm::SamplingProfile::Auto)
        .min_p(0.05)
        .user_message("hello")
        .send()
        .unwrap()
        .await
        .unwrap();
    assert!(matches!(result, LlmRunOutcome::Completed(_)));
    let requests = server.finish();
    let body: serde_json::Value = serde_json::from_str(&requests[1].body).unwrap();
    let options = body["options"].as_object().unwrap();
    assert_eq!(options.len(), 1);
    assert!((options["min_p"].as_f64().unwrap() - 0.05).abs() < 1e-6);
    assert!(body.get("think").is_none());
}

#[tokio::test]
async fn failed_compaction_waits_for_cooldown_unless_context_nears_the_limit() {
    for (second_round_tokens, early_retry) in [(3200, false), (4000, true)] {
        let details = json!({"capabilities": ["completion", "tools"]});
        let read = |tokens| {
            ScriptedResponse::stream(
                json!({
                    "message": {"tool_calls": [{"function": {"name": "read_file", "arguments": {"path": "note.txt"}}}]},
                    "done": true, "done_reason": "stop", "prompt_eval_count": tokens, "eval_count": 2
                })
                .to_string(),
            )
        };
        let mut responses = vec![
            ScriptedResponse::json(200, "OK", details.clone()),
            read(3200),
            ScriptedResponse::json(200, "OK", details.clone()),
            ScriptedResponse::stream(json!({"done": true, "done_reason": "length"}).to_string()),
            read(second_round_tokens),
        ];
        if !early_retry {
            responses.extend([read(3200), read(3200)]);
        }
        responses.extend([
            ScriptedResponse::json(200, "OK", details),
            ScriptedResponse::stream(
                json!({"message": {"content": "compact summary"}, "done": true, "done_reason": "stop"}).to_string(),
            ),
            ScriptedResponse::stream(
                json!({"message": {"content": "done"}, "done": true, "done_reason": "stop"}).to_string(),
            ),
        ]);
        let server = ScriptedServer::start(responses);
        let fixture = tempfile::tempdir().unwrap();
        std::fs::write(fixture.path().join("note.txt"), "file contents").unwrap();
        let provider = OllamaProvider::builder().endpoint(server.endpoint()).build().unwrap();
        let runtime = llm::LlmRuntime::builder()
            .provider_with_default(std::sync::Arc::new(provider), "test-model")
            .tools(llm::register_basic_tools(llm::BasicToolConfiguration::new(fixture.path())).unwrap())
            .build()
            .unwrap();
        let mut options = LlmOptions::default();
        options.context.optimization = true;
        options.local.context_size = Some(4096);
        let mut run = runtime
            .request(BuiltInProvider::Ollama)
            .options(options)
            .context([
                llm::ConversationMessage {
                    role: llm::ConversationRole::User,
                    content: vec![ContentBlock::text("old goal")],
                },
                llm::ConversationMessage {
                    role: llm::ConversationRole::Assistant,
                    content: vec![ContentBlock::text("old history marker ".repeat(20))],
                },
            ])
            .tools(["read_file"])
            .trusted_folder_grants([llm::TrustedFolder::full_access(fixture.path())])
            .deny_untrusted()
            .user_message("active goal")
            .send()
            .unwrap();
        let mut events = run.take_event_stream().unwrap();
        let outcome = run.await.unwrap();
        assert!(matches!(outcome, LlmRunOutcome::Completed(_)), "{outcome:?}");
        let mut current_round = 0;
        let mut optimization_rounds = Vec::new();
        while let Some(event) = events.next().await {
            match event.into_event() {
                Some(llm::RunEvent::ProviderRoundStarted { round }) => current_round = round,
                Some(llm::RunEvent::ContextOptimizationStarted { .. }) => optimization_rounds.push(current_round),
                _ => {}
            }
        }
        assert_eq!(optimization_rounds, [1, if early_retry { 2 } else { 4 }]);
        server.finish();
    }
}

#[tokio::test]
async fn reasoning_modes_are_validated_against_the_selected_model() {
    use llm::{LlmError, OptionHandlingMode, ReasoningMode};

    let boolean_model =
        json!({"capabilities": ["completion", "thinking"], "thinking": {"values": [false, true], "default": false}});
    let granular_model = json!({"capabilities": ["completion", "thinking"], "thinking": {"values": ["low", "medium", "high", "xhigh"], "default": "medium"}});
    let non_thinking_model = json!({"capabilities": ["completion", "tools"]});
    let legacy_model = json!({"capabilities": ["completion", "thinking"]});

    for (model_details, reasoning_mode, option_handling, expected_thinking, should_fail) in [
        (&boolean_model, "high", OptionHandlingMode::Strict, None, true),
        (&granular_model, "disabled", OptionHandlingMode::Strict, None, true),
        (&granular_model, "enabled", OptionHandlingMode::Strict, None, true),
        (&granular_model, "max", OptionHandlingMode::Strict, None, true),
        (
            &granular_model,
            "high",
            OptionHandlingMode::Strict,
            Some(json!("high")),
            false,
        ),
        (
            &granular_model,
            "xhigh",
            OptionHandlingMode::Strict,
            Some(json!("xhigh")),
            false,
        ),
        (&non_thinking_model, "disabled", OptionHandlingMode::Strict, None, true),
        (
            &non_thinking_model,
            "disabled",
            OptionHandlingMode::BestEffort,
            None,
            false,
        ),
        (&granular_model, "disabled", OptionHandlingMode::BestEffort, None, false),
        (&legacy_model, "auto", OptionHandlingMode::Strict, None, false),
        (&legacy_model, "enabled", OptionHandlingMode::Strict, None, true),
    ] {
        let mut scripted_responses = vec![ScriptedResponse::json(200, "OK", model_details.clone())];
        if !should_fail {
            scripted_responses.push(ScriptedResponse::stream(
                json!({"message": {"content": "done"}, "done": true, "done_reason": "stop"}).to_string(),
            ));
        }
        let scripted_server = ScriptedServer::start(scripted_responses);
        let provider = OllamaProvider::builder()
            .endpoint(scripted_server.endpoint())
            .build()
            .unwrap();
        let runtime = llm::LlmRuntime::builder()
            .provider_with_default(std::sync::Arc::new(provider), "test-model")
            .build()
            .unwrap();
        let mut run = runtime
            .request(BuiltInProvider::Ollama)
            .options(LlmOptions {
                handling: option_handling,
                ..Default::default()
            })
            .reasoning(reasoning_mode.parse::<ReasoningMode>().unwrap())
            .user_message("hello")
            .send()
            .unwrap();
        let mut events = run.take_event_stream().unwrap();
        let outcome = run.await.unwrap();
        if should_fail {
            assert!(
                matches!(outcome, LlmRunOutcome::Failed(failed_run) if matches!(failed_run.error, LlmError::UnsupportedReasoning(_)))
            );
            assert_eq!(scripted_server.finish().len(), 1);
        } else {
            assert!(matches!(outcome, LlmRunOutcome::Completed(_)));
            let requests = scripted_server.finish();
            let request_body: serde_json::Value = serde_json::from_str(&requests[1].body).unwrap();
            assert_eq!(request_body.get("think"), expected_thinking.as_ref());
            if option_handling == OptionHandlingMode::BestEffort {
                let mut warning_received = false;
                while let Some(event) = events.next().await {
                    if let Some(llm::RunEvent::Warning(message)) = event.into_event() {
                        warning_received |= message.contains("reasoning mode");
                    }
                }
                assert!(warning_received);
            }
        }
    }
}
