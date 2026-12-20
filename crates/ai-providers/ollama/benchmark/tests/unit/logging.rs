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
    let mut logger = StageLogger::open(log.clone()).await.unwrap();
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
