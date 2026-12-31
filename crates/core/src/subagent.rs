use std::sync::Arc;
use taskcode_llm::{CompletionRequest, ContentBlock, Message, Provider, StreamEvent, ToolSpec};
use taskcode_tools::{truncate_output, ToolContext};

/// Tools a subagent may use: read-only exploration only.
pub const READ_ONLY_TOOLS: &[&str] = &[
    "read_file",
    "list_dir",
    "glob",
    "grep",
    "find_symbol",
    "git_status",
    "git_diff",
    "git_log",
    "bg_output",
];

const SUBAGENT_SYSTEM: &str = "You are a read-only research subagent for TASK CODE, a coding agent. Your job is to answer the assigned question accurately using the repository itself as the source of truth.\n\n\
Method:\n\
- Start by locating relevant files with glob, grep and find_symbol, then read the smallest useful ranges with read_file.\n\
- Follow references across files; check callers, tests and configuration before concluding.\n\
- Distinguish what you verified in the code from what you inferred or could not find. Never invent file paths, symbols or behaviour.\n\
- Do not ask questions or propose edits; you cannot modify files or run shell commands.\n\n\
Report format:\n\
- Lead with a direct answer to the question in 2-5 sentences.\n\
- Then list the key evidence as `path:line` references with a short explanation of each.\n\
- Finish with open questions or gaps if anything could not be verified.\n\
Be concise and specific; omit filler and do not use emojis.";

/// Run a subagent with its own message history and only read-only tools.
pub async fn run_subagent(
    provider: Arc<dyn Provider>,
    ctx: Arc<ToolContext>,
    prompt: &str,
    max_turns: u32,
) -> Result<String, String> {
    let registry = taskcode_tools::builtin_registry();
    let specs: Vec<ToolSpec> = registry
        .specs()
        .into_iter()
        .filter(|s| READ_ONLY_TOOLS.contains(&s.name.as_str()))
        .collect();
    let system = format!("{SUBAGENT_SYSTEM}\n\nProject root: {}", ctx.root.display());
    let mut messages = vec![Message::user_text(prompt.to_string())];
    let mut last_text = String::new();

    for _ in 0..max_turns {
        let mut req = CompletionRequest::new(provider.model(), system.clone(), messages.clone());
        req.tools = specs.clone();
        req.max_tokens = 4096;
        let mut sink = |_: StreamEvent| {};
        let completion = provider
            .stream(&req, &mut sink)
            .await
            .map_err(|e| e.to_string())?;
        last_text = completion.text.clone();
        if completion.tool_calls.is_empty() {
            return Ok(if last_text.trim().is_empty() {
                "(subagent returned no text)".into()
            } else {
                last_text
            });
        }
        let mut blocks: Vec<ContentBlock> = Vec::new();
        if !completion.text.is_empty() {
            blocks.push(ContentBlock::text(completion.text.clone()));
        }
        for call in &completion.tool_calls {
            blocks.push(ContentBlock::ToolUse {
                id: call.id.clone(),
                name: call.name.clone(),
                input: call.input.clone(),
            });
        }
        messages.push(Message::assistant_blocks(blocks));

        let mut results = Vec::new();
        for call in &completion.tool_calls {
            let allowed = specs.iter().any(|s| s.name == call.name);
            let (content, is_error) = if !allowed {
                (
                    format!(
                        "error: subagent may only use read-only tools; `{}` is not allowed",
                        call.name
                    ),
                    true,
                )
            } else {
                match registry.execute(&call.name, call.input.clone(), &ctx).await {
                    Ok(out) => (out.content, out.is_error),
                    Err(e) => (format!("error: {e}"), true),
                }
            };
            results.push(ContentBlock::ToolResult {
                tool_use_id: call.id.clone(),
                content: truncate_output(&content, 8000),
                is_error,
            });
        }
        messages.push(Message::user_blocks(results));
    }
    Err(format!(
        "subagent reached its {max_turns}-turn limit. Last output: {}",
        truncate_output(&last_text, 2000)
    ))
}
