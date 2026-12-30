mod common;

use common::{ProviderBehavior, ScriptedProvider};
use llm::{
    BasicTool, BasicToolConfiguration, BasicToolDomains, BuiltInProvider, CommandBasicTool, FilesystemBasicTool,
    LlmError, LlmRunOutcome, LlmRuntime, ToolCall, ToolFailure, ToolOutput, TrustedFolder, WebBasicTool,
    register_basic_tools, register_basic_tools_in_domains,
};
#[cfg(unix)]
use os::{SandboxNetworkPolicy, SandboxedCommandOptions};
use serde_json::json;
use std::{
    env, fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
#[cfg(unix)]
use std::{
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::Path,
    time::Duration,
};
use tokio::test as async_test;

fn temporary_root() -> PathBuf {
    let suffix = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    env::temp_dir().join(format!("llm-basic-tools-{suffix}"))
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
            "inspect_local_url",
            "list_files",
            "read_background_command_output",
            "read_file",
            "rename_path",
            "search_files",
            "start_background_command",
            "stop_background_command",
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
    assert_eq!(
        BasicTool::try_from("read_file").unwrap(),
        BasicTool::Filesystem(FilesystemBasicTool::ReadFile)
    );
    assert_eq!(String::from(CommandBasicTool::ExecuteCommand), "execute_command");
    let web = register_basic_tools_in_domains(None, BasicToolDomains::WEB).unwrap();
    assert_eq!(web.definitions()[0].name, WebBasicTool::WebSearch.as_str());
    assert_eq!(web.definitions().len(), 1);
    assert!(register_basic_tools_in_domains(None, BasicToolDomains::LOCAL).is_err());
    assert_eq!(BasicToolDomains::LOCAL.into_iter().count(), 13);
}

#[async_test]
async fn edit_and_search_tools_use_workspace_scope_and_unique_replacements() {
    let root = temporary_root();

    fs::create_dir_all(root.join("excluded")).unwrap();
    fs::write(root.join("main.txt"), "hello world\nhello again\n").unwrap();
    fs::write(root.join("excluded/hidden.txt"), "updated world").unwrap();

    let provider = ScriptedProvider::new(
        BuiltInProvider::Ollama,
        ProviderBehavior::ExecuteToolRound(vec![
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

#[async_test]
async fn write_file_creates_missing_parents_inside_the_workspace() {
    let root = temporary_root();
    fs::create_dir_all(&root).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&root, root.join("link")).unwrap();

    let provider = ScriptedProvider::new(
        BuiltInProvider::Ollama,
        ProviderBehavior::ExecuteToolRound(vec![
            ToolCall {
                id: "nested".into(),
                name: "write_file".into(),
                arguments: json!({"path": "nested/dir/file.ts", "content": "export const answer = 42;"}),
            },
            #[cfg(unix)]
            ToolCall {
                id: "symlink".into(),
                name: "write_file".into(),
                arguments: json!({"path": "link/blocked/file.ts", "content": "blocked"}),
            },
        ]),
    );
    let runtime = LlmRuntime::builder()
        .provider_with_default(provider, "test-model")
        .tools(register_basic_tools(BasicToolConfiguration::new(&root)).unwrap())
        .build()
        .unwrap();
    let outcome = runtime
        .request("ollama")
        .tools(["write_file"])
        .trusted_folder_grants([TrustedFolder::full_access(&root)])
        .deny_untrusted()
        .user_message("write")
        .send()
        .unwrap()
        .await
        .unwrap();

    let LlmRunOutcome::Completed(response) = outcome else {
        panic!("{outcome:?}");
    };

    assert!(response.tool_executions[0].output.is_success());
    assert_eq!(
        fs::read_to_string(root.join("nested/dir/file.ts")).unwrap(),
        "export const answer = 42;"
    );
    #[cfg(unix)]
    {
        assert!(response.tool_executions[1].output.as_failure().is_some());
        assert!(!root.join("blocked").exists());
    }
    fs::remove_dir_all(root).unwrap();
}

#[async_test]
async fn malformed_command_denial_explains_argument_boundaries() {
    let root = temporary_root();
    let provider = ScriptedProvider::new(
        BuiltInProvider::Ollama,
        ProviderBehavior::ExecuteToolRound(vec![ToolCall {
            id: "command".into(),
            name: "execute_command".into(),
            arguments: json!({"program": "npm", "arguments": ["npm run build"]}),
        }]),
    );

    let runtime = LlmRuntime::builder()
        .provider_with_default(provider, "test-model")
        .tools(register_basic_tools(BasicToolConfiguration::new(&root)).unwrap())
        .build()
        .unwrap();
    let outcome = runtime
        .request("ollama")
        .tools(["execute_command"])
        .trusted_folder_grants([TrustedFolder::full_access(&root)])
        .trusted_commands(["npm run build"])
        .deny_untrusted()
        .user_message("build")
        .send()
        .unwrap()
        .await
        .unwrap();

    let LlmRunOutcome::Completed(response) = outcome else {
        panic!("{outcome:?}");
    };
    let Some(ToolFailure::Denied(message)) = response.tool_executions[0].output.as_failure() else {
        panic!("expected command denial");
    };

    assert!(message.contains(r#"npm "npm run build""#));
    assert!(message.contains("Pass each argument separately without repeating program"));

    fs::remove_dir_all(root).unwrap();
}

#[async_test]
async fn alternating_file_content_warns_and_eventually_stops_the_run() {
    let root = temporary_root();
    let calls = ["first", "second", "first", "second", "first", "unreached"]
        .into_iter()
        .enumerate()
        .map(|(index, content)| ToolCall {
            id: format!("write-{index}"),
            name: if index == 2 { "edit_file" } else { "write_file" }.into(),
            arguments: if index == 2 {
                json!({"path": "main.txt", "old_text": "second", "new_text": content})
            } else {
                json!({"path": "main.txt", "content": content})
            },
        })
        .collect();
    let provider = ScriptedProvider::new(BuiltInProvider::Ollama, ProviderBehavior::ExecuteToolRound(calls));
    let runtime = LlmRuntime::builder()
        .provider_with_default(provider, "test-model")
        .tools(register_basic_tools(BasicToolConfiguration::new(&root)).unwrap())
        .build()
        .unwrap();
    let outcome = runtime
        .request("ollama")
        .tools(["write_file", "edit_file"])
        .trusted_folder_grants([TrustedFolder::full_access(&root)])
        .deny_untrusted()
        .user_message("write")
        .send()
        .unwrap()
        .await
        .unwrap();
    let LlmRunOutcome::Failed(failed) = outcome else {
        panic!("{outcome:?}");
    };
    assert!(matches!(failed.error, LlmError::LoopLimit(_)));
    let records = failed.partial_response.tool_executions;
    assert_eq!(records.len(), 5);
    let warning = records[2].output.content().unwrap()["warning"].as_str().unwrap();
    assert!(warning.contains("already written"));
    assert!(warning.contains("Run a build or check"));
    assert_eq!(fs::read_to_string(root.join("main.txt")).unwrap(), "first");
    fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[async_test]
async fn background_processes_are_run_scoped_and_cleaned_up_before_completion() {
    if !Path::new("/usr/bin/python3").is_file() {
        return;
    }

    let available_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let local_port = available_listener.local_addr().unwrap().port();
    drop(available_listener);
    let root = temporary_root();
    let command_arguments = vec![
        "-u".to_owned(),
        "-m".to_owned(),
        "http.server".to_owned(),
        local_port.to_string(),
        "--bind".to_owned(),
        "127.0.0.1".to_owned(),
    ];
    let provider = ScriptedProvider::new(
        BuiltInProvider::Ollama,
        ProviderBehavior::ExecuteToolRound(vec![
            ToolCall {
                id: "start".into(),
                name: "start_background_command".into(),
                arguments: json!({"program": "python3", "arguments": command_arguments, "ready_timeout_ms": 5000}),
            },
            ToolCall {
                id: "read".into(),
                name: "read_background_command_output".into(),
                arguments: json!({"process_id": "bg_1"}),
            },
            ToolCall {
                id: "unknown".into(),
                name: "stop_background_command".into(),
                arguments: json!({"process_id": "bg_999"}),
            },
        ]),
    );
    let tool_configuration = BasicToolConfiguration::new(&root)
        .sandboxed_command_options(SandboxedCommandOptions::new().network_policy(SandboxNetworkPolicy::Allowed));
    let runtime = LlmRuntime::builder()
        .provider_with_default(provider, "test-model")
        .tools(register_basic_tools(tool_configuration).unwrap())
        .build()
        .unwrap();
    let run_outcome = runtime
        .request("ollama")
        .tools([
            "start_background_command",
            "read_background_command_output",
            "stop_background_command",
        ])
        .trusted_folder_grants([TrustedFolder::full_access(&root)])
        .trusted_commands([format!(r"python3 -u -m http\.server {local_port} --bind 127\.0\.0\.1")])
        .trusted_local_ports([local_port])
        .deny_untrusted()
        .user_message("start a local test server")
        .send()
        .unwrap()
        .await
        .unwrap();
    let LlmRunOutcome::Completed(response) = run_outcome else {
        panic!("{run_outcome:?}");
    };

    assert_eq!(response.tool_executions[0].output.content().unwrap()["running"], true);
    assert_eq!(response.tool_executions[1].output.content().unwrap()["running"], true);
    assert!(matches!(
        response.tool_executions[2].output.as_failure(),
        Some(ToolFailure::InvalidArguments(_))
    ));
    assert!(
        TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, local_port)),
            Duration::from_millis(250)
        )
        .is_err()
    );

    fs::remove_dir_all(root).unwrap();
}

#[async_test]
async fn file_tools_explain_double_escaped_and_oversized_edit_payloads() {
    let root = temporary_root();
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("large.ts"), "first\nsecond\n".repeat(150)).unwrap();
    let oversized_snippet = "incorrect content ".repeat(80);
    let corrupted_source = r#"const text = \"sample\";\n"#.repeat(40);
    let provider = ScriptedProvider::new(
        BuiltInProvider::Ollama,
        ProviderBehavior::ExecuteToolRound(vec![
            ToolCall {
                id: "escaped".into(),
                name: "edit_file".into(),
                arguments: json!({"path": "large.ts", "old_text": r"first\nsecond", "new_text": "replacement"}),
            },
            ToolCall {
                id: "oversized".into(),
                name: "edit_file".into(),
                arguments: json!({"path": "large.ts", "old_text": oversized_snippet, "new_text": "replacement"}),
            },
            ToolCall {
                id: "corrupted".into(),
                name: "write_file".into(),
                arguments: json!({"path": "new.ts", "content": corrupted_source}),
            },
        ]),
    );
    let runtime = LlmRuntime::builder()
        .provider_with_default(provider, "test-model")
        .tools(register_basic_tools(BasicToolConfiguration::new(&root)).unwrap())
        .build()
        .unwrap();
    let run_outcome = runtime
        .request("ollama")
        .tools(["edit_file", "write_file"])
        .trusted_folder_grants([TrustedFolder::full_access(&root)])
        .deny_untrusted()
        .user_message("edit")
        .send()
        .unwrap()
        .await
        .unwrap();
    let LlmRunOutcome::Completed(response) = run_outcome else {
        panic!("{run_outcome:?}");
    };

    assert!(
        matches!(response.tool_executions[0].output.as_failure(), Some(ToolFailure::InvalidArguments(message)) if message.contains(r"literal \n"))
    );
    assert!(
        matches!(response.tool_executions[1].output.as_failure(), Some(ToolFailure::InvalidArguments(message)) if message.contains("too large"))
    );
    assert!(
        response.tool_executions[2].output.content().unwrap()["warning"]
            .as_str()
            .unwrap()
            .contains("double-escaped")
    );

    fs::remove_dir_all(root).unwrap();
}
