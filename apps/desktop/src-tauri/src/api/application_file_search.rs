use application::{FileSearchResult, WorkspaceSearch};
use std::path::PathBuf;
use tauri::{State, command};

#[command]
pub(crate) async fn search_workspace_files(
    search: State<'_, WorkspaceSearch>,
    query: String,
    root_directory: PathBuf,
) -> Result<Vec<FileSearchResult>, String> {
    search.search(root_directory, query).await
}
