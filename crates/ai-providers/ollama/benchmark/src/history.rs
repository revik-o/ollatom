use llm::{ContentBlock, ConversationMessage, ConversationRole, LlmError, LlmResponse, append_tool_round_to_history};
use std::collections::{BTreeMap, BTreeSet};

pub fn conversation_history_from_response(
    stage_prompt: &str,
    response: LlmResponse,
) -> Result<Vec<ConversationMessage>, LlmError> {
    let mut history = vec![ConversationMessage {
        role: ConversationRole::User,
        content: vec![ContentBlock::text(stage_prompt)],
    }];
    let mut outputs_by_call_id = response
        .tool_executions
        .into_iter()
        .map(|record| (record.call_id, record.output))
        .collect::<BTreeMap<_, _>>();
    let mut seen_calls = BTreeSet::new();

    for round in response.assistant_rounds {
        let mut tool_calls = Vec::new();
        let mut tool_outputs = Vec::new();

        for call in round.tool_calls {
            if !seen_calls.insert(call.id.clone()) {
                continue;
            }

            let output = outputs_by_call_id.remove(&call.id).ok_or_else(|| {
                LlmError::ToolProtocol(format!("completed response omitted a tool result for {}", call.id))
            })?;
            tool_calls.push(call);
            tool_outputs.push(output);
        }
        
        append_tool_round_to_history(
            &mut history,
            round.text,
            round.visible_reasoning,
            tool_calls,
            tool_outputs,
        )?;
    }

    if !outputs_by_call_id.is_empty() {
        return Err(LlmError::ToolProtocol(
            "completed response omitted an executed tool call".into(),
        ));
    }
    
    Ok(history)
}
