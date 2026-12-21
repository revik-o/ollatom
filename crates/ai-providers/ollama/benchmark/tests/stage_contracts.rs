use llm::{AssistantRound, BuiltInProvider, FinishReason, LlmResponse, LlmRunOutcome, Usage};
use ollama_benchmark::require_completed_outcome;

fn completed_run(finish_reasons: &[FinishReason]) -> Result<LlmRunOutcome, llm::LlmError> {
    Ok(LlmRunOutcome::Completed(LlmResponse {
        provider: BuiltInProvider::Ollama.into(),
        model: llm::ModelId::new("test-model")?,
        assistant_rounds: finish_reasons
            .iter()
            .map(|finish_reason| AssistantRound {
                finish_reason: *finish_reason,
                ..AssistantRound::default()
            })
            .collect(),
        tool_executions: Vec::new(),
        usage: Usage::default(),
    }))
}

#[test]
fn benchmark_requires_a_final_normal_stop() {
    assert!(require_completed_outcome(completed_run(&[FinishReason::Stop])).is_ok());
    assert!(require_completed_outcome(completed_run(&[FinishReason::ToolCalls, FinishReason::Stop])).is_ok());

    for finish_reason in [
        FinishReason::ToolCalls,
        FinishReason::Length,
        FinishReason::ContentFilter,
        FinishReason::Error,
        FinishReason::Cancelled,
        FinishReason::Unknown,
    ] {
        assert!(
            require_completed_outcome(completed_run(&[finish_reason])).is_err(),
            "{finish_reason:?} must not count as benchmark success"
        );
    }

    assert!(require_completed_outcome(completed_run(&[])).is_err());
}

fn arguments(extra: &[&str]) -> Vec<std::ffi::OsString> {
    [
        "--workspace",
        "work",
        "--prompt",
        "prompt.md",
        "--system-prompt",
        "system.md",
        "--log",
        "log.jsonl",
        "--model",
        "test-model",
    ]
    .into_iter()
    .chain(extra.iter().copied())
    .map(Into::into)
    .collect()
}

#[test]
fn command_access_is_explicit_and_default_scope_is_filesystem() {
    let default = ollama_benchmark::StageConfiguration::parse(arguments(&[])).unwrap();
    assert_eq!(default.domains, llm::BasicToolDomains::FILESYSTEM);
    assert_eq!(default.model, "test-model:latest");
    assert_eq!(default.command_options.network_policy, os::SandboxNetworkPolicy::Denied);

    let authorized = ollama_benchmark::StageConfiguration::parse(arguments(&[
        "--allow-command",
        "cargo test",
        "--verify-program",
        "cargo",
        "--verify-arg",
        "test",
    ]))
    .unwrap();
    assert_eq!(authorized.domains, llm::BasicToolDomains::LOCAL);
    assert_eq!(authorized.command_patterns, ["cargo test"]);
    assert_eq!(authorized.verification_arguments, ["test"]);
}

#[test]
fn tool_free_evaluation_cannot_grant_command_access() {
    let error = ollama_benchmark::StageConfiguration::parse(arguments(&["--no-tools", "--allow-command", "cargo test"]))
        .unwrap_err();
    assert!(error.to_string().contains("--no-tools"));
    assert!(ollama_benchmark::StageConfiguration::parse(arguments(&["--allow-network"])).is_err());
    assert!(ollama_benchmark::StageConfiguration::parse(arguments(&["--clear-path", "dist"])).is_err());
    assert!(ollama_benchmark::StageConfiguration::parse(arguments(&["--allow-command", "["])).is_err());
    let judge = ollama_benchmark::StageConfiguration::parse(arguments(&[
        "--no-tools",
        "--context-file",
        "src/main.rs",
        "--expected-text",
        "PASS",
    ]))
    .unwrap();
    assert_eq!(judge.domains, llm::BasicToolDomains::NONE);
}

#[cfg(unix)]
#[test]
fn launcher_distinguishes_local_and_remote_endpoints() {
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("run-real.sh");
    let output = std::process::Command::new("bash").arg("-c").arg(
        r#"source "$1"; is_local_ollama_host ''; is_local_ollama_host 'http://127.0.0.1:11434'; is_local_ollama_host '[::1]:1234'; if is_local_ollama_host 'https://remote.example:11434'; then exit 1; fi; if is_local_ollama_host 'http://localhost.remote.example:11434'; then exit 1; fi"#,
    ).arg("test").arg(script).status().unwrap();
    assert!(output.success());
}

#[cfg(unix)]
#[test]
fn launcher_bounds_a_stubborn_child() {
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("run-real.sh");
    let started_at = std::time::Instant::now();
    let status = std::process::Command::new("bash")
        .arg("-c")
        .arg(r#"source "$1"; if run_with_timeout 1 python3 -c 'import time,signal; signal.signal(signal.SIGTERM,signal.SIG_IGN); time.sleep(20)'; then exit 1; else [[ $? -eq 124 ]]; fi"#)
        .arg("test").arg(script).status().unwrap();
    assert!(status.success());
    assert!(started_at.elapsed() < std::time::Duration::from_secs(6));
}

#[test]
fn benchmark_configures_context_and_sampling_with_overrides() {
    let defaults = ollama_benchmark::StageConfiguration::parse(arguments(&[])).unwrap();
    assert!(defaults.options.context.optimization);
    assert_eq!(defaults.options.local.context_size, Some(16_384));
    assert_eq!(defaults.options.generation.profile, llm::SamplingProfile::Precise);
    assert_eq!(defaults.options.generation.temperature, None);
    let custom = ollama_benchmark::StageConfiguration::parse(arguments(&[
        "--num-ctx",
        "8192",
        "--no-optimize-context",
        "--reasoning",
        "high",
        "--sampling",
        "precise",
        "--temperature",
        "0.2",
        "--top-p",
        "0.9",
        "--top-k",
        "40",
        "--min-p",
        "0.05",
        "--repeat-penalty",
        "1.08",
    ]))
    .unwrap();
    assert!(!custom.options.context.optimization);
    assert_eq!(custom.options.local.context_size, Some(8192));
    assert_eq!(
        custom.options.reasoning.mode,
        llm::ReasoningMode::Level {
            level: llm::ReasoningLevel::new("high").unwrap()
        }
    );
    assert_eq!(custom.options.generation.profile, llm::SamplingProfile::Precise);
    assert_eq!(custom.options.generation.temperature, Some(0.2));
    assert_eq!(custom.options.generation.diversity_threshold, Some(0.9));
    assert_eq!(custom.options.generation.max_token_choices, Some(40));
    assert_eq!(custom.options.generation.min_probability, Some(0.05));
    assert_eq!(custom.options.generation.repeat_penalty, Some(1.08));
    assert!(ollama_benchmark::StageConfiguration::parse(arguments(&["--sampling", "invalid"])).is_err());
    let selected = ollama_benchmark::StageConfiguration::parse(arguments(&["--sampling", "creative"])).unwrap();
    assert_eq!(selected.options.generation.profile, llm::SamplingProfile::Creative);
    assert_eq!(selected.options.generation.temperature, None);
}

#[test]
fn benchmark_bounds_model_runs_by_default_and_accepts_positive_overrides() {
    let defaults = ollama_benchmark::StageConfiguration::parse(arguments(&[])).unwrap();
    assert_eq!(defaults.max_rounds, 32);
    assert_eq!(defaults.options.transport.overall_timeout_ms, Some(1_200_000));

    let custom = ollama_benchmark::StageConfiguration::parse(arguments(&[
        "--max-rounds",
        "15",
        "--overall-timeout-secs",
        "90",
        "--sampling",
        "auto",
    ]))
    .unwrap();
    assert_eq!(custom.max_rounds, 15);
    assert_eq!(custom.options.transport.overall_timeout_ms, Some(90_000));
    assert_eq!(custom.options.generation.profile, llm::SamplingProfile::Auto);
    for extra in [
        ["--max-rounds", "0"],
        ["--max-rounds", "65536"],
        ["--overall-timeout-secs", "0"],
        ["--overall-timeout-secs", "18446744073709551615"],
    ] {
        assert!(ollama_benchmark::StageConfiguration::parse(arguments(&extra)).is_err());
    }
}

#[test]
fn benchmark_live_tools_require_explicit_port_and_command_grants() {
    assert!(ollama_benchmark::StageConfiguration::parse(arguments(&["--enable-live-verification"])).is_err());
    assert!(ollama_benchmark::StageConfiguration::parse(arguments(&["--allow-local-port", "5173"])).is_err());
    let configuration = ollama_benchmark::StageConfiguration::parse(arguments(&[
        "--enable-live-verification",
        "--allow-network",
        "--allow-local-port",
        "5173",
        "--allow-command",
        "npm run dev",
    ]))
    .unwrap();
    assert!(configuration.enable_live_verification);
    assert!(configuration.authorized_local_ports.contains(&5173));
}
