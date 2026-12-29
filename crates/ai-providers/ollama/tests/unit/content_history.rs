use crate::content_history::{native_messages_from_history, native_messages_from_history_with_budget};
use crate::content_media::AttachmentBudget;
use llm::{ContentBlock, ConversationMessage, ConversationRole, ToolCall, ToolOutput};

#[tokio::test]
async fn native_history_rejects_replayed_and_unmatched_tool_results() {
    let call = assistant_tool_call("call-1");
    let result = tool_result("call-1");

    let replayed_result_history = vec![call.clone(), result.clone(), result.clone()];
    assert!(
        native_messages_from_history(None, &replayed_result_history, false, false)
            .await
            .is_err()
    );

    let reused_identifier_history = vec![call.clone(), result, assistant_tool_call("call-1")];
    assert!(
        native_messages_from_history(None, &reused_identifier_history, false, false)
            .await
            .is_err()
    );

    let unmatched_call_history = vec![call];
    assert!(
        native_messages_from_history(None, &unmatched_call_history, false, false)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn native_history_enforces_aggregate_attachment_budget_across_messages() {
    let history = vec![
        user_message(ContentBlock::Binary {
            media_type: "image/png".into(),
            filename: None,
            data: vec![1; 4],
        }),
        user_message(ContentBlock::Binary {
            media_type: "image/png".into(),
            filename: None,
            data: vec![2; 2],
        }),
    ];
    let mut attachment_budget = AttachmentBudget::new(4, 5);

    let error = native_messages_from_history_with_budget(None, &history, false, false, &mut attachment_budget)
        .await
        .unwrap_err();

    assert!(matches!(error, llm::LlmError::InvalidRequest(message) if message.contains("aggregate attachments")));
}

#[tokio::test]
async fn file_attachments_are_read_with_the_remaining_request_budget() {
    let attachment_directory = tempfile::tempdir().unwrap();
    let attachment_path = attachment_directory.path().join("image.png");
    std::fs::write(&attachment_path, [0; 6]).unwrap();
    let history = vec![
        user_message(ContentBlock::Binary {
            media_type: "image/png".into(),
            filename: None,
            data: vec![1; 4],
        }),
        user_message(ContentBlock::File {
            path: attachment_path.to_string_lossy().into_owned(),
            media_type: Some("image/png".into()),
        }),
    ];
    let mut attachment_budget = AttachmentBudget::new(4, 5);

    let error = native_messages_from_history_with_budget(None, &history, false, false, &mut attachment_budget)
        .await
        .unwrap_err();

    assert!(matches!(error, llm::LlmError::InvalidRequest(message) if message.contains("aggregate attachments")));
}

fn user_message(block: ContentBlock) -> ConversationMessage {
    ConversationMessage {
        role: ConversationRole::User,
        content: vec![block],
    }
}

fn assistant_tool_call(call_identifier: &str) -> ConversationMessage {
    ConversationMessage {
        role: ConversationRole::Assistant,
        content: vec![ContentBlock::ToolCall {
            call: ToolCall {
                id: call_identifier.into(),
                name: "echo".into(),
                arguments: serde_json::json!({"value": call_identifier}),
            },
        }],
    }
}

fn tool_result(call_identifier: &str) -> ConversationMessage {
    ConversationMessage {
        role: ConversationRole::Tool,
        content: vec![ContentBlock::ToolResult {
            output: ToolOutput::success(call_identifier, serde_json::json!("done")),
        }],
    }
}

#[tokio::test]
async fn native_tool_result_uses_tool_name_without_internal_identifier() {
    let history = vec![assistant_tool_call("call-1"), tool_result("call-1")];
    let native = native_messages_from_history(None, &history, false, false)
        .await
        .unwrap();
    let serialized = serde_json::to_value(&native[1]).unwrap();
    assert_eq!(serialized["tool_name"], serde_json::json!("echo"));
    assert!(serialized.get("tool_call_identifier").is_none());
}

#[tokio::test]
async fn attachment_can_use_a_bare_relative_file_name() {
    use std::io::Write;

    let mut attachment = tempfile::NamedTempFile::new_in(".").unwrap();
    attachment.write_all(&[1, 2, 3]).unwrap();
    let file_name = attachment.path().file_name().unwrap().to_str().unwrap();
    let bytes = crate::content_media::read_attachment(file_name, "image/png", &AttachmentBudget::default())
        .await
        .unwrap();
    assert_eq!(bytes, [1, 2, 3]);
}

#[tokio::test]
async fn tool_images_are_sent_only_for_latest_result_and_vision_models() {
    use llm::{ContentBlock, ConversationMessage, ConversationRole, ToolAttachment, ToolCall, ToolOutput};
    let mut history = Vec::new();
    for call_identifier in ["first", "second"] {
        history.push(ConversationMessage {
            role: ConversationRole::Assistant,
            content: vec![ContentBlock::ToolCall {
                call: ToolCall {
                    id: call_identifier.into(),
                    name: "inspect_local_url".into(),
                    arguments: serde_json::json!({}),
                },
            }],
        });
        history.push(ConversationMessage {
            role: ConversationRole::Tool,
            content: vec![ContentBlock::ToolResult {
                output: ToolOutput::success_with_attachments(
                    call_identifier,
                    serde_json::json!({"status": 200}),
                    vec![ToolAttachment {
                        media_type: "image/jpeg".into(),
                        filename: Some("screenshot.jpg".into()),
                        data: vec![1, 2, 3],
                    }],
                ),
            }],
        });
    }
    let vision_messages = native_messages_from_history(None, &history, true, true).await.unwrap();
    assert!(vision_messages[1].media.is_empty());
    assert!(vision_messages[1].content.contains("earlier screenshot omitted"));
    assert_eq!(vision_messages[3].media, ["AQID"]);
    let text_messages = native_messages_from_history(None, &history, false, false)
        .await
        .unwrap();
    assert!(text_messages.iter().all(|message| message.media.is_empty()));
}

#[tokio::test]
async fn thinking_history_policy_preserves_assistant_text_and_tool_exchange() {
    let mut assistant = assistant_tool_call("call-1");
    assistant
        .content
        .push(ContentBlock::ReasoningSummary { text: "plan".into() });
    assistant.content.push(ContentBlock::Text { text: "answer".into() });
    let history = [assistant, tool_result("call-1")];

    for omit in [false, true] {
        let messages = native_messages_from_history(None, &history, omit, false).await.unwrap();
        let serialized = serde_json::to_value(&messages).unwrap();
        assert_eq!(
            serialized[0].get("thinking").and_then(|value| value.as_str()),
            (!omit).then_some("plan")
        );
        assert_eq!(serialized[0]["content"], "answer");
        assert_eq!(serialized[0]["tool_calls"][0]["function"]["name"], "echo");
        assert_eq!(serialized[1]["tool_name"], "echo");
    }
}
