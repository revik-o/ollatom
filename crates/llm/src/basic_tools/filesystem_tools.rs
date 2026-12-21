use super::{BasicToolConfiguration, FilesystemBasicTool, filesystem_listing, filesystem_operations, tool_support};
use crate::{
    AuthorizationGrant, BoxFuture, FilesystemAccess, Tool, ToolCall, ToolDefinition, ToolFailure, ToolOutput, ToolPlan,
};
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
                "List files beneath the configured working directory.",
                json!({}),
                &[],
            ),
            FilesystemBasicTool::ReadFile => tool_support::create_tool_definition(
                operation.as_str(),
                "Read a UTF-8 file by a relative path.",
                json!({"path": {"type": "string", "minLength": 1}}),
                &["path"],
            ),
            FilesystemBasicTool::WriteFile => tool_support::create_tool_definition(
                operation.as_str(),
                "Atomically write UTF-8 content to a relative path. The parent directory must already exist; use create_directory first if needed.",
                json!({"path": {"type": "string", "minLength": 1}, "content": {"type": "string"}}),
                &["path", "content"],
            ),
            FilesystemBasicTool::EditFile => tool_support::create_tool_definition(
                operation.as_str(),
                "Replace one exact, unique snippet in an existing UTF-8 file. Use the smallest unique old_text snippet (usually 3–15 lines) from read_file or search_files. Never pass the entire file in old_text. Use write_file directly when replacing most or all of a file.",
                json!({"path": {"type": "string", "minLength": 1}, "old_text": {"type": "string", "minLength": 1}, "new_text": {"type": "string"}}),
                &["path", "old_text", "new_text"],
            ),
            FilesystemBasicTool::SearchFiles => tool_support::create_tool_definition(
                operation.as_str(),
                "Search workspace UTF-8 files for literal text, returning bounded matching lines and relative paths.",
                json!({"query": {"type": "string", "minLength": 1}}),
                &["query"],
            ),
            FilesystemBasicTool::CreateDirectory => tool_support::create_tool_definition(
                operation.as_str(),
                "Create a directory and missing parents by a relative path.",
                json!({"path": {"type": "string", "minLength": 1}}),
                &["path"],
            ),
            FilesystemBasicTool::RenamePath => tool_support::create_tool_definition(
                operation.as_str(),
                "Rename a file or directory using relative paths.",
                json!({"source": {"type": "string", "minLength": 1}, "destination": {"type": "string", "minLength": 1}}),
                &["source", "destination"],
            ),
            FilesystemBasicTool::DeletePath => tool_support::create_tool_definition(
                operation.as_str(),
                "Delete a file or directory by a relative path.",
                json!({"path": {"type": "string", "minLength": 1}}),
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
                Some(filesystem::WorkspaceCapability::Directory(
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
                    Some(filesystem::WorkspaceCapability::File(file)),
                )
            }
            FilesystemBasicTool::WriteFile => {
                let file = operations::resolve_workspace_file(&self.configuration, &tool_call.arguments, "path")?;

                (
                    vec![tool_support::filesystem_capability(
                        self.configuration.root_directory().join(file.relative_path().as_path()),
                        FilesystemAccess::Modify,
                    )],
                    Some(filesystem::WorkspaceCapability::File(file)),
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
                    Some(filesystem::WorkspaceCapability::File(file)),
                )
            }
            FilesystemBasicTool::CreateDirectory => {
                let file = operations::resolve_workspace_file(&self.configuration, &tool_call.arguments, "path")?;

                (
                    vec![tool_support::filesystem_capability(
                        self.configuration.root_directory().join(file.relative_path().as_path()),
                        FilesystemAccess::Create,
                    )],
                    Some(filesystem::WorkspaceCapability::File(file)),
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
                    Some(filesystem::WorkspaceCapability::Rename { source, destination }),
                )
            }
            FilesystemBasicTool::DeletePath => {
                let file = operations::resolve_workspace_file(&self.configuration, &tool_call.arguments, "path")?;

                (
                    vec![tool_support::filesystem_capability(
                        self.configuration.root_directory().join(file.relative_path().as_path()),
                        FilesystemAccess::Delete,
                    )],
                    Some(filesystem::WorkspaceCapability::File(file)),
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
