use crate::WorkspaceDirectory;
#[cfg(feature = "serde")]
use serde::Serialize;
use std::{
    borrow::Cow,
    collections::{BTreeSet, BinaryHeap},
    io,
    path::{Path, PathBuf},
};

pub fn default_excluded_directories() -> BTreeSet<String> {
    [".git", "node_modules", "target", "dist"]
        .into_iter()
        .map(String::from)
        .collect()
}

pub fn normalized_relative_path(path: &Path) -> Cow<'_, str> {
    let path = path.to_string_lossy();
    #[cfg(windows)]
    if path.contains('\\') {
        return Cow::Owned(path.replace('\\', "/"));
    }
    path
}

#[derive(Debug, Clone)]
pub struct FileSearchOptions {
    pub max_traversed_entries: usize,
    pub max_results: usize,
    pub excluded_directory_names: BTreeSet<String>,
    pub skip_unreadable: bool,
}

impl Default for FileSearchOptions {
    fn default() -> Self {
        Self {
            max_traversed_entries: 20_000,
            max_results: 30,
            excluded_directory_names: default_excluded_directories(),
            skip_unreadable: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize), serde(rename_all = "camelCase"))]
pub struct FileSearchResult {
    pub name: String,
    pub absolute_path: PathBuf,
    pub relative_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSearchOutcome {
    pub results: Vec<FileSearchResult>,
    pub truncated: bool,
}

impl WorkspaceDirectory {
    pub fn search_files(
        &self,
        query: &str,
        options: &FileSearchOptions,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<FileSearchOutcome> {
        if options.max_results == 0 {
            return Ok(FileSearchOutcome {
                results: Vec::new(),
                truncated: false,
            });
        }
        let query = query.replace('\\', "/").to_lowercase();
        let is_path_query = query.contains('/');
        let mut best: BinaryHeap<(u8, String, PathBuf)> = BinaryHeap::new();
        let truncated = self.walk_regular_files(
            options.max_traversed_entries,
            options.skip_unreadable,
            cancelled,
            |name| {
                options
                    .excluded_directory_names
                    .contains(name.to_string_lossy().as_ref())
            },
            |path| {
                if path.to_str().is_none() {
                    return Ok(());
                }
                let relative = normalized_relative_path(path);
                let folded = relative.to_lowercase();
                let name = folded.rsplit('/').next().unwrap_or_default();
                let rank = if query.is_empty() || name == query || (is_path_query && folded == query) {
                    0
                } else if name.starts_with(&query) || (is_path_query && folded.starts_with(&query)) {
                    1
                } else if name.contains(&query) {
                    2
                } else if folded.contains(&query) {
                    3
                } else {
                    return Ok(());
                };
                if best.len() < options.max_results {
                    best.push((rank, folded, path.to_owned()));
                } else if let Some(mut worst) = best.peek_mut()
                    && (rank, folded.as_str()) < (worst.0, worst.1.as_str())
                {
                    *worst = (rank, folded, path.to_owned());
                }
                Ok(())
            },
        )?;
        let results = best
            .into_sorted_vec()
            .into_iter()
            .map(|(_, _, path)| FileSearchResult {
                name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                absolute_path: self.canonical_directory_path().join(&path),
                relative_path: normalized_relative_path(&path).into_owned(),
            })
            .collect();
        Ok(FileSearchOutcome { results, truncated })
    }
}
