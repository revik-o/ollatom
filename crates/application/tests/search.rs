use application::WorkspaceSearch;

#[tokio::test]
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

#[tokio::test]
async fn returns_only_paths_under_the_selected_root_with_the_desktop_wire_names() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("notes.md"), "").unwrap();
    let files = WorkspaceSearch::default()
        .search(root.path().into(), "notes".to_owned())
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(files).unwrap(),
        serde_json::json!([{
            "name": "notes.md",
            "relativePath": "notes.md",
            "absolutePath": root.path().canonicalize().unwrap().join("notes.md")
        }])
    );
}
