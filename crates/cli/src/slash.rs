use serde_json::json;
use taskcode_core::agent::Agent;
use taskcode_core::loops::{parse_loop_command, LoopCommand};
use taskcode_safety::Mode;

pub const HELP: &str = "\
Commands:
  /help                 show this help
  /model [name]         show or switch the model
  /mode [name]          show or set the mode (plan, ask, auto-edit, full-auto)
  /plan                 switch to read-only plan mode
  /clear                clear the conversation
  /compact              summarize older context now
  /resume [id]          resume the latest or a specific session
  /undo                 restore the files from the last edit checkpoint
  /diff                 show git diff of the working tree
  /cost                 show turns, tokens, cost and context usage
  /init                 create TASKCODE.md project rules
  /skills               list skills
  /skill <name>         load and show a skill
  /mcp                  show MCP servers and tools
  /theme [name]         show or switch theme (dark, light, neon)
  /loop <interval> <p>  repeat a prompt on a timer (e.g. /loop 5m check the build)
  /goal <p> --check \"<cmd>\"  work until the check command passes
  /fix                  run tests and fix failures until green
  /review-loop          subagent reviews changes, you fix, up to 3 rounds
  /exit                 quit

Keys: Enter send · Alt+Enter newline · Esc cancel · PgUp/PgDn scroll · Ctrl+T theme · Ctrl+C quit";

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

/// Handle a slash command. Returns the message to show, or `None` if `input` is not a command.
pub async fn dispatch(agent: &mut Agent, input: &str) -> Option<String> {
    let trimmed = input.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    let (cmd, rest) = match trimmed.split_once(char::is_whitespace) {
        Some((c, r)) => (c, r.trim()),
        None => (trimmed, ""),
    };
    let msg = match cmd {
        "/help" => HELP.to_string(),
        "/model" => {
            if rest.is_empty() {
                format!("model: {} ({})", agent.model(), agent.config.provider.kind)
            } else {
                match agent.set_model(rest) {
                    Ok(()) => format!("model: {rest}"),
                    Err(e) => format!("error: {e}"),
                }
            }
        }
        "/mode" => {
            if rest.is_empty() {
                format!(
                    "mode: {} — {}",
                    agent.mode().as_str(),
                    agent.mode().description()
                )
            } else {
                match Mode::parse(rest) {
                    Some(m) => {
                        agent.set_mode(m);
                        format!("mode: {} — {}", m.as_str(), m.description())
                    }
                    None => "error: unknown mode (use plan, ask, auto-edit or full-auto)".into(),
                }
            }
        }
        "/plan" => {
            agent.set_mode(Mode::Plan);
            "mode: plan (read-only)".into()
        }
        "/clear" => {
            agent.clear_messages();
            "conversation cleared".into()
        }
        "/compact" => match agent.compact_context().await {
            Ok(()) => "context compacted".into(),
            Err(e) => format!("error: {e}"),
        },
        "/resume" => {
            let id = if rest.is_empty() { None } else { Some(rest) };
            match agent.resume_session(id) {
                Ok(id) => format!("resumed session {id}"),
                Err(e) => format!("error: {e}"),
            }
        }
        "/undo" => tool_msg(agent, "undo", json!({})).await,
        "/diff" => tool_msg(agent, "git_diff", json!({})).await,
        "/cost" => format!(
            "turns {} · ${:.4} · {}/{} tokens · context {}%",
            agent.budget.turns,
            agent.budget.cost_usd,
            agent.budget.input_tokens,
            agent.budget.output_tokens,
            agent.context_pct()
        ),
        "/init" => match agent.init_project_file() {
            Ok((path, true)) => format!("created {}", path.display()),
            Ok((path, false)) => format!("{} already exists", path.display()),
            Err(e) => format!("error: {e}"),
        },
        "/skills" => {
            let reg = &agent.skills;
            if reg.is_empty() {
                "no skills available".into()
            } else {
                reg.list()
                    .iter()
                    .map(|s| format!("- {:<16} [{}] {}", s.name, s.source.as_str(), s.description))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        }
        "/skill" => {
            if rest.is_empty() {
                "usage: /skill <name>".into()
            } else {
                agent
                    .skills
                    .render(rest)
                    .unwrap_or_else(|| format!("unknown skill `{rest}` (try /skills)"))
            }
        }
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
            msg
        }
        "/loop" | "/goal" | "/fix" | "/review-loop" => run_loop_command(agent, trimmed).await,
        other => format!("unknown command `{other}`. Type /help for the command list."),
    };
    Some(msg)
}
