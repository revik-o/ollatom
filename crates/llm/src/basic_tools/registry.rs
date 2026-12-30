use super::{
    BasicToolConfiguration, BasicToolDomains, background_tools::BackgroundCommandTool,
    command_tool::CommandExecutionTool, filesystem_tools::FilesystemTool, local_inspection_tool::LocalInspectionTool,
    web_tool::WebSearchTool,
};
use crate::{LlmError, ToolRegistry};
use filesystem::WorkspaceDirectory;
use std::{fs, sync::Arc};

pub fn register_basic_tools(configuration: BasicToolConfiguration) -> Result<ToolRegistry, LlmError> {
    register_basic_tools_in_domains(Some(configuration), BasicToolDomains::ALL)
}

pub fn register_basic_tools_in_domains(
    configuration: Option<BasicToolConfiguration>,
    domains: BasicToolDomains,
) -> Result<ToolRegistry, LlmError> {
    let mut registry = ToolRegistry::new();
    if domains.contains(BasicToolDomains::FILESYSTEM) || domains.contains(BasicToolDomains::COMMAND) {
        let mut configuration = configuration
            .ok_or_else(|| LlmError::InvalidRequest("local basic tools require a workspace configuration".into()))?;

        configuration.validate(domains)?;

        fs::create_dir_all(&configuration.root_directory)
            .map_err(|error| LlmError::InvalidRequest(format!("basic tool root is unavailable: {error}")))?;
        let workspace_directory = WorkspaceDirectory::open_blocking(&configuration.root_directory)
            .map_err(|error| LlmError::InvalidRequest(format!("basic tool root is unavailable: {error}")))?;

        configuration.root_directory = workspace_directory.canonical_directory_path().to_owned();
        configuration.workspace_directory = Some(workspace_directory);

        let configuration = Arc::new(configuration);

        if domains.contains(BasicToolDomains::FILESYSTEM) {
            for tool in FilesystemTool::create_all(configuration.clone()) {
                registry.register(tool)?;
            }
        }

        if domains.contains(BasicToolDomains::COMMAND) {
            registry.register(CommandExecutionTool::new(configuration.clone()))?;

            for background_tool in BackgroundCommandTool::create_all(configuration.clone()) {
                registry.register(background_tool)?;
            }

            registry.register(LocalInspectionTool::new())?;
        }
    }

    if domains.contains(BasicToolDomains::WEB) {
        registry.register(WebSearchTool::new())?;
    }

    Ok(registry)
}
