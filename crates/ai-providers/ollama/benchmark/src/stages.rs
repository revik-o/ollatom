use super::{
    AGENT_STAGE_PROMPTS, AGENT_SYSTEM_PROMPT, AVAILABLE_AGENT_TOOL_NAMES, BenchmarkResult, benchmark_limits,
    benchmark_options, require_completed_outcome, summary::run_outcome_summary,
};
use llm::{ConversationMessage, RunStreamItem};
use ollama_benchmark::{
    AgentStageBuildStatus, BenchmarkArtifacts, ModelToolActivity, StageLogger, conversation_history_from_response,
    verify_independent_build,
};
use serde_json::json;
use std::time::Instant;

pub(crate) async fn run_all_agent_stages(
    agent_runtime: &llm::LlmRuntime,
    model_identifier: &str,
    artifacts: &BenchmarkArtifacts,
) -> BenchmarkResult<()> {
    let mut conversation_history = Vec::new();

    for (stage_number, stage_prompt) in AGENT_STAGE_PROMPTS {
        let completed_stage_history = run_agent_stage(
            agent_runtime,
            model_identifier,
            artifacts,
            stage_number,
            stage_prompt,
            &conversation_history,
        )
        .await?;
        conversation_history.extend(completed_stage_history);
    }

    Ok(())
}

pub(crate) async fn run_discovery_stages(
    discovery_runtime: &llm::LlmRuntime,
    model_identifier: &str,
    artifacts: &BenchmarkArtifacts,
) -> BenchmarkResult<()> {
    let stage_one_logger = StageLogger::new(artifacts.open_stage_log(1)?);
    let available_models = discovery_runtime
        .request(llm::BuiltInProvider::Ollama)
        .list_models()
        .await?;
    stage_one_logger.write_line(serde_json::to_string(
        &json!({"stage": 1, "event": "available_models"}),
    )?)?;

    for model_information in &available_models {
        stage_one_logger.write_line(serde_json::to_string(&json!({"model": model_information.id}))?)?;
    }
    stage_one_logger.flush()?;

    if !available_models
        .iter()
        .any(|model_information| model_information.id.as_str() == model_identifier)
    {
        return Err(format!("configured model is unavailable: {model_identifier}").into());
    }

    let stage_two_logger = StageLogger::new(artifacts.open_stage_log(2)?);
    let model_information = discovery_runtime
        .request(llm::BuiltInProvider::Ollama)
        .model(model_identifier)
        .get_info()
        .await?;

    stage_two_logger.write_line(serde_json::to_string(
        &json!({"stage": 2, "event": "model_information"}),
    )?)?;
    stage_two_logger.write_line(serde_json::to_string(&model_information)?)?;
    stage_two_logger.flush()?;

    Ok(())
}

async fn run_agent_stage(
    agent_runtime: &llm::LlmRuntime,
    model_identifier: &str,
    artifacts: &BenchmarkArtifacts,
    stage_number: u8,
    stage_prompt: &str,
    conversation_history: &[ConversationMessage],
) -> BenchmarkResult<Vec<ConversationMessage>> {
    let stage_logger = StageLogger::new(artifacts.open_stage_log(stage_number)?);

    stage_logger.write_line(serde_json::to_string(
        &json!({"stage": stage_number, "prompt": stage_prompt, "context_message_count": conversation_history.len()}),
    )?)?;

    let started_at = Instant::now();
    let mut request = agent_runtime
        .request(llm::BuiltInProvider::Ollama)
        .model(model_identifier)
        .options(benchmark_options())
        .limits(benchmark_limits())
        .system_prompt(AGENT_SYSTEM_PROMPT)
        .context(conversation_history.to_vec())
        .trusted_folder_grants([llm::TrustedFolder::full_access(artifacts.project_root())]);

    if stage_number == 3 {
        request = request
            .tools(["list_files", "read_file", "execute_command"])
            .trusted_commands([r"mise exec -- (?:rustc|cargo) --version"]);
    } else {
        request = request.tools(AVAILABLE_AGENT_TOOL_NAMES).trusted_commands([
            r"mise exec -- npm(?: .*)?",
            r"mise exec -- npx(?: .*)?",
            r"mise exec -- (?:rustc|cargo) --version",
        ]);
    }

    let mut llm_run = request.deny_untrusted().user_message(stage_prompt).send()?;

    let mut event_stream = llm_run
        .take_event_stream()
        .ok_or_else(|| "LLM run did not provide an event stream".to_string())?;

    let stop_handle = llm_run.stop_handle();
    let mut cancellation_requested = false;
    let mut run_future = Box::pin(llm_run);
    let mut run_outcome = None;
    let mut event_stream_ended = false;
    let mut model_tool_activity = ModelToolActivity::default();
    let mut stream_lagged = false;

    while !event_stream_ended || run_outcome.is_none() {
        tokio::select! {
            biased;
            signal_result = tokio::signal::ctrl_c(), if !cancellation_requested && run_outcome.is_none() => {
                signal_result?;
                cancellation_requested = true;
                stop_handle.stop();
            }
            llm_run_result = &mut run_future,
            if run_outcome.is_none() => run_outcome = Some(llm_run_result),
            next_event = event_stream.next(), if !event_stream_ended => {
                match next_event {
                    Some(stream_item) => {
                        if let Some(event) = stream_item.event() {
                            model_tool_activity.record(event);
                        }
                        if matches!(&stream_item, RunStreamItem::Lagged(_) | RunStreamItem::DeliveryFailed(_)) {
                            stream_lagged = true;
                        }
                        stage_logger.write_line(serde_json::to_string(&stream_item)?)?;
                    }
                    None => event_stream_ended = true,
                }
            }
        }
    }

    let run_outcome = run_outcome.ok_or_else(|| "LLM run ended without an outcome".to_string())?;

    stage_logger.write_line(serde_json::to_string(
        &json!({"stage": stage_number, "outcome": run_outcome_summary(&run_outcome)}),
    )?)?;

    stage_logger.flush()?;

    let response = require_completed_outcome(run_outcome, stage_number)?;

    if stream_lagged {
        return Err(format!("stage {stage_number} lost event stream data").into());
    }
    
    stage_logger.write_line(serde_json::to_string(&json!({
        "stage": stage_number,
        "elapsed_milliseconds": started_at.elapsed().as_millis(),
        "total_tokens_including_children": response.usage.total_tokens_including_children()?,
    }))?)?;

    if stage_number == 3 {
        let (rustc_version, cargo_version) = match model_tool_activity.require_rust_toolchain_versions(stage_number) {
            Ok(versions) => versions,
            Err(error) => {
                stage_logger.write_line(serde_json::to_string(&json!({
                    "stage": stage_number,
                    "verification": "failed",
                    "error": error
                }))?)?;
                stage_logger.flush()?;

                return Err(error.into());
            }
        };

        stage_logger.write_line(serde_json::to_string(&json!({
            "stage": stage_number,
            "verification": "rust_toolchain_versions_printed",
            "rustc": rustc_version,
            "cargo": cargo_version
        }))?)?;
    } else {
        let build_status = model_tool_activity
            .require_successful_agent_stage(stage_number)
            .map_err(|error| -> Box<dyn std::error::Error + Send + Sync> { error.into() })?;

        match build_status {
            AgentStageBuildStatus::SuccessfulBuild => {
                if let Err(error) = verify_independent_build(artifacts, &stage_logger).await {
                    stage_logger.write_line(serde_json::to_string(&json!({
                        "stage": stage_number,
                        "verification": "failed",
                        "error": error.to_string()
                    }))?)?;
                    stage_logger.flush()?;

                    return Err(error);
                }
            }
            AgentStageBuildStatus::SkippedAfterToolUnavailable => {
                stage_logger.write_line(serde_json::to_string(&json!({
                    "stage": stage_number,
                    "verification": "skipped_after_tool_unavailable",
                    "node_command_attempts": model_tool_activity.node_command_attempt_count(),
                    "unavailable_node_command_attempts": model_tool_activity
                        .unavailable_node_command_attempt_count(),
                    "successful_model_builds": 0
                }))?)?;

                stage_logger.flush()?;
                
                return Err(format!(
                    "stage {stage_number} could not verify a model build because a required tool was unavailable"
                )
                .into());
            }
        }
    }
    stage_logger.flush()?;

    Ok(conversation_history_from_response(stage_prompt, response)?)
}
