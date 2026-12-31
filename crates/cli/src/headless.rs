use anyhow::{bail, Result};
use std::io::{IsTerminal, Read};
use std::path::Path;
use taskcode_core::agent::{Agent, AgentEvent};
use taskcode_core::config::Config;
use tokio::sync::mpsc;

fn json_line(value: serde_json::Value) {
    println!("{}", value);
}

async fn print_events(mut rx: mpsc::UnboundedReceiver<AgentEvent>, json: bool) {
    use std::io::Write;
    while let Some(ev) = rx.recv().await {
        if json {
            match ev {
                AgentEvent::TextDelta(text) => {
                    json_line(serde_json::json!({"type": "text_delta", "text": text}))
                }
                AgentEvent::ToolStarted { name, summary, .. } => json_line(
                    serde_json::json!({"type": "tool_started", "name": name, "summary": summary}),
                ),
                AgentEvent::ToolFinished {
                    name,
                    output,
                    is_error,
                } => json_line(serde_json::json!({
                    "type": "tool_finished", "name": name, "is_error": is_error,
                    "output": output.chars().take(2000).collect::<String>()
                })),
                AgentEvent::Info(msg) => {
                    json_line(serde_json::json!({"type": "info", "message": msg}))
                }
                AgentEvent::Error(msg) => {
                    json_line(serde_json::json!({"type": "error", "message": msg}))
                }
                AgentEvent::TurnFinished { text } => {
                    json_line(serde_json::json!({"type": "turn_finished", "text": text}))
                }
                AgentEvent::Usage {
                    input_tokens,
                    output_tokens,
                    call_cost_usd,
                    total_cost_usd,
                    context_pct,
                } => json_line(serde_json::json!({
                    "type": "usage", "input_tokens": input_tokens, "output_tokens": output_tokens,
                    "call_cost_usd": call_cost_usd, "total_cost_usd": total_cost_usd, "context_pct": context_pct
                })),
                AgentEvent::ApprovalRequest { .. } | AgentEvent::UserQuestion { .. } => {}
                AgentEvent::Status { .. } | AgentEvent::Idle => {}
            }
        } else {
            match ev {
                AgentEvent::TextDelta(text) => {
                    print!("{text}");
                    let _ = std::io::stdout().flush();
                }
                AgentEvent::ToolStarted { name, summary, .. } => {
                    eprintln!("\n[{}] {}", name, summary)
                }
                AgentEvent::ToolFinished { name, is_error, .. } => {
                    eprintln!("[{}] {}", name, if is_error { "failed" } else { "ok" })
                }
                AgentEvent::Info(msg) => eprintln!("· {msg}"),
                AgentEvent::Error(msg) => eprintln!("error: {msg}"),
                AgentEvent::TurnFinished { .. } => println!(),
                AgentEvent::Usage { .. } => {}
                AgentEvent::ApprovalRequest { .. } | AgentEvent::UserQuestion { .. } => {}
                AgentEvent::Status { .. } | AgentEvent::Idle => {}
            }
        }
    }
}

fn read_prompt(prompt: Option<String>) -> Result<String> {
    if let Some(p) = prompt {
        if !p.trim().is_empty() {
            return Ok(p);
        }
    }
    if std::io::stdin().is_terminal() {
        bail!("no prompt given. Usage: taskcode -p \"your task\"");
    }
    let mut buf = String::new();
    std::io::stdin().read_to_string(&mut buf)?;
    if buf.trim().is_empty() {
        bail!("empty prompt on stdin");
    }
    Ok(buf)
}

/// Run one prompt without the TUI. Returns the process exit code.
pub async fn run(
    config: Config,
    root: &Path,
    prompt: Option<String>,
    json: bool,
    yes: bool,
    resume: Option<String>,
) -> Result<i32> {
    let prompt = read_prompt(prompt)?;
    let mut agent = Agent::new(config, root).await?;
    if let Some(id) = &resume {
        let id_opt = if id.is_empty() {
            None
        } else {
            Some(id.as_str())
        };
        let resumed = agent.resume_session(id_opt)?;
        if !json {
            eprintln!("· resumed session {resumed}");
        }
    }
    agent.set_approve_all(yes);
    let (tx, rx) = mpsc::unbounded_channel();
    agent.attach_events(tx, false);
    let printer = tokio::spawn(print_events(rx, json));

    let result = agent.run_prompt(&prompt).await;
    let summary = serde_json::json!({
        "cost_usd": agent.budget.cost_usd,
        "turns": agent.budget.turns,
        "input_tokens": agent.budget.input_tokens,
        "output_tokens": agent.budget.output_tokens,
    });
    drop(agent);
    let _ = printer.await;

    match result {
        Ok(text) => {
            if json {
                json_line(serde_json::json!({"type": "result", "text": text, "usage": summary}));
            } else {
                eprintln!(
                    "· ${:.4} · {} turns · {}/{} tokens",
                    summary["cost_usd"].as_f64().unwrap_or(0.0),
                    summary["turns"],
                    summary["input_tokens"],
                    summary["output_tokens"]
                );
            }
            Ok(0)
        }
        Err(e) => {
            if json {
                json_line(
                    serde_json::json!({"type": "result", "error": e.to_string(), "usage": summary}),
                );
            } else {
                eprintln!("error: {e}");
            }
            Ok(1)
        }
    }
}
