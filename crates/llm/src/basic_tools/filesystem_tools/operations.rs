use super::{BasicToolConfiguration, FilesystemBasicTool, filesystem_listing, filesystem_operations, tool_support};
use crate::{StopToken, ToolFailure};
use filesystem::{WorkspaceCapability, WorkspaceFile};
use serde_json::Value;
use std::sync::Arc;

pub(super) fn resolve_workspace_file(
    configuration: &BasicToolConfiguration,
    arguments: &Value,
    argument_name: &str,
) -> Result<WorkspaceFile, ToolFailure> {
    tool_support::resolve_workspace_file_argument(configuration, arguments, argument_name)
}

pub(super) async fn execute_filesystem_operation(
    configuration: Arc<BasicToolConfiguration>,
    operation: FilesystemBasicTool,
    tool_arguments: &Value,
    filesystem_capability: Option<WorkspaceCapability>,
    stop: StopToken,
) -> Result<Value, ToolFailure> {
    match (operation, filesystem_capability) {
        (FilesystemBasicTool::ListFiles, Some(WorkspaceCapability::Directory(workspace))) => {
            filesystem_listing::list_files(configuration, workspace, stop).await
        }
        (FilesystemBasicTool::ReadFile, Some(WorkspaceCapability::File(file))) => {
            filesystem_operations::read_file_from_workspace(&configuration, tool_arguments, file).await
        }
        (FilesystemBasicTool::SearchFiles, Some(WorkspaceCapability::Directory(workspace))) => {
            filesystem_listing::search_files(configuration, workspace, tool_arguments, stop).await
        }
        (FilesystemBasicTool::EditFile, Some(WorkspaceCapability::File(file))) => {
            let _guard = configuration.file_mutation_lock.lock().await;
            filesystem_operations::edit_file_from_workspace(&configuration, tool_arguments, file).await
        }
        (FilesystemBasicTool::WriteFile, Some(WorkspaceCapability::File(file))) => {
            let _guard = configuration.file_mutation_lock.lock().await;
            filesystem_operations::write_file_from_workspace(&configuration, tool_arguments, file).await
        }
        (FilesystemBasicTool::CreateDirectory, Some(WorkspaceCapability::File(file))) => {
            let _guard = configuration.file_mutation_lock.lock().await;
            filesystem_operations::create_directory_from_workspace(tool_arguments, file).await
        }
        (FilesystemBasicTool::RenamePath, Some(WorkspaceCapability::Rename { source, destination })) => {
            let _guard = configuration.file_mutation_lock.lock().await;
            filesystem_operations::rename_path_from_workspace(tool_arguments, source, destination).await
        }
        (FilesystemBasicTool::DeletePath, Some(WorkspaceCapability::File(file))) => {
            let _guard = configuration.file_mutation_lock.lock().await;
            filesystem_operations::delete_path_from_workspace(tool_arguments, file).await
        }
        _ => Err(ToolFailure::Execution(
            "filesystem capability missing from tool plan".into(),
        )),
    }
}
