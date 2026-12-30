use filesystem::{FileSearchOptions, WorkspaceDirectory};
use std::{fs, io::ErrorKind};
#[cfg(unix)]
use std::{
    fs::Permissions,
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
};
use tempfile::{Builder, TempDir, tempdir};

fn fixture() -> (TempDir, WorkspaceDirectory) {
    let root = Builder::new().prefix("outside-ancestor").tempdir().unwrap();
    for path in [
        "z/Readme",
        "b/Readme.md",
        "a/b/Readme.md.bak",
        "a/MyREADME.txt",
        "readme-folder/info",
        "aa.txt",
        "bb.txt",
        ".git/readme",
        "target/readme",
        "dist/readme",
        "node_modules/readme",
    ] {
        let file = root.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "").unwrap();
    }
    let workspace = WorkspaceDirectory::open_blocking(root.path()).unwrap();
    (root, workspace)
}

#[test]
fn relative_ranking_excludes_ancestors_and_normalizes_separators() {
    let (_root, workspace) = fixture();
    let search = |query: &str| {
        let outcome = workspace
            .search_files(query, &FileSearchOptions::default(), || false)
            .unwrap();
        assert!(!outcome.truncated);
        outcome.results
    };
    assert!(search("outside-ancestor").is_empty());
    let matches = search("rEaDmE");
    assert_eq!(
        matches
            .iter()
            .map(|entry| entry.relative_path.as_str())
            .collect::<Vec<_>>(),
        [
            "z/Readme",
            "a/b/Readme.md.bak",
            "b/Readme.md",
            "a/MyREADME.txt",
            "readme-folder/info",
        ]
    );
    let path_matches = search("b\\README.md");
    assert_eq!(
        path_matches
            .iter()
            .map(|entry| entry.relative_path.as_str())
            .collect::<Vec<_>>(),
        ["b/Readme.md", "a/b/Readme.md.bak"]
    );
    assert!(matches[0].absolute_path.is_absolute());
}

#[test]
fn bounded_selection_keeps_best_matches_and_empty_queries_are_lexical() {
    let (_root, workspace) = fixture();
    let mut options = FileSearchOptions {
        max_results: 2,
        ..Default::default()
    };
    let search = |query: &str, options: &FileSearchOptions| {
        workspace
            .search_files(query, options, || false)
            .unwrap()
            .results
            .into_iter()
            .map(|file| file.relative_path)
            .collect::<Vec<_>>()
    };
    assert_eq!(search("", &options), ["a/b/Readme.md.bak", "a/MyREADME.txt"]);
    assert_eq!(search("readme", &options), ["z/Readme", "a/b/Readme.md.bak"]);
    options.excluded_directory_names.insert("z".into());
    assert_eq!(search("readme", &options), ["a/b/Readme.md.bak", "b/Readme.md"]);
    options.max_results = 0;
    let empty_outcome = workspace.search_files("readme", &options, || false).unwrap();
    assert!(empty_outcome.results.is_empty());
    assert!(!empty_outcome.truncated);
}

#[test]
fn bfs_prefers_shallow_files_and_returns_partial_truncated_results() {
    let root = tempdir().unwrap();
    for index in 0..8 {
        let nested = root.path().join(format!("a_deep/sub/file_{index}.txt"));
        fs::create_dir_all(nested.parent().unwrap()).unwrap();
        fs::write(nested, "").unwrap();
    }
    fs::write(root.path().join("z_root.txt"), "").unwrap();

    let workspace = WorkspaceDirectory::open_blocking(root.path()).unwrap();
    let options = FileSearchOptions {
        max_traversed_entries: 3,
        ..Default::default()
    };
    let outcome = workspace.search_files("", &options, || false).unwrap();
    assert!(outcome.truncated);
    assert!(outcome.results.iter().any(|file| file.relative_path == "z_root.txt"));
}

#[test]
fn counts_real_entries_and_reports_truncation_and_cancellation() {
    let root = tempdir().unwrap();
    fs::create_dir(root.path().join("empty")).unwrap();
    fs::write(root.path().join("file"), "").unwrap();
    let workspace = WorkspaceDirectory::open_blocking(root.path()).unwrap();
    let mut options = FileSearchOptions {
        max_traversed_entries: 2,
        ..Default::default()
    };
    let complete = workspace.search_files("", &options, || false).unwrap();
    assert_eq!(complete.results.len(), 1);
    assert!(!complete.truncated);
    assert_eq!(
        workspace.search_files("", &options, || true).unwrap_err().kind(),
        ErrorKind::Interrupted
    );
    options.max_traversed_entries = 1;
    let truncated = workspace.search_files("", &options, || false).unwrap();
    assert!(truncated.truncated);
}

#[cfg(unix)]
#[test]
fn skips_links_and_unreadable_directories() {
    struct RestorePermissions(PathBuf);
    impl Drop for RestorePermissions {
        fn drop(&mut self) {
            let _ = fs::set_permissions(&self.0, Permissions::from_mode(0o700));
        }
    }

    let (root, workspace) = fixture();
    symlink(root.path().join("z"), root.path().join("link")).unwrap();
    symlink(root.path().join("aa.txt"), root.path().join("alias")).unwrap();
    let restricted = root.path().join("restricted");
    fs::create_dir(&restricted).unwrap();
    fs::write(restricted.join("private"), "").unwrap();
    fs::set_permissions(&restricted, Permissions::from_mode(0o000)).unwrap();
    let _restore = RestorePermissions(restricted.clone());
    let denied = fs::read_dir(&restricted).is_err();
    let outcome = workspace
        .search_files("", &FileSearchOptions::default(), || false)
        .unwrap();
    assert!(!outcome.truncated);
    let results = outcome.results;
    if denied {
        let strict = FileSearchOptions {
            skip_unreadable: false,
            ..Default::default()
        };
        assert_eq!(
            workspace.search_files("", &strict, || false).unwrap_err().kind(),
            ErrorKind::PermissionDenied
        );
        assert!(!results.iter().any(|file| file.name == "private"));
    }
    assert!(results.iter().any(|file| file.name == "aa.txt"));
    assert!(
        !results
            .iter()
            .any(|file| file.relative_path.starts_with("link/") || file.name == "alias")
    );
}
