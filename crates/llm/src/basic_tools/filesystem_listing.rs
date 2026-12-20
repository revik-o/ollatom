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
    let worker_stop = stop.clone();
    let mut worker =
        tokio::task::spawn_blocking(move || collect_relative_file_paths(&configuration, &workspace, &worker_stop));

    tokio::select! {
        biased;
        () = stop.cancelled() => Err(ToolFailure::Cancelled("file listing cancelled".into())),
        result = &mut worker => result.map_err(|error| ToolFailure::Execution(error.to_string()))?,
    }
}

fn collect_relative_file_paths(
    configuration: &BasicToolConfiguration,
    workspace: &filesystem::WorkspaceDirectory,
    stop: &crate::StopToken,
) -> Result<Value, ToolFailure> {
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
    Ok(json!({"tool": "list_files", "files": relative_file_paths}))
}
