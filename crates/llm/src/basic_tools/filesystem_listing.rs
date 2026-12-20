use super::BasicToolConfiguration;
use crate::ToolFailure;
use serde_json::{Value, json};
use std::{io, sync::Arc};

const MAXIMUM_FILE_COUNT: usize = 10_000;
const MAXIMUM_SERIALIZED_BYTE_COUNT: usize = 4 * 1024 * 1024;

pub(super) async fn list_files(
    configuration: Arc<BasicToolConfiguration>,
    workspace: filesystem::WorkspaceDirectory,
    stop: crate::StopToken,
) -> Result<Value, ToolFailure> {
    let files = list_relative_file_paths(configuration, workspace, stop).await?;
    Ok(json!({"tool": "list_files", "files": files}))
}

async fn list_relative_file_paths(
    configuration: Arc<BasicToolConfiguration>,
    workspace: filesystem::WorkspaceDirectory,
    stop: crate::StopToken,
) -> Result<Vec<String>, ToolFailure> {
    let worker_stop = stop.clone();
    let worker =
        tokio::task::spawn_blocking(move || collect_relative_file_paths(&configuration, &workspace, &worker_stop));

    match stop.run_until_cancelled(worker).await {
        crate::ControlledFutureOutcome::Cancelled => Err(ToolFailure::Cancelled("file listing cancelled".into())),
        crate::ControlledFutureOutcome::Completed(result) => {
            result.map_err(|error| ToolFailure::Execution(error.to_string()))?
        }
        crate::ControlledFutureOutcome::TimedOut => unreachable!(),
    }
}

fn collect_relative_file_paths(
    configuration: &BasicToolConfiguration,
    workspace: &filesystem::WorkspaceDirectory,
    stop: &crate::StopToken,
) -> Result<Vec<String>, ToolFailure> {
    let mut relative_file_paths = Vec::new();
    let mut serialized_byte_count = 0usize;

    workspace
        .visit_regular_files(
            || stop.is_stopped(),
            |name| {
                configuration
                    .excluded_directory_names()
                    .contains(name.to_string_lossy().as_ref())
            },
            |relative_path| {
                let relative_path = relative_path.to_string_lossy();
                #[cfg(windows)]
                let relative_path = relative_path.replace('\\', "/");
                let encoded_path = serde_json::to_string(&relative_path).map_err(io::Error::other)?;

                serialized_byte_count = serialized_byte_count
                    .saturating_add(encoded_path.len())
                    .saturating_add(1);

                if relative_file_paths.len() >= MAXIMUM_FILE_COUNT
                    || serialized_byte_count > MAXIMUM_SERIALIZED_BYTE_COUNT
                {
                    return Err(io::Error::other("file listing limit exceeded"));
                }

                relative_file_paths.push(relative_path.to_string());

                Ok(())
            },
        )
        .map_err(|error| {
            if stop.is_stopped() {
                ToolFailure::Cancelled("file listing cancelled".into())
            } else {
                ToolFailure::Execution(error.to_string())
            }
        })?;

    relative_file_paths.sort();
    Ok(relative_file_paths)
}

pub(super) async fn search_files(
    configuration: Arc<BasicToolConfiguration>,
    workspace: filesystem::WorkspaceDirectory,
    arguments: &Value,
    stop: crate::StopToken,
) -> Result<Value, ToolFailure> {
    let query = arguments
        .get("query")
        .and_then(Value::as_str)
        .filter(|query| !query.is_empty())
        .ok_or_else(|| ToolFailure::InvalidArguments("query must be nonempty".into()))?;
    let paths = list_relative_file_paths(configuration.clone(), workspace.clone(), stop.clone()).await?;
    let mut matches = Vec::new();
    let mut remaining_scan_bytes = 64 * 1024 * 1024_u64;
    let mut result_bytes = 0_usize;
    let mut skipped_files = 0_usize;
    let mut truncated = false;

    'files: for path in &paths {
        if stop.is_stopped() {
            return Err(ToolFailure::Cancelled("file search cancelled".into()));
        }

        if remaining_scan_bytes == 0 {
            truncated = true;
            break;
        }

        let file = workspace
            .file(path)
            .map_err(|error| ToolFailure::Execution(error.to_string()))?;
        let file_budget = configuration.maximum_file_size.min(remaining_scan_bytes);
        let content = match file.read_regular_file_bytes_bounded(file_budget).await {
            Ok(content) => content,
            Err(filesystem::FilesystemError::FileSizeLimitExceeded { .. }) => {
                remaining_scan_bytes = remaining_scan_bytes.saturating_sub(file_budget);
                skipped_files = skipped_files.saturating_add(1);
                continue;
            }
            Err(_) => {
                skipped_files = skipped_files.saturating_add(1);
                continue;
            }
        };

        remaining_scan_bytes = remaining_scan_bytes.saturating_sub(u64::try_from(content.len()).unwrap_or(u64::MAX));

        let Ok(content) = std::str::from_utf8(&content) else {
            skipped_files = skipped_files.saturating_add(1);
            continue;
        };

        for (index, line) in content.lines().enumerate() {
            if let Some(position) = line.find(query) {
                let start = line.ceil_char_boundary(position.saturating_sub(200));
                let end =
                    line.floor_char_boundary(position.saturating_add(query.len()).saturating_add(200).min(line.len()));
                let entry = json!({"path": path, "line": index.saturating_add(1), "text": &line[start..end]});
                result_bytes = result_bytes.saturating_add(entry.to_string().len());

                if matches.len() >= 100 || result_bytes > 8192 {
                    truncated = true;
                    break 'files;
                }

                matches.push(entry);
            }
        }
    }
    Ok(json!({"tool": "search_files", "matches": matches, "skipped_files": skipped_files, "truncated": truncated}))
}
