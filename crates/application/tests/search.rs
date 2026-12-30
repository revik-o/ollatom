use application::WorkspaceSearch;
use serde_json::{json, to_value};
use std::fs;
use tempfile::tempdir;
use tokio::test as async_test;

#[async_test]
async fn rejects_implicit_and_relative_workspaces() {
    let search = WorkspaceSearch::default();
    for path in ["", ".", "workspace"] {
        assert!(
            search
                .search(path.into(), String::new())
                .await
                .unwrap_err()
                .contains("absolute")
        );
    }
}

#[async_test]
async fn returns_only_paths_under_the_selected_root_with_the_desktop_wire_names() {
    let root = tempdir().unwrap();
    fs::write(root.path().join("notes.md"), "").unwrap();
    let files = WorkspaceSearch::default()
        .search(root.path().into(), "notes".to_owned())
        .await
        .unwrap();
    assert_eq!(
        to_value(files).unwrap(),
        json!([{
            "name": "notes.md",
            "relativePath": "notes.md",
            "absolutePath": root.path().canonicalize().unwrap().join("notes.md")
        }])
    );
}
