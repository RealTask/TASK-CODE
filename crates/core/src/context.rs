use taskcode_llm::{estimate_tokens, ContentBlock, Message};

/// Rough token estimate for a message, including tool calls and results.
pub fn estimate_message_tokens(msg: &Message) -> u32 {
    let mut total = 4u32; // role + framing overhead
    for block in &msg.content {
        total = total.saturating_add(match block {
            ContentBlock::Text { text } => estimate_tokens(text),
            ContentBlock::ToolUse { name, input, .. } => {
                estimate_tokens(name) + estimate_tokens(&input.to_string()) + 8
            }
            ContentBlock::ToolResult { content, .. } => estimate_tokens(content) + 6,
        });
    }
    total
}

pub fn total_tokens(system: &str, messages: &[Message]) -> u32 {
    let mut total = estimate_tokens(system);
    for m in messages {
        total = total.saturating_add(estimate_message_tokens(m));
    }
    total
}

/// Compact when the conversation uses more than 80% of the context window.
pub fn should_compact(used: u32, context_tokens: u32) -> bool {
    context_tokens > 0 && (used as u64) * 100 >= (context_tokens as u64) * 80
}

pub fn render_transcript(messages: &[Message]) -> String {
    let mut out = String::new();
    for msg in messages {
        let role = match msg.role {
            taskcode_llm::Role::User => "user",
            taskcode_llm::Role::Assistant => "assistant",
            taskcode_llm::Role::System => "system",
        };
        for block in &msg.content {
            match block {
                ContentBlock::Text { text } => {
                    if !text.trim().is_empty() {
                        out.push_str(&format!("[{role}] {text}\n"));
                    }
                }
                ContentBlock::ToolUse { name, input, .. } => {
                    let args: String = input.to_string().chars().take(300).collect();
                    out.push_str(&format!("[{role} -> tool {name}] {args}\n"));
                }
                ContentBlock::ToolResult {
                    content, is_error, ..
                } => {
                    let snippet: String = content.chars().take(500).collect();
                    out.push_str(&format!(
                        "[tool result{}] {snippet}\n",
                        if *is_error { " error" } else { "" }
                    ));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compaction_threshold_is_eighty_percent() {
        assert!(!should_compact(79, 100));
        assert!(should_compact(80, 100));
        assert!(!should_compact(100, 0));
    }

    #[test]
    fn counts_tool_blocks() {
        let msg = Message::assistant_blocks(vec![
            ContentBlock::text("abcd"),
            ContentBlock::ToolUse {
                id: "1".into(),
                name: "read_file".into(),
                input: serde_json::json!({"path":"a"}),
            },
        ]);
        assert!(estimate_message_tokens(&msg) > 8);
    }
}
