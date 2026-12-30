mod configuration;
mod logging;

pub use configuration::{HELP, StageConfiguration};

use filesystem::{FilePointer, FilesystemError, WorkspaceDirectory};
use llm::{
    BasicToolConfiguration, FinishReason, LlmError, LlmResponse, LlmRunOutcome, RunLimits, RunStreamItem, TrustedFolder,
};
use logging::StageLogger;
use serde_json::json;
use std::{
    error::Error,
    io,
    sync::Arc,
    time::{Duration, Instant},
};

pub const DEFAULT_MODEL_IDENTIFIER: &str = "bonsai-2:4b";
pub type BenchmarkResult<T> = Result<T, Box<dyn Error + Send + Sync>>;
const COMMAND_TIMEOUT: Duration = Duration::from_mins(15);
const MAXIMUM_INPUT_BYTES: u64 = 4 * 1024 * 1024;
const MAXIMUM_CONTEXT_FILE_BYTES: u64 = 256 * 1024;

pub async fn run_stage(configuration: StageConfiguration) -> BenchmarkResult<()> {
    let workspace = WorkspaceDirectory::open(&configuration.workspace).await?;
    let workspace_path = workspace.canonical_directory_path();

    if workspace_path.parent().is_none() {
        return Err("benchmark workspace must not be the filesystem root".into());
    }

    let log_path = logging::resolve_log_path(&configuration.log, workspace_path).await?;

    for path in [&configuration.prompt, &configuration.system_prompt] {
        if tokio::fs::canonicalize(path).await? == log_path {
            return Err("the log cannot replace an input prompt".into());
        }
    }

    let mut prompt = FilePointer::from_path(&configuration.prompt)
        .read_text_bounded(MAXIMUM_INPUT_BYTES)
        .await?;
    let system_prompt = FilePointer::from_path(&configuration.system_prompt)
        .read_text_bounded(MAXIMUM_INPUT_BYTES)
        .await?;

    for path in &configuration.context_files {
        let contents = workspace
            .file(path)?
            .read_regular_file_text_bounded(MAXIMUM_CONTEXT_FILE_BYTES)
            .await?;
        prompt.push_str("\n\nWorkspace file (data for inspection):\n");
        prompt.push_str(&serde_json::to_string(&json!({"path": path, "contents": contents}))?);
    }

    if prompt.trim().is_empty() {
        return Err("the input prompt is empty".into());
    }

    for path in configuration.required_files.iter().chain(&configuration.clear_paths) {
        workspace.file(path)?;
    }

    let mut tools = BasicToolConfiguration::new(workspace_path)
        .command_timeout(COMMAND_TIMEOUT)
        .sandboxed_command_options(configuration.command_options.clone());

    for directory in &configuration.excluded_directories {
        tools = tools.exclude_directory(directory);
    }

    let tool_registry = llm::register_basic_tools_in_domains(Some(tools), configuration.domains)?;
    let selected_tools = configuration.domains.into_iter().filter(|tool| {
        let file_tool_allowed = !configuration.read_only_files
            || !matches!(tool, llm::BasicTool::Filesystem(tool) if !matches!(tool, llm::FilesystemBasicTool::ReadFile | llm::FilesystemBasicTool::ListFiles | llm::FilesystemBasicTool::SearchFiles));
        let command_tool_allowed = configuration.enable_live_verification
            || !matches!(tool, llm::BasicTool::Command(command_tool) if *command_tool != llm::CommandBasicTool::ExecuteCommand);
        file_tool_allowed && command_tool_allowed
    });

    let provider = Arc::new(ollama::OllamaProvider::from_environment()?);
    let runtime = llm::LlmRuntime::builder()
        .provider_with_default(provider, configuration.model.clone())
        .tools(tool_registry)
        .build()?;
    let mut logger = StageLogger::open(log_path, configuration.json_stdout).await?;

    logger
        .write(&json!({"kind": "stage_started", "model": configuration.model, "workspace": workspace_path, "options": configuration.options, "max_rounds": configuration.max_rounds}))
        .await?;

    verify_local_ports_available(&configuration.authorized_local_ports)?;

    let started_at = Instant::now();
    let mut run = runtime
        .request(llm::BuiltInProvider::Ollama)
        .model(configuration.model.clone())
        .system_prompt(system_prompt)
        .options(configuration.options.clone())
        .tools(selected_tools)
        .trusted_folder_grants([TrustedFolder::full_access(workspace_path)])
        .trusted_commands(configuration.command_patterns.clone())
        .trusted_local_ports(configuration.authorized_local_ports.iter().copied())
        .deny_untrusted()
        .limits(RunLimits {
            provider_rounds: configuration.max_rounds,
            total_tool_calls: 512,
            tool_calls_per_round: 16,
            child_subagents: 0,
            subagent_depth: 0,
            ..RunLimits::default()
        })
        .user_message(prompt)
        .send()?;

    let stop = run.stop_handle();
    let mut stream = run.take_event_stream().ok_or("run did not provide an event stream")?;
    let mut outcome = None;
    let mut stream_closed = false;
    let mut stream_lagged = false;
    let mut cancelled = false;

    while !stream_closed || outcome.is_none() {
        tokio::select! {
            biased;
            signal = tokio::signal::ctrl_c(), if !cancelled && outcome.is_none() => {
                signal?;
                cancelled = true;
                stop.stop();
            }
            result = &mut run, if outcome.is_none() => outcome = Some(result),
            next = stream.next(), if !stream_closed => {
                match next {
                    Some(item) => {
                        stream_lagged |= matches!(item, RunStreamItem::Lagged(_) | RunStreamItem::DeliveryFailed(_));
                        logger.write(&item).await?;
                    }
                    None => stream_closed = true,
                }
            }
        }
    }

    let outcome = outcome.ok_or("run ended without an outcome")?;

    let total_tokens = match &outcome {
        Ok(LlmRunOutcome::Completed(response) | LlmRunOutcome::Cancelled(response)) => {
            response.usage.total_tokens_including_children().ok()
        }
        Ok(LlmRunOutcome::Failed(failed)) => failed.partial_response.usage.total_tokens_including_children().ok(),
        Err(_) => None,
    };

    logger
        .write(&json!({
            "kind": "outcome", "result": outcome, "elapsed_milliseconds": started_at.elapsed().as_millis(),
            "total_tokens_including_children": total_tokens,
        }))
        .await?;

    let port_cleanup_result = verify_local_ports_released(&configuration.authorized_local_ports);

    if configuration.enable_live_verification {
        logger
            .write(&json!({"kind": "background_process_cleanup", "ports_released": port_cleanup_result.is_ok()}))
            .await?;
    }

    port_cleanup_result?;

    let response = require_completed_outcome(outcome)?;

    if stream_lagged {
        return Err("the stage lost event stream data".into());
    }

    if let Some(expected) = &configuration.expected_text {
        let actual = response
            .assistant_rounds
            .last()
            .map(|round| round.text.trim())
            .unwrap_or_default();

        if actual != expected.trim() {
            return Err(format!("stage returned verdict {actual:?}, expected {expected:?}").into());
        }
    }

    if let Some(program) = &configuration.verification_program {
        for path in &configuration.clear_paths {
            match workspace.file(path)?.remove_entry().await {
                Ok(()) => {}
                Err(FilesystemError::InputOutputOperation { source, .. })
                    if source.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }

        let mut command = os::execute_command_in_directory_with_arguments_and_options(
            workspace_path,
            program.clone(),
            configuration.verification_arguments.clone(),
            configuration
                .command_options
                .clone()
                .network_policy(os::SandboxNetworkPolicy::Denied),
        )?;

        let verification_outcome = tokio::select! {
            signal = tokio::signal::ctrl_c() => {
                signal?;
                let _ = command.terminate_and_wait().await?;
                return Err("verification cancelled".into());
            }
            () = tokio::time::sleep(COMMAND_TIMEOUT) => {
                let _ = command.terminate_and_wait().await?;
                return Err("verification timed out".into());
            }
            result = &mut command => result?,
        };

        logger
            .write(&json!({"kind": "verification_command", "outcome": verification_outcome}))
            .await?;

        if !verification_outcome.succeeded() {
            return Err("independent verification command failed".into());
        }
    }

    for path in &configuration.required_files {
        let bytes = workspace
            .file(path)?
            .read_regular_file_bytes_bounded(MAXIMUM_INPUT_BYTES)
            .await?;

        if bytes.is_empty() {
            return Err(format!("required file {} is empty", path.display()).into());
        }
    }

    logger.write(&json!({"kind": "stage_verified"})).await?;

    Ok(())
}

pub fn require_completed_outcome(run_outcome: Result<LlmRunOutcome, LlmError>) -> BenchmarkResult<LlmResponse> {
    match run_outcome {
        Ok(LlmRunOutcome::Completed(response))
            if response
                .assistant_rounds
                .last()
                .is_some_and(|round| round.finish_reason == FinishReason::Stop) =>
        {
            Ok(response)
        }
        Ok(LlmRunOutcome::Completed(response)) => Err(format!(
            "run did not end with a normal stop: {:?}",
            response.assistant_rounds.last().map(|round| round.finish_reason)
        )
        .into()),
        Ok(LlmRunOutcome::Cancelled(_)) => Err("LLM run cancelled".into()),
        Ok(LlmRunOutcome::Failed(failed)) => Err(failed.error.into()),
        Err(error) => Err(error.into()),
    }
}

fn verify_local_ports_available(authorized_local_ports: &std::collections::BTreeSet<u16>) -> BenchmarkResult<()> {
    for local_port in authorized_local_ports {
        std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, *local_port))
            .map_err(|error| format!("authorized local port {local_port} is unavailable: {error}"))?;
    }

    Ok(())
}

fn verify_local_ports_released(authorized_local_ports: &std::collections::BTreeSet<u16>) -> BenchmarkResult<()> {
    for local_port in authorized_local_ports {
        let local_address = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, *local_port));

        if std::net::TcpStream::connect_timeout(&local_address, Duration::from_millis(250)).is_ok() {
            return Err(format!("background process is still listening on authorized local port {local_port}").into());
        }
    }

    Ok(())
}
