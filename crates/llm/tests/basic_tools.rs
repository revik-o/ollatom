mod common;

use llm::{BasicToolConfiguration, register_basic_tools};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

fn temporary_root() -> PathBuf {
    let suffix = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("llm-basic-tools-{suffix}"))
}

#[test]
fn basic_tool_registry_contains_general_file_command_and_search_tools() {
    let root = temporary_root();
    let registry = register_basic_tools(BasicToolConfiguration::new(&root)).unwrap();
    let names = registry
        .definitions()
        .into_iter()
        .map(|definition| definition.name)
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        vec![
            "create_directory",
            "delete_path",
            "edit_file",
            "execute_command",
            "list_files",
            "read_file",
            "rename_path",
            "search_files",
            "web_search",
            "write_file",
        ]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn basic_tool_registry_requires_an_absolute_root() {
    assert!(register_basic_tools(BasicToolConfiguration::new("relative-root")).is_err());
}

#[test]
fn typed_domains_register_only_the_requested_tools() {
    use llm::{
        BasicTool, BasicToolDomains, CommandBasicTool, FilesystemBasicTool, WebBasicTool,
        register_basic_tools_in_domains,
    };
    assert_eq!(
        BasicTool::try_from("read_file").unwrap(),
        BasicTool::Filesystem(FilesystemBasicTool::ReadFile)
    );
    assert_eq!(String::from(CommandBasicTool::ExecuteCommand), "execute_command");
    let web = register_basic_tools_in_domains(None, BasicToolDomains::WEB).unwrap();
    assert_eq!(web.definitions()[0].name, WebBasicTool::WebSearch.as_str());
    assert_eq!(web.definitions().len(), 1);
    assert!(register_basic_tools_in_domains(None, BasicToolDomains::LOCAL).is_err());
    assert_eq!(BasicToolDomains::LOCAL.into_iter().count(), 9);
}

#[tokio::test]
async fn edit_and_search_tools_use_workspace_scope_and_unique_replacements() {
    use llm::{LlmRunOutcome, LlmRuntime, ToolCall, ToolOutput, TrustedFolder};
    use serde_json::json;

    let root = temporary_root();
    fs::create_dir_all(root.join("excluded")).unwrap();
    fs::write(root.join("main.txt"), "hello world\nhello again\n").unwrap();
    fs::write(root.join("excluded/hidden.txt"), "updated world").unwrap();
    let provider = common::ScriptedProvider::new(
        llm::BuiltInProvider::Ollama,
        common::ProviderBehavior::ExecuteToolRound(vec![
            ToolCall {
                id: "edit".into(),
                name: "edit_file".into(),
                arguments: json!({
                    "path": "main.txt", "old_text": "hello world", "new_text": "updated world"
                }),
            },
            ToolCall {
                id: "ambiguous".into(),
                name: "edit_file".into(),
                arguments: json!({
                    "path": "main.txt", "old_text": "o", "new_text": "x"
                }),
            },
            ToolCall {
                id: "search".into(),
                name: "search_files".into(),
                arguments: json!({"query": "updated world"}),
            },
        ]),
    );
    let runtime = LlmRuntime::builder()
        .provider_with_default(provider, "test-model")
        .tools(register_basic_tools(BasicToolConfiguration::new(&root).exclude_directory("excluded")).unwrap())
        .build()
        .unwrap();
    let outcome = runtime
        .request("ollama")
        .tools(["edit_file", "search_files"])
        .trusted_folder_grants([TrustedFolder::full_access(&root)])
        .deny_untrusted()
        .user_message("edit and search")
        .send()
        .unwrap()
        .await
        .unwrap();
    let LlmRunOutcome::Completed(response) = outcome else {
        panic!("{outcome:?}");
    };
    assert!(matches!(
        &response.tool_executions[0].output,
        ToolOutput::Success { .. }
    ));
    assert!(matches!(
        &response.tool_executions[1].output,
        ToolOutput::Failure { .. }
    ));
    let ToolOutput::Success { content, .. } = &response.tool_executions[2].output else {
        panic!("search failed");
    };
    assert_eq!(
        content["matches"],
        json!([{"path": "main.txt", "line": 1, "text": "updated world"}])
    );
    assert_eq!(
        fs::read_to_string(root.join("main.txt")).unwrap(),
        "updated world\nhello again\n"
    );
    fs::remove_dir_all(root).unwrap();
}
