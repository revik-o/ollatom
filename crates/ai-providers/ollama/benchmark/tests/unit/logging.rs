#[path = "../../src/logging.rs"]
mod logging;

use llm::{RunEvent, RunId, RunStreamItem, SequencedEvent, ToolAttachment, ToolEvent, ToolOutput};
use logging::{StageLogger, resolve_log_path};
use serde_json::{Value, from_str, json};
use std::fs;
use tempfile::tempdir;
use tokio::test as async_test;

#[async_test]
async fn log_path_must_be_outside_workspace() {
    let fixture = tempdir().unwrap();
    let workspace = fixture.path().join("workspace");
    fs::create_dir(&workspace).unwrap();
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
        .write(&json!({"kind": "event", "text": "line\nline"}))
        .await
        .unwrap();
    logger.write(&json!({"kind": "complete"})).await.unwrap();
    let contents = fs::read_to_string(log).unwrap();
    let records = contents
        .lines()
        .map(|line| from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0]["text"], "line\nline");
}

#[async_test]
async fn screenshot_artifacts_are_saved_once_without_inline_image_bytes() {
    let fixture = tempdir().unwrap();
    let log_path = fixture.path().join("stage-3.jsonl");
    let mut logger = StageLogger::open(log_path.clone(), false).await.unwrap();
    let tool_output = ToolOutput::success_with_attachments(
        "inspection",
        json!({"mode":"visual"}),
        vec![ToolAttachment {
            media_type: "image/jpeg".into(),
            filename: Some("image.jpg".into()),
            data: vec![1, 2, 3],
        }],
    );
    logger
        .write(&RunStreamItem::Event(SequencedEvent {
            run_id: RunId(1),
            sequence: 1,
            event: RunEvent::ProviderRoundStarted { round: 2 },
        }))
        .await
        .unwrap();
    logger
        .write(&RunStreamItem::Event(SequencedEvent {
            run_id: RunId(1),
            sequence: 2,
            event: RunEvent::Tool(ToolEvent::Finished {
                output: tool_output.clone(),
            }),
        }))
        .await
        .unwrap();
    logger
        .write(&json!({
            "kind": "outcome",
            "result": {
                "Ok": {"status": "completed", "response": {"tool_executions": [{"output": tool_output}]}}
            }
        }))
        .await
        .unwrap();
    let records = fs::read_to_string(log_path).unwrap();
    let records = records
        .lines()
        .map(|line| from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    let screenshot_metadata = &records[1]["data"]["event"]["data"]["output"]["attachments"][0];
    assert_eq!(screenshot_metadata["bytes"], 3);
    assert!(screenshot_metadata.get("data").is_none());
    assert_eq!(
        fs::read(screenshot_metadata["path"].as_str().unwrap()).unwrap(),
        [1, 2, 3]
    );
    assert_eq!(
        &records[2]["result"]["Ok"]["response"]["tool_executions"][0]["output"]["attachments"][0],
        screenshot_metadata
    );
    assert_eq!(fs::read_dir(fixture.path().join("screenshots")).unwrap().count(), 1);
}
