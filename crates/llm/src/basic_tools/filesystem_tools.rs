use super::{BasicToolConfiguration, FilesystemBasicTool, filesystem_listing, filesystem_operations, tool_support};
use crate::{
    AuthorizationGrant, BoxFuture, FilesystemAccess, Tool, ToolCall, ToolDefinition, ToolFailure, ToolOutput, ToolPlan,
};
use filesystem::WorkspaceCapability;
use serde_json::json;
use std::sync::Arc;

mod operations;

#[derive(Clone)]
pub(super) struct FilesystemTool {
    configuration: Arc<BasicToolConfiguration>,
    operation: FilesystemBasicTool,
    definition: ToolDefinition,
}

impl FilesystemTool {
    pub(super) fn create_all(configuration: Arc<BasicToolConfiguration>) -> [Self; 8] {
        FilesystemBasicTool::ALL.map(|operation| Self::new(configuration.clone(), operation))
    }

    fn new(configuration: Arc<BasicToolConfiguration>, operation: FilesystemBasicTool) -> Self {
        let definition = match operation {
            FilesystemBasicTool::ListFiles => tool_support::create_tool_definition(
                operation.as_str(),
                "Recursively list all regular files in the workspace as relative paths (sorted). Excluded directories (such as node_modules) and empty directories are omitted. Use this instead of ls or find.",
                json!({}),
                &[],
            ),
            FilesystemBasicTool::ReadFile => tool_support::create_tool_definition(
                operation.as_str(),
                "Read a UTF-8 file from the workspace. Use this instead of cat or head.",
                json!({
                    "path": {
                        "type": "string",
                        "minLength": 1,
                        "description": "Relative file path inside the workspace, e.g. src/App.tsx (no leading / or ..)."
                    }
                }),
                &["path"],
            ),
            FilesystemBasicTool::WriteFile => tool_support::create_tool_definition(
                operation.as_str(),
                "Atomically create or overwrite a UTF-8 file in the workspace. Missing parent directories are created automatically. Use for new files or full rewrites.",
                json!({
                    "path": {
                        "type": "string",
                        "minLength": 1,
                        "description": "Relative file path inside the workspace, e.g. src/components/TodoItem.tsx (no leading / or ..)."
                    },
                    "content": {
                        "type": "string",
                        "description": "Full UTF-8 text content to write to the file."
                    }
                }),
                &["path", "content"],
            ),
            FilesystemBasicTool::EditFile => tool_support::create_tool_definition(
                operation.as_str(),
                "Replace one exact, unique snippet in an existing UTF-8 file. Use the smallest unique old_text snippet (usually 3–15 lines) copied from read_file or search_files. Never pass the entire file in old_text; use write_file when replacing most or all of a file.",
                json!({
                    "path": {
                        "type": "string",
                        "minLength": 1,
                        "description": "Relative path to an existing UTF-8 file in the workspace, e.g. src/App.tsx."
                    },
                    "old_text": {
                        "type": "string",
                        "minLength": 1,
                        "description": "Exact existing snippet (3–15 lines) that appears once in the file."
                    },
                    "new_text": {
                        "type": "string",
                        "description": "Replacement text for old_text."
                    }
                }),
                &["path", "old_text", "new_text"],
            ),
            FilesystemBasicTool::SearchFiles => tool_support::create_tool_definition(
                operation.as_str(),
                "Search workspace UTF-8 files for literal text, returning matching relative paths and lines. Use this instead of grep or rg.",
                json!({
                    "query": {
                        "type": "string",
                        "minLength": 1,
                        "description": "Exact literal text to search for across workspace files."
                    }
                }),
                &["query"],
            ),
            FilesystemBasicTool::CreateDirectory => tool_support::create_tool_definition(
                operation.as_str(),
                "Create a directory and any missing parents in the workspace. Use this instead of mkdir.",
                json!({
                    "path": {
                        "type": "string",
                        "minLength": 1,
                        "description": "Relative directory path inside the workspace, e.g. src/components (no leading / or ..)."
                    }
                }),
                &["path"],
            ),
            FilesystemBasicTool::RenamePath => tool_support::create_tool_definition(
                operation.as_str(),
                "Rename or move a file or directory within the workspace. Use this instead of mv.",
                json!({
                    "source": {
                        "type": "string",
                        "minLength": 1,
                        "description": "Existing relative path inside the workspace."
                    },
                    "destination": {
                        "type": "string",
                        "minLength": 1,
                        "description": "New relative path inside the workspace (must not already exist)."
                    }
                }),
                &["source", "destination"],
            ),
            FilesystemBasicTool::DeletePath => tool_support::create_tool_definition(
                operation.as_str(),
                "Delete a file or directory inside the workspace. Use this instead of rm.",
                json!({
                    "path": {
                        "type": "string",
                        "minLength": 1,
                        "description": "Relative path to the file or directory to delete inside the workspace."
                    }
                }),
                &["path"],
            ),
        };

        Self {
            configuration,
            operation,
            definition,
        }
    }
}

impl Tool for FilesystemTool {
    fn definition(&self) -> ToolDefinition {
        self.definition.clone()
    }

    fn plan(&self, tool_call: &ToolCall) -> Result<ToolPlan, ToolFailure> {
        let (required_capabilities, filesystem_capability) = match self.operation {
            FilesystemBasicTool::ListFiles | FilesystemBasicTool::SearchFiles => (
                vec![tool_support::filesystem_capability(
                    self.configuration.root_directory().to_owned(),
                    FilesystemAccess::Read,
                )],
                Some(WorkspaceCapability::Directory(
                    self.configuration.workspace_directory().clone(),
                )),
            ),
            FilesystemBasicTool::ReadFile => {
                let file = operations::resolve_workspace_file(&self.configuration, &tool_call.arguments, "path")?;

                (
                    vec![tool_support::filesystem_capability(
                        self.configuration.root_directory().join(file.relative_path().as_path()),
                        FilesystemAccess::Read,
                    )],
                    Some(WorkspaceCapability::File(file)),
                )
            }
            FilesystemBasicTool::WriteFile => {
                let file = operations::resolve_workspace_file(&self.configuration, &tool_call.arguments, "path")?;

                (
                    vec![tool_support::filesystem_capability(
                        self.configuration.root_directory().join(file.relative_path().as_path()),
                        FilesystemAccess::Modify,
                    )],
                    Some(WorkspaceCapability::File(file)),
                )
            }
            FilesystemBasicTool::EditFile => {
                let file = operations::resolve_workspace_file(&self.configuration, &tool_call.arguments, "path")?;
                let path = self.configuration.root_directory().join(file.relative_path().as_path());
                (
                    vec![
                        tool_support::filesystem_capability(path.clone(), FilesystemAccess::Read),
                        tool_support::filesystem_capability(path, FilesystemAccess::Modify),
                    ],
                    Some(WorkspaceCapability::File(file)),
                )
            }
            FilesystemBasicTool::CreateDirectory => {
                let file = operations::resolve_workspace_file(&self.configuration, &tool_call.arguments, "path")?;

                (
                    vec![tool_support::filesystem_capability(
                        self.configuration.root_directory().join(file.relative_path().as_path()),
                        FilesystemAccess::Create,
                    )],
                    Some(WorkspaceCapability::File(file)),
                )
            }
            FilesystemBasicTool::RenamePath => {
                let source = operations::resolve_workspace_file(&self.configuration, &tool_call.arguments, "source")?;

                let destination =
                    operations::resolve_workspace_file(&self.configuration, &tool_call.arguments, "destination")?;

                (
                    vec![
                        tool_support::filesystem_capability(
                            self.configuration
                                .root_directory()
                                .join(source.relative_path().as_path()),
                            FilesystemAccess::Rename,
                        ),
                        tool_support::filesystem_capability(
                            self.configuration
                                .root_directory()
                                .join(destination.relative_path().as_path()),
                            FilesystemAccess::Create,
                        ),
                    ],
                    Some(WorkspaceCapability::Rename { source, destination }),
                )
            }
            FilesystemBasicTool::DeletePath => {
                let file = operations::resolve_workspace_file(&self.configuration, &tool_call.arguments, "path")?;

                (
                    vec![tool_support::filesystem_capability(
                        self.configuration.root_directory().join(file.relative_path().as_path()),
                        FilesystemAccess::Delete,
                    )],
                    Some(WorkspaceCapability::File(file)),
                )
            }
        };

        Ok(tool_support::create_tool_plan_with_filesystem_capability(
            tool_call,
            tool_call.arguments.clone(),
            required_capabilities,
            None,
            filesystem_capability,
        ))
    }

    fn execute(
        &self,
        tool_plan: ToolPlan,
        authorization_grant: AuthorizationGrant,
    ) -> BoxFuture<'static, Result<ToolOutput, ToolFailure>> {
        let configuration = self.configuration.clone();
        let operation = self.operation;

        Box::pin(async move {
            authorization_grant.claim_capabilities(&tool_plan.required_capabilities)?;

            let tool_output_content = operations::execute_filesystem_operation(
                configuration,
                operation,
                &tool_plan.normalized_arguments,
                tool_plan.filesystem_capability,
                authorization_grant.stop_token().clone(),
            )
            .await?;

            Ok(ToolOutput::success(tool_plan.call.id, tool_output_content))
        })
    }
}
