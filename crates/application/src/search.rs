use filesystem::FileSearchOptions;
use filesystem::WorkspaceDirectory;
pub use filesystem::{FileSearchOutcome, FileSearchResult};
use std::{
    io::{self, ErrorKind},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
use tokio::task::spawn_blocking;

struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct WorkspaceSearch {
    generation: Arc<AtomicU64>,
}

impl WorkspaceSearch {
    pub async fn search(&self, root: PathBuf, query: String) -> Result<Vec<FileSearchResult>, String> {
        if !root.is_absolute() {
            return Err("workspace directory must be an absolute path".into());
        }
        let target_generation = self.generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let current = self.generation.clone();
        let dropped = Arc::new(AtomicBool::new(false));
        let _drop_guard = CancelOnDrop(dropped.clone());
        let is_cancelled =
            move || dropped.load(Ordering::Relaxed) || current.load(Ordering::Relaxed) != target_generation;

        spawn_blocking(move || {
            if is_cancelled() {
                return Err(io::Error::from(ErrorKind::Interrupted).to_string());
            }
            let workspace = WorkspaceDirectory::open_blocking(root).map_err(|error| error.to_string())?;
            workspace
                .search_files(&query, &FileSearchOptions::default(), &is_cancelled)
                .map(|outcome| outcome.results)
                .map_err(|error| error.to_string())
        })
        .await
        .map_err(|error| error.to_string())?
    }
}
