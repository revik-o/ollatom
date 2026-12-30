#[path = "../../src/logging.rs"]
mod logging;

use logging::{StageLogger, resolve_log_path};

#[tokio::test]
async fn log_path_must_be_outside_workspace() {
    let fixture = tempfile::tempdir().unwrap();
    let workspace = fixture.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let workspace = workspace.canonicalize().unwrap();
    assert!(
        resolve_log_path(&workspace.join("stage.jsonl"), &workspace)
            .await
            .is_err()
    );
    let log = resolve_log_path(&fixture.path().join("stage.jsonl"), &workspace)
        .await
        .unwrap();
    let mut logger = StageLogger::open(log.clone(), false).await.unwrap();
    logger
        .write(&serde_json::json!({"kind": "event", "text": "line\nline"}))
        .await
        .unwrap();
    logger.write(&serde_json::json!({"kind": "complete"})).await.unwrap();
    let contents = std::fs::read_to_string(log).unwrap();
    let records = contents
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0]["text"], "line\nline");
}

#[tokio::test]
async fn screenshot_artifacts_are_saved_once_without_inline_image_bytes() {
    let fixture = tempfile::tempdir().unwrap();
    let log_path = fixture.path().join("stage-3.jsonl");
    let mut logger = StageLogger::open(log_path.clone(), false).await.unwrap();
    let tool_output = llm::ToolOutput::success_with_attachments(
        "inspection",
        serde_json::json!({"mode":"visual"}),
        vec![llm::ToolAttachment {
            media_type: "image/jpeg".into(),
            filename: Some("image.jpg".into()),
            data: vec![1, 2, 3],
        }],
    );
    logger
        .write(&llm::RunStreamItem::Event(llm::SequencedEvent {
            run_id: llm::RunId(1),
            sequence: 1,
            event: llm::RunEvent::ProviderRoundStarted { round: 2 },
        }))
        .await
        .unwrap();
    logger
        .write(&llm::RunStreamItem::Event(llm::SequencedEvent {
            run_id: llm::RunId(1),
            sequence: 2,
            event: llm::RunEvent::Tool(llm::ToolEvent::Finished {
                output: tool_output.clone(),
            }),
        }))
        .await
        .unwrap();
    logger
        .write(&serde_json::json!({
            "kind": "outcome",
            "result": {
                "Ok": {"status": "completed", "response": {"tool_executions": [{"output": tool_output}]}}
            }
        }))
        .await
        .unwrap();
    let records = std::fs::read_to_string(log_path).unwrap();
    let records = records
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .collect::<Vec<_>>();
    let screenshot_metadata = &records[1]["data"]["event"]["data"]["output"]["attachments"][0];
    assert_eq!(screenshot_metadata["bytes"], 3);
    assert!(screenshot_metadata.get("data").is_none());
    assert_eq!(
        std::fs::read(screenshot_metadata["path"].as_str().unwrap()).unwrap(),
        [1, 2, 3]
    );
    assert_eq!(
        &records[2]["result"]["Ok"]["response"]["tool_executions"][0]["output"]["attachments"][0],
        screenshot_metadata
    );
    assert_eq!(
        std::fs::read_dir(fixture.path().join("screenshots")).unwrap().count(),
        1
    );
}
