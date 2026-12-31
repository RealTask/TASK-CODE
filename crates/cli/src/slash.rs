use serde_json::json;
use taskcode_core::agent::Agent;
use taskcode_core::config::{resolve_api_key, save_api_key, save_provider, ConfigScope};
use taskcode_core::loops::{parse_loop_command, LoopCommand};
use taskcode_core::session::Session;
use taskcode_safety::Mode;

/// Built-in commands with descriptions and argument hints, used by the TUI
/// completion popup and command palette.
pub const BUILTIN_COMMANDS: &[(&str, &str, &str)] = &[
    ("help", "show all commands and shortcuts", ""),
    (
        "provider",
        "manage providers, keys and OpenAI-compatible endpoints",
        "[list|use|add|test]",
    ),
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
    ("export", "export the conversation to Markdown", "[path]"),
    ("init", "create TASKCODE.md project rules", ""),
    ("skills", "list available skills", ""),
    (
        "skill",
        "load a skill or create one with `new <name>`",
        "<name>",
    ),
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
  /provider             open the provider menu (list, add, test, switch)
  /provider use <name>  switch provider
  /provider add <name> <base-url> <model> [api-key]
                        add an OpenAI-compatible provider and activate it
  /provider test [name] test connectivity for a provider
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
  /export [path]        export the conversation to a Markdown file
  /init                 create TASKCODE.md project rules
  /skills               list skills
  /skill <name>         load and show a skill
  /skill new <name>     create a project skill in .taskcode/skills/<name>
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

Keys: ⏎ send · ⇧⏎ newline · Tab autocomplete · @ files · ! bash · Ctrl+P palette · ? help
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

async fn provider_command(agent: &mut Agent, rest: &str) -> String {
    let parts: Vec<&str> = rest.split_whitespace().collect();
    match parts.first().copied() {
        None | Some("list") => crate::provider::list_text(&agent.config),
        Some("use") => {
            let Some(name) = parts.get(1).copied() else {
                return "usage: /provider use <name> [model]".into();
            };
            let target = name.trim().to_ascii_lowercase();
            let canonical = taskcode_llm::preset(&target)
                .map(|p| p.kind.to_string())
                .unwrap_or_else(|| target.clone());
            let mut section = if let Some(profile) = agent.config.providers.get(&canonical) {
                profile.clone()
            } else if taskcode_llm::preset(&canonical).is_some() {
                if agent.config.provider.kind.eq_ignore_ascii_case(&canonical) {
                    agent.config.provider.clone()
                } else {
                    crate::provider::default_section(&canonical)
                }
            } else if agent.config.provider.kind.eq_ignore_ascii_case(&target) {
                agent.config.provider.clone()
            } else {
                return format!(
                    "unknown provider `{name}` (use /provider add {name} <base-url> <model>)"
                );
            };
            if let Some(model) = parts.get(2).copied() {
                section.model = model.to_string();
            }
            if let Err(e) = agent.set_provider_section(section.clone(), None) {
                return format!("error: {e}");
            }
            match save_provider(&agent.root, &section, true, ConfigScope::User) {
                Ok(path) => format!(
                    "provider: {}\nsaved to {}",
                    crate::provider::section_summary(&section),
                    path.display()
                ),
                Err(e) => format!("provider activated, but could not save config: {e}"),
            }
        }
        Some("add") => {
            let Some(name) = parts.get(1).copied() else {
                return "usage: /provider add <name> <base-url> <model> [api-key]".into();
            };
            let Some(base_url) = parts.get(2).copied() else {
                return "usage: /provider add <name> <base-url> <model> [api-key]".into();
            };
            let name = match crate::provider::validate_provider_name(name) {
                Ok(name) => name,
                Err(e) => return format!("error: {e}"),
            };
            if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
                return "error: base URL must start with http:// or https://".into();
            }
            let model = parts.get(3).copied().unwrap_or("taskcode-default");
            let api_key = parts.get(4).map(|key| key.to_string());
            let mut section = crate::provider::default_section(&name);
            section.base_url = Some(base_url.to_string());
            section.model = model.to_string();
            section.api_key_env = None;
            if let Some(key) = &api_key {
                if let Err(e) = save_api_key(&name, key) {
                    return format!("error: {e}");
                }
            }
            if let Err(e) = agent.set_provider_section(section.clone(), api_key.clone()) {
                return format!("error: {e}");
            }
            agent.config.providers.insert(name.clone(), section.clone());
            match save_provider(&agent.root, &section, true, ConfigScope::User) {
                Ok(path) => format!(
                    "provider: {}\nsaved to {}",
                    crate::provider::section_summary(&section),
                    path.display()
                ),
                Err(e) => format!("provider activated, but could not save config: {e}"),
            }
        }
        Some("test") => {
            let target = parts
                .get(1)
                .map(|s| s.to_string())
                .unwrap_or_else(|| agent.config.provider.kind.clone());
            let canonical = taskcode_llm::preset(&target)
                .map(|p| p.kind.to_string())
                .unwrap_or_else(|| target.to_ascii_lowercase());
            let section = if agent.config.provider.kind.eq_ignore_ascii_case(&target)
                || agent.config.provider.kind.eq_ignore_ascii_case(&canonical)
            {
                agent.config.provider.clone()
            } else if let Some(profile) = agent.config.providers.get(&canonical) {
                profile.clone()
            } else if taskcode_llm::preset(&canonical).is_some() {
                crate::provider::default_section(&canonical)
            } else {
                return format!("unknown provider `{target}`");
            };
            let env_name = section.api_key_env_name();
            let cfg = taskcode_llm::ProviderConfig {
                kind: section.kind.clone(),
                model: section.model.clone(),
                base_url: section.base_url.clone(),
                api_key: resolve_api_key(&section.kind, &env_name),
            };
            match taskcode_llm::test_connection(&cfg).await {
                Ok(message) => format!("{}: {message}", section.kind),
                Err(e) => format!("{}: connection failed — {e}", section.kind),
            }
        }
        Some(other) => format!(
            "unknown /provider subcommand `{other}` (use list, use <name>, add <name> <base-url> <model> [api-key], test [name])"
        ),
    }
}

/// Handle a slash command. Returns the outcome, or `None` if `input` is not a command.
/// Write the current conversation to a Markdown file and return a status line.
fn export_transcript(agent: &Agent, rest: &str) -> String {
    use std::path::PathBuf;
    let path: PathBuf = if rest.trim().is_empty() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        agent
            .root
            .join(".taskcode")
            .join("exports")
            .join(format!("session-{stamp}.md"))
    } else {
        let p = PathBuf::from(rest.trim());
        if p.is_absolute() {
            p
        } else {
            agent.root.join(p)
        }
    };
    if let Some(parent) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            return format!("error: cannot create {}: {e}", parent.display());
        }
    }
    let mut out = String::from("# TASK CODE transcript\n\n");
    for msg in &agent.messages {
        let text = msg.text();
        if text.trim().is_empty() {
            continue;
        }
        let role = match msg.role {
            taskcode_llm::Role::User => "User",
            taskcode_llm::Role::Assistant => "Assistant",
            taskcode_llm::Role::System => "System",
        };
        out.push_str(&format!("## {role}\n\n{text}\n\n"));
    }
    match std::fs::write(&path, out) {
        Ok(()) => format!(
            "exported {} message(s) to {}",
            agent.messages.len(),
            path.display()
        ),
        Err(e) => format!("error: cannot write {}: {e}", path.display()),
    }
}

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
        "/provider" => SlashOutcome::message(provider_command(agent, rest).await),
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
        "/export" => SlashOutcome::message(export_transcript(agent, rest)),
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
                SlashOutcome::message("usage: /skill <name> | /skill new <name>")
            } else if let Some(name) = rest.strip_prefix("new ") {
                match taskcode_skills::SkillRegistry::create_project_skill(&agent.root, name) {
                    Ok(path) => SlashOutcome::message(format!(
                        "created {} — edit it, then reload the session or run /skill {}",
                        path.display(),
                        name.trim()
                    )),
                    Err(e) => SlashOutcome::message(format!("error: {e}")),
                }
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

    #[tokio::test]
    async fn provider_command_lists_and_tests_mock() {
        let root = temp_project("provider");
        let mut cfg = Config::default();
        cfg.provider.kind = "mock".into();
        cfg.provider.model = "mock-model".into();
        let provider = Arc::new(MockProvider::new("mock-model"));
        let mut agent = Agent::with_provider(cfg, &root, provider).unwrap();

        match dispatch(&mut agent, "/provider").await.unwrap() {
            SlashOutcome::Message(message) => {
                assert!(message.contains("active: mock"));
                assert!(message.contains("anthropic"));
                assert!(message.contains("OpenAI-compatible"));
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        match dispatch(&mut agent, "/provider test").await.unwrap() {
            SlashOutcome::Message(message) => {
                assert!(message.contains("mock provider is ready"), "got: {message}")
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
        match dispatch(&mut agent, "/provider add").await.unwrap() {
            SlashOutcome::Message(message) => assert!(message.contains("usage")),
            other => panic!("unexpected outcome: {other:?}"),
        }
        match dispatch(&mut agent, "/provider bogus").await.unwrap() {
            SlashOutcome::Message(message) => assert!(message.contains("unknown /provider")),
            other => panic!("unexpected outcome: {other:?}"),
        }
        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod export_tests {
    use super::*;
    use std::sync::Arc;
    use taskcode_core::config::Config;
    use taskcode_llm::mock::MockProvider;

    #[tokio::test]
    async fn export_writes_markdown_transcript() {
        let root = std::env::temp_dir().join(format!("taskcode-export-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let mut cfg = Config::default();
        cfg.provider.kind = "mock".into();
        cfg.provider.model = "mock-model".into();
        let provider = Arc::new(MockProvider::new("mock-model"));
        let mut agent = Agent::with_provider(cfg, &root, provider).unwrap();
        agent
            .messages
            .push(taskcode_llm::Message::user_text("hello export"));

        let outcome = dispatch(&mut agent, "/export notes.md").await.unwrap();
        match outcome {
            SlashOutcome::Message(msg) => assert!(msg.contains("exported")),
            other => panic!("unexpected outcome: {other:?}"),
        }
        let text = std::fs::read_to_string(root.join("notes.md")).unwrap();
        assert!(text.contains("# TASK CODE transcript"));
        assert!(text.contains("hello export"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
