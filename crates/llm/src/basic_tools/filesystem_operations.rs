use super::BasicToolConfiguration;
use crate::ToolFailure;
use filesystem::{AtomicCommitStatus, AtomicMetadataPolicy};
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

pub(super) async fn read_file_from_workspace(
    configuration: &BasicToolConfiguration,
    tool_arguments: &Value,
    workspace_file: filesystem::WorkspaceFile,
) -> Result<Value, ToolFailure> {
    let file_content = workspace_file
        .read_regular_file_text_bounded(configuration.maximum_file_size)
        .await
        .map_err(filesystem_operation_failure)?;

    Ok(json!({"tool": "read_file", "path": tool_arguments["path"], "content": file_content}))
}

pub(super) async fn write_file_from_workspace(
    configuration: &BasicToolConfiguration,
    tool_arguments: &Value,
    workspace_file: filesystem::WorkspaceFile,
) -> Result<Value, ToolFailure> {
    let file_content = tool_arguments
        .get("content")
        .and_then(Value::as_str)
        .ok_or_else(|| ToolFailure::InvalidArguments("content must be a string".into()))?;

    let content_size = u64::try_from(file_content.len()).unwrap_or(u64::MAX);

    if content_size > configuration.maximum_file_size {
        return Err(ToolFailure::InvalidArguments("content is too large".into()));
    }

    let content_hash = write_content(workspace_file, file_content.as_bytes().to_vec()).await?;

    Ok(
        json!({"tool": "write_file", "path": tool_arguments["path"], "bytes": content_size, "content_hash": content_hash}),
    )
}

pub(super) async fn edit_file_from_workspace(
    configuration: &BasicToolConfiguration,
    tool_arguments: &Value,
    workspace_file: filesystem::WorkspaceFile,
) -> Result<Value, ToolFailure> {
    let old_text = tool_arguments
        .get("old_text")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| ToolFailure::InvalidArguments("old_text must be nonempty".into()))?;
    let new_text = tool_arguments
        .get("new_text")
        .and_then(Value::as_str)
        .ok_or_else(|| ToolFailure::InvalidArguments("new_text must be a string".into()))?;
    let content = workspace_file
        .read_regular_file_text_bounded(configuration.maximum_file_size)
        .await
        .map_err(filesystem_operation_failure)?;
    let mut matches = content.match_indices(old_text);

    let Some((index, _)) = matches.next() else {
        return Err(ToolFailure::InvalidArguments(
            "old_text was not found; read the file for the exact snippet or use write_file to replace the entire file"
                .into(),
        ));
    };

    let next_boundary = index.saturating_add(old_text.chars().next().map_or(1, char::len_utf8));

    if content[next_boundary..].contains(old_text) {
        return Err(ToolFailure::InvalidArguments("old_text must match exactly once".into()));
    }

    let result_size = content
        .len()
        .saturating_sub(old_text.len())
        .saturating_add(new_text.len());

    if u64::try_from(result_size).unwrap_or(u64::MAX) > configuration.maximum_file_size {
        return Err(ToolFailure::InvalidArguments("edited content is too large".into()));
    }

    let mut content = content;

    content.replace_range(index..index.saturating_add(old_text.len()), new_text);
    let content_hash = write_content(workspace_file, content.into_bytes()).await?;
    Ok(json!({"tool": "edit_file", "path": tool_arguments["path"], "bytes": result_size, "content_hash": content_hash}))
}

async fn write_content(workspace_file: filesystem::WorkspaceFile, contents: Vec<u8>) -> Result<u64, ToolFailure> {
    let mut hasher = DefaultHasher::new();
    contents.hash(&mut hasher);
    let content_hash = hasher.finish();
    let status = workspace_file
        .write_atomically(contents, AtomicMetadataPolicy::PreserveSupported)
        .await
        .map_err(filesystem_operation_failure)?;

    match status {
        AtomicCommitStatus::Succeeded => {}
        AtomicCommitStatus::Failed(error) => return Err(ToolFailure::Execution(error)),
        AtomicCommitStatus::Pending => {
            return Err(ToolFailure::Execution(
                "atomic file write completion was disconnected".into(),
            ));
        }
    }

    Ok(content_hash)
}

pub(super) async fn create_directory_from_workspace(
    tool_arguments: &Value,
    workspace_directory: filesystem::WorkspaceFile,
) -> Result<Value, ToolFailure> {
    workspace_directory
        .create_directory_all()
        .await
        .map_err(filesystem_operation_failure)?;

    Ok(json!({"tool": "create_directory", "path": tool_arguments["path"]}))
}

pub(super) async fn rename_path_from_workspace(
    tool_arguments: &Value,
    source_file: filesystem::WorkspaceFile,
    destination_file: filesystem::WorkspaceFile,
) -> Result<Value, ToolFailure> {
    source_file
        .rename_without_replacement(&destination_file)
        .await
        .map_err(filesystem_operation_failure)?;

    Ok(json!({
        "tool": "rename_path",
        "source": tool_arguments["source"],
        "destination": tool_arguments["destination"]
    }))
}

pub(super) async fn delete_path_from_workspace(
    tool_arguments: &Value,
    workspace_entry: filesystem::WorkspaceFile,
) -> Result<Value, ToolFailure> {
    workspace_entry
        .remove_entry()
        .await
        .map_err(filesystem_operation_failure)?;

    Ok(json!({"tool": "delete_path", "path": tool_arguments["path"]}))
}

fn filesystem_operation_failure(error: filesystem::FilesystemError) -> ToolFailure {
    ToolFailure::Execution(error.to_string())
}
