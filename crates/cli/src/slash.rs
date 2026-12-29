use serde_json::json;
use taskcode_core::agent::Agent;
use taskcode_core::loops::{parse_loop_command, LoopCommand};
use taskcode_core::session::Session;
use taskcode_safety::Mode;

/// Built-in commands with descriptions and argument hints, used by the TUI
/// completion popup and command palette.
pub const BUILTIN_COMMANDS: &[(&str, &str, &str)] = &[
    ("help", "show all commands and shortcuts", ""),
    ("model", "show or switch the model", "[name]"),
    (
        "mode",
        "set permission mode",
        "[plan|ask|auto-edit|full-auto]",
    ),
    ("plan", "switch to read-only plan mode", ""),
    ("clear", "clear the conversation", ""),
    ("compact", "summarize older context now", ""),
    ("resume", "resume the latest or a specific session", "[id]"),
    ("sessions", "list saved sessions in this project", ""),
    ("undo", "restore files from the last checkpoint", ""),
    ("diff", "show git diff of the working tree", ""),
    ("cost", "show tokens, turns and cost", ""),
    ("init", "create TASKCODE.md project rules", ""),
    ("skills", "list available skills", ""),
    ("skill", "load and show a skill", "<name>"),
    ("commands", "list custom commands", ""),
    ("mcp", "show MCP servers and tools", ""),
    (
        "theme",
        "switch theme (dark/light/warm/neon/mono)",
        "[name]",
    ),
    ("todos", "toggle the todos sidebar", ""),
    ("loop", "repeat a prompt on a timer", "<interval> <prompt>"),
    (
        "goal",
        "work until a check command passes",
        "<prompt> --check <cmd>",
    ),
    ("fix", "run tests and fix failures until green", ""),
    ("review-loop", "subagent review and fix loop", ""),
    ("exit", "quit TASK CODE", ""),
];

/// Return all available commands (built-ins plus project custom commands).
pub fn command_items(agent: &Agent) -> Vec<taskcode_tui::CommandItem> {
    use taskcode_tui::CommandItem;
    let mut items: Vec<CommandItem> = BUILTIN_COMMANDS
        .iter()
        .map(|(name, desc, hint)| CommandItem::new(*name, *desc, *hint))
        .collect();
    for cmd in agent.commands.list() {
        items.push(CommandItem::new(
            cmd.name.clone(),
            cmd.description.clone(),
            cmd.argument_hint.clone().unwrap_or_default(),
        ));
    }
    items
}

pub const HELP: &str = "\
Commands:
  /help                 show this help
  /model [name]         show or switch the model
  /mode [name]          show or set the mode (plan, ask, auto-edit, full-auto)
  /plan                 switch to read-only plan mode
  /clear                clear the conversation
  /compact              summarize older context now
  /resume [id]          resume the latest or a specific session
  /sessions             list saved sessions in this project
  /undo                 restore the files from the last edit checkpoint
  /diff                 show git diff of the working tree
  /cost                 show turns, tokens, cost and context usage
  /init                 create TASKCODE.md project rules
  /skills               list skills
  /skill <name>         load and show a skill
  /commands             list custom commands from .taskcode/commands
  /<command> [args]     run a custom command
  /mcp                  show MCP servers and tools
  /theme [name]         show or switch theme (dark, light, warm, neon, mono)
  /todos                toggle the todos sidebar
  /loop <interval> <p>  repeat a prompt on a timer (e.g. /loop 5m check the build)
  /goal <p> --check \"<cmd>\"  work until the check command passes
  /fix                  run tests and fix failures until green
  /review-loop          subagent reviews changes, you fix, up to 3 rounds
  /exit                 quit

Keys: ⏎ send · ⇧⏎ newline · Tab autocomplete · @ files · Ctrl+P palette · ? help
      PgUp/PgDn/wheel scroll · Ctrl+B todos · Ctrl+T theme · Ctrl+L clear · Esc cancel";

/// Result of handling a slash command.
#[derive(Debug, PartialEq, Eq)]
pub enum SlashOutcome {
    /// Show a short message in the chat.
    Message(String),
    /// Run the expanded text as a model prompt (custom commands).
    Prompt(String),
}

impl SlashOutcome {
    fn message(text: impl Into<String>) -> Self {
        SlashOutcome::Message(text.into())
    }
}

async fn tool_msg(agent: &Agent, name: &str, args: serde_json::Value) -> String {
    match agent.tools.execute(name, args, &agent.ctx).await {
        Ok(out) => out.content,
        Err(e) => format!("error: {e}"),
    }
}

async fn run_loop_command(agent: &mut Agent, trimmed: &str) -> String {
    let max_rounds = agent.config.agent.loop_max_rounds.max(1);
    match parse_loop_command(trimmed) {
        None => "usage: /loop <interval> <prompt> · /goal <prompt> --check \"<command>\" · /fix · /review-loop".to_string(),
        Some(LoopCommand::Loop { interval, prompt }) => match agent.run_loop_command(interval, &prompt, max_rounds).await {
            Ok(text) => format!("loop finished.\n{text}"),
            Err(e) => format!("loop stopped: {e}"),
        },
        Some(LoopCommand::Goal { prompt, check }) => match agent.run_goal(&prompt, &check, max_rounds).await {
            Ok(text) => format!("goal reached.\n{text}"),
            Err(e) => format!("goal stopped: {e}"),
        },
        Some(LoopCommand::Fix) => match agent.run_fix(max_rounds).await {
            Ok(text) => text,
            Err(e) => format!("fix loop stopped: {e}"),
        },
        Some(LoopCommand::ReviewLoop) => match agent.run_review_loop(3).await {
            Ok(text) => text,
            Err(e) => format!("review loop stopped: {e}"),
        },
    }
}

fn commands_list(agent: &Agent) -> String {
    let commands = agent.commands.list();
    if commands.is_empty() {
        return "no custom commands yet. Create .taskcode/commands/<name>.md with front matter (`description`) and a prompt body.".into();
    }
    commands
        .iter()
        .map(|command| {
            let hint = command
                .argument_hint
                .as_ref()
                .map(|h| format!(" {h}"))
                .unwrap_or_default();
            format!("/{}{}  {}", command.name, hint, command.description)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn sessions_list(agent: &Agent) -> String {
    let sessions = Session::list(&agent.root);
    if sessions.is_empty() {
        return "no saved sessions in this project".into();
    }
    sessions
        .iter()
        .take(20)
        .map(|session| {
            format!(
                "{}  {} msg  {}",
                session.id, session.messages, session.model
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Handle a slash command. Returns the outcome, or `None` if `input` is not a command.
pub async fn dispatch(agent: &mut Agent, input: &str) -> Option<SlashOutcome> {
    let trimmed = input.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    let (cmd, rest) = match trimmed.split_once(char::is_whitespace) {
        Some((c, r)) => (c, r.trim()),
        None => (trimmed, ""),
    };
    let outcome = match cmd {
        "/help" => SlashOutcome::message(HELP),
        "/model" => {
            if rest.is_empty() {
                SlashOutcome::message(format!(
                    "model: {} ({})",
                    agent.model(),
                    agent.config.provider.kind
                ))
            } else {
                match agent.set_model(rest) {
                    Ok(()) => SlashOutcome::message(format!("model: {rest}")),
                    Err(e) => SlashOutcome::message(format!("error: {e}")),
                }
            }
        }
        "/mode" => {
            if rest.is_empty() {
                SlashOutcome::message(format!(
                    "mode: {} — {}",
                    agent.mode().as_str(),
                    agent.mode().description()
                ))
            } else {
                match Mode::parse(rest) {
                    Some(m) => {
                        agent.set_mode(m);
                        SlashOutcome::message(format!("mode: {} — {}", m.as_str(), m.description()))
                    }
                    None => SlashOutcome::message(
                        "error: unknown mode (use plan, ask, auto-edit or full-auto)",
                    ),
                }
            }
        }
        "/plan" => {
            agent.set_mode(Mode::Plan);
            SlashOutcome::message("mode: plan (read-only)")
        }
        "/clear" => {
            agent.clear_messages();
            SlashOutcome::message("conversation cleared")
        }
        "/compact" => match agent.compact_context().await {
            Ok(()) => SlashOutcome::message("context compacted"),
            Err(e) => SlashOutcome::message(format!("error: {e}")),
        },
        "/resume" => {
            let id = if rest.is_empty() { None } else { Some(rest) };
            match agent.resume_session(id) {
                Ok(id) => SlashOutcome::message(format!("resumed session {id}")),
                Err(e) => SlashOutcome::message(format!("error: {e}")),
            }
        }
        "/sessions" => SlashOutcome::message(sessions_list(agent)),
        "/undo" => SlashOutcome::message(tool_msg(agent, "undo", json!({})).await),
        "/diff" => SlashOutcome::message(tool_msg(agent, "git_diff", json!({})).await),
        "/cost" => SlashOutcome::message(format!(
            "turns {} · ${:.4} · {}/{} tokens · context {}%",
            agent.budget.turns,
            agent.budget.cost_usd,
            agent.budget.input_tokens,
            agent.budget.output_tokens,
            agent.context_pct()
        )),
        "/init" => match agent.init_project_file() {
            Ok((path, true)) => SlashOutcome::message(format!("created {}", path.display())),
            Ok((path, false)) => {
                SlashOutcome::message(format!("{} already exists", path.display()))
            }
            Err(e) => SlashOutcome::message(format!("error: {e}")),
        },
        "/skills" => {
            let reg = &agent.skills;
            if reg.is_empty() {
                SlashOutcome::message("no skills available")
            } else {
                SlashOutcome::message(
                    reg.list()
                        .iter()
                        .map(|s| {
                            format!("- {:<16} [{}] {}", s.name, s.source.as_str(), s.description)
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            }
        }
        "/skill" => {
            if rest.is_empty() {
                SlashOutcome::message("usage: /skill <name>")
            } else {
                SlashOutcome::message(
                    agent
                        .skills
                        .render(rest)
                        .unwrap_or_else(|| format!("unknown skill `{rest}` (try /skills)")),
                )
            }
        }
        "/commands" => SlashOutcome::message(commands_list(agent)),
        "/mcp" => {
            let m = agent.mcp.lock().await;
            let mut msg = format!(
                "MCP: {} server(s), {} tool(s)",
                m.server_count(),
                m.tool_count()
            );
            if !m.warnings.is_empty() {
                msg.push_str(&format!("\nwarnings:\n{}", m.warnings.join("\n")));
            }
            SlashOutcome::message(msg)
        }
        "/loop" | "/goal" | "/fix" | "/review-loop" => {
            SlashOutcome::message(run_loop_command(agent, trimmed).await)
        }
        other => {
            let name = other.trim_start_matches('/');
            if let Some(expanded) = agent.commands.expand(name, rest) {
                SlashOutcome::Prompt(expanded)
            } else {
                SlashOutcome::message(format!(
                    "unknown command `{other}`. Type /help for the command list."
                ))
            }
        }
    };
    Some(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::Arc;
    use taskcode_core::config::Config;
    use taskcode_llm::mock::MockProvider;

    fn temp_project(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("taskcode-slash-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn custom_command_expands_to_prompt() {
        let root = temp_project("custom");
        let dir = root.join(".taskcode").join("commands");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("review.md"),
            "---\ndescription: Review code\n---\n\nReview $ARGUMENTS carefully.\n",
        )
        .unwrap();
        let mut cfg = Config::default();
        cfg.provider.kind = "mock".into();
        cfg.provider.model = "mock-model".into();
        let provider = Arc::new(MockProvider::new("mock-model"));
        let mut agent = Agent::with_provider(cfg, &root, provider).unwrap();

        let outcome = dispatch(&mut agent, "/review src/lib.rs").await.unwrap();
        assert_eq!(
            outcome,
            SlashOutcome::Prompt("Review src/lib.rs carefully.".into())
        );

        match dispatch(&mut agent, "/commands").await.unwrap() {
            SlashOutcome::Message(message) => assert!(message.contains("/review")),
            other => panic!("unexpected outcome: {other:?}"),
        }
        match dispatch(&mut agent, "/nope").await.unwrap() {
            SlashOutcome::Message(message) => assert!(message.contains("unknown command")),
            other => panic!("unexpected outcome: {other:?}"),
        }
        let _ = fs::remove_dir_all(&root);
    }
}
