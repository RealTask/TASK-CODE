use crate::slash::{self, SlashOutcome};
use anyhow::Result;
use crossterm::event::{DisableMouseCapture, EnableMouseCapture, MouseEventKind};
use crossterm::execute;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use taskcode_core::agent::{Agent, AgentError, AgentEvent};
use taskcode_core::config::{Config, ConfigScope, ProviderSection};
use taskcode_tui::{
    map_key, App, EntryKind, ProviderFormData, ProviderScreen, ProviderTestState, StatusInfo,
    ThemeKind, UiAction,
};
use tokio::sync::mpsc;

enum WorkerCmd {
    Prompt(String),
    Slash(String),
    /// Run a `!command` shell command directly (without a model turn).
    Shell(String),
    ApplyProvider {
        section: ProviderSection,
        api_key: Option<String>,
    },
    Quit,
}

/// Result of an asynchronous provider connection test.
struct ProviderTestOutcome {
    ok: bool,
    message: String,
}

async fn worker_loop(
    mut agent: Agent,
    mut rx: mpsc::UnboundedReceiver<WorkerCmd>,
    events: mpsc::UnboundedSender<AgentEvent>,
) {
    agent.attach_events(events, true);
    while let Some(cmd) = rx.recv().await {
        match cmd {
            WorkerCmd::Quit => break,
            WorkerCmd::Prompt(text) => {
                let result = agent.run_prompt(&text).await;
                if let Err(AgentError::Cancelled) = result {
                    agent.reset_cancel();
                }
            }
            WorkerCmd::Shell(command) => {
                let summary: String = command
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(70)
                    .collect();
                agent.emit(AgentEvent::ToolStarted {
                    name: "bash".into(),
                    summary,
                    file: None,
                });
                let (output, is_error) = match agent
                    .tools
                    .execute(
                        "bash",
                        serde_json::json!({ "command": command }),
                        &agent.ctx,
                    )
                    .await
                {
                    Ok(out) => (out.content, out.is_error),
                    Err(e) => (format!("error: {e}"), true),
                };
                agent.emit(AgentEvent::ToolFinished {
                    name: "bash".into(),
                    output,
                    is_error,
                });
                agent.emit(AgentEvent::Idle);
            }
            WorkerCmd::Slash(text) => {
                if text.trim() == "/clear" {
                    agent.clear_messages();
                    agent.emit(AgentEvent::Idle);
                    continue;
                }
                match slash::dispatch(&mut agent, &text).await {
                    Some(SlashOutcome::Message(msg)) => {
                        agent.emit(AgentEvent::Status {
                            model: agent.model().to_string(),
                            mode: agent.mode(),
                        });
                        agent.emit(AgentEvent::Info(msg));
                        agent.emit(AgentEvent::Idle);
                    }
                    Some(SlashOutcome::Prompt(prompt)) => {
                        let result = agent.run_prompt(&prompt).await;
                        if let Err(AgentError::Cancelled) = result {
                            agent.reset_cancel();
                        }
                    }
                    None => agent.emit(AgentEvent::Idle),
                }
            }
            WorkerCmd::ApplyProvider { section, api_key } => {
                match agent.set_provider_section(section.clone(), api_key) {
                    Ok(()) => {
                        agent.emit(AgentEvent::Info(format!(
                            "provider: {}",
                            crate::provider::section_summary(&section)
                        )));
                    }
                    Err(e) => agent.emit(AgentEvent::Error(format!("provider not applied: {e}"))),
                }
                agent.emit(AgentEvent::Idle);
            }
        }
    }
}

fn git_branch(root: &std::path::Path) -> Option<String> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let branch = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if branch.is_empty() {
        None
    } else {
        Some(branch)
    }
}

const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".taskcode",
    "dist",
    ".venv",
    "__pycache__",
    ".next",
];

/// Collect a bounded list of project-relative file paths for `@` completion.
fn collect_files(root: &Path) -> Vec<String> {
    fn walk(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<String>) {
        if depth > 4 || out.len() >= 200 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.starts_with('.') || SKIP_DIRS.contains(&name) {
                continue;
            }
            let rel = if prefix.is_empty() {
                name.to_string()
            } else {
                format!("{prefix}/{name}")
            };
            if path.is_dir() && !path.is_symlink() {
                walk(&path, &rel, depth + 1, out);
            } else if path.is_file() {
                out.push(rel);
            }
            if out.len() >= 200 {
                return;
            }
        }
    }
    let mut files = Vec::new();
    walk(root, "", 0, &mut files);
    files
}

fn spawn_provider_test(
    test_tx: &mpsc::UnboundedSender<ProviderTestOutcome>,
    cfg: taskcode_llm::ProviderConfig,
) {
    let test_tx = test_tx.clone();
    tokio::spawn(async move {
        let outcome = match taskcode_llm::test_connection(&cfg).await {
            Ok(message) => ProviderTestOutcome { ok: true, message },
            Err(e) => ProviderTestOutcome {
                ok: false,
                message: e.to_string(),
            },
        };
        let _ = test_tx.send(outcome);
    });
}

fn activate_section(
    app: &mut App,
    cmd_tx: &mpsc::UnboundedSender<WorkerCmd>,
    config: &mut Config,
    root: &Path,
    section: ProviderSection,
    api_key: Option<String>,
) {
    let env_name = section.api_key_env_name();
    if section.requires_api_key()
        && api_key.is_none()
        && taskcode_core::config::resolve_api_key(&section.kind, &env_name).is_none()
    {
        app.toast(
            format!(
                "missing API key for {} — set {} or add a key in /provider",
                section.kind, env_name
            ),
            true,
        );
        app.open_provider_manager(crate::provider::entries(config));
        if let Some(index) = app
            .provider_ui
            .entries
            .iter()
            .position(|e| e.kind == section.kind)
        {
            app.provider_ui.selected = index;
        }
        return;
    }
    match taskcode_core::config::save_provider(root, &section, true, ConfigScope::User) {
        Ok(path) => {
            config
                .providers
                .insert(section.kind.clone(), section.clone());
            config.provider = section.clone();
            app.refresh_provider_entries(crate::provider::entries(config), Some(&section.kind));
            app.toast(
                format!(
                    "{} · saved to {}",
                    crate::provider::section_summary(&section),
                    path.display()
                ),
                false,
            );
            let _ = cmd_tx.send(WorkerCmd::ApplyProvider { section, api_key });
        }
        Err(e) => app.toast(format!("could not save provider: {e:#}"), true),
    }
}

fn handle_provider_command(
    app: &mut App,
    cmd_tx: &mpsc::UnboundedSender<WorkerCmd>,
    config: &mut Config,
    root: &Path,
    test_tx: &mpsc::UnboundedSender<ProviderTestOutcome>,
    rest: &str,
) {
    let parts: Vec<&str> = rest.split_whitespace().collect();
    match parts.first().copied() {
        None | Some("list") => {
            app.open_provider_manager(crate::provider::entries(config));
        }
        Some("use") => {
            let Some(name) = parts.get(1).copied() else {
                app.toast("usage: /provider use <name> [model]", true);
                return;
            };
            let target = name.trim().to_ascii_lowercase();
            let canonical = taskcode_llm::preset(&target)
                .map(|p| p.kind.to_string())
                .unwrap_or_else(|| target.clone());
            let mut section = if let Some(profile) = config.providers.get(&canonical) {
                profile.clone()
            } else if taskcode_llm::preset(&canonical).is_some() {
                if config.provider.kind.eq_ignore_ascii_case(&canonical) {
                    config.provider.clone()
                } else {
                    crate::provider::default_section(&canonical)
                }
            } else if config.provider.kind.eq_ignore_ascii_case(&target) {
                config.provider.clone()
            } else {
                app.toast(
                    format!("unknown provider `{name}` — add it with /provider add"),
                    true,
                );
                return;
            };
            if let Some(model) = parts.get(2).copied() {
                section.model = model.to_string();
            }
            activate_section(app, cmd_tx, config, root, section, None);
        }
        Some("add") => {
            let (Some(name), Some(base_url)) = (parts.get(1).copied(), parts.get(2).copied())
            else {
                app.toast(
                    "usage: /provider add <name> <base-url> <model> [api-key]",
                    true,
                );
                return;
            };
            let name = match crate::provider::validate_provider_name(name) {
                Ok(name) => name,
                Err(e) => {
                    app.toast(format!("{e:#}"), true);
                    return;
                }
            };
            if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
                app.toast("base URL must start with http:// or https://", true);
                return;
            }
            let model = parts.get(3).copied().unwrap_or("taskcode-default");
            let api_key = parts.get(4).map(|key| key.to_string());
            if let Some(key) = &api_key {
                if let Err(e) = taskcode_core::config::save_api_key(&name, key) {
                    app.toast(format!("could not save API key: {e:#}"), true);
                    return;
                }
            }
            let mut section = crate::provider::default_section(&name);
            section.base_url = Some(base_url.to_string());
            section.model = model.to_string();
            section.api_key_env = None;
            activate_section(app, cmd_tx, config, root, section, api_key);
        }
        Some("test") => {
            let entries = crate::provider::entries(config);
            let target = parts.get(1).map(|s| s.to_ascii_lowercase());
            let entry = match target {
                Some(kind) => {
                    let canonical = taskcode_llm::preset(&kind)
                        .map(|p| p.kind.to_string())
                        .unwrap_or_else(|| kind.clone());
                    entries
                        .into_iter()
                        .find(|e| e.kind == kind || e.kind == canonical)
                }
                None => entries.into_iter().find(|e| e.active),
            };
            let Some(entry) = entry else {
                app.toast("no provider to test", true);
                return;
            };
            let data = ProviderFormData::from_entry(&entry);
            let cfg = crate::provider::provider_config_for_form(&data, config);
            app.provider_ui.test = Some(ProviderTestState::Running);
            app.toast(format!("testing {} …", entry.kind), false);
            spawn_provider_test(test_tx, cfg);
        }
        Some(other) => app.toast(format!("unknown /provider subcommand `{other}`"), true),
    }
}

fn handle_command(
    app: &mut App,
    cmd_tx: &mpsc::UnboundedSender<WorkerCmd>,
    config: &mut Config,
    root: &Path,
    test_tx: &mpsc::UnboundedSender<ProviderTestOutcome>,
    text: String,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    if trimmed == "/provider" || trimmed.starts_with("/provider ") {
        let rest = trimmed.strip_prefix("/provider").unwrap_or("").trim();
        handle_provider_command(app, cmd_tx, config, root, test_tx, rest);
        return;
    }
    if trimmed == "/help" {
        app.push_entry(EntryKind::Info, slash::HELP);
        app.scroll_to_bottom();
        return;
    }
    if trimmed == "/todos" {
        app.toggle_todos();
        app.toast(
            if app.show_todos {
                "todos sidebar shown"
            } else {
                "todos sidebar hidden"
            },
            false,
        );
        return;
    }
    if trimmed == "/theme" || trimmed.starts_with("/theme ") {
        let arg = trimmed.strip_prefix("/theme").unwrap_or("").trim();
        if arg.is_empty() {
            let next = app.theme.next();
            app.theme = next;
            app.toast(format!("theme: {}", next.name()), false);
        } else {
            match ThemeKind::parse(arg) {
                Some(t) => {
                    app.theme = t;
                    app.toast(format!("theme: {}", t.name()), false);
                }
                None => app.toast("unknown theme (dark, light, warm, neon, mono)", true),
            }
        }
        return;
    }
    if trimmed == "/exit" || trimmed == "/quit" {
        app.should_quit = true;
        return;
    }
    if trimmed == "/clear" {
        app.clear_transcript();
        let _ = cmd_tx.send(WorkerCmd::Slash("/clear".into()));
        app.toast("conversation cleared", false);
        return;
    }
    app.set_busy(true);
    app.set_note("");
    let _ = cmd_tx.send(WorkerCmd::Slash(trimmed.to_string()));
}

/// Parse a `!command` composer input into the shell command to run.
fn shell_command(text: &str) -> Option<&str> {
    let rest = text.trim().strip_prefix('!')?.trim();
    if rest.is_empty() {
        None
    } else {
        Some(rest)
    }
}

pub async fn run(
    config: Config,
    root: PathBuf,
    initial: Option<String>,
    resume: Option<String>,
) -> Result<i32> {
    let mut startup_notes = Vec::new();
    let mut agent = match Agent::new(config.clone(), &root).await {
        Ok(agent) => agent,
        Err(e) => {
            // Keep the UI usable even when no provider is configured yet: the
            // placeholder provider fails on send, and /provider can fix it live.
            let reason = e.to_string();
            let model = if config.provider.model.trim().is_empty() {
                "unconfigured".to_string()
            } else {
                config.provider.model.clone()
            };
            let provider = std::sync::Arc::new(taskcode_llm::UnconfiguredProvider::new(
                model,
                reason.clone(),
            ));
            startup_notes.push(format!(
                "provider not configured: {reason} — type /provider to choose one"
            ));
            Agent::with_provider(config.clone(), &root, provider)?
        }
    };
    let mut ui_config = config.clone();
    if let Some(id) = &resume {
        let id_opt = if id.is_empty() {
            None
        } else {
            Some(id.as_str())
        };
        match agent.resume_session(id_opt) {
            Ok(resumed) => startup_notes.push(format!(
                "resumed session {resumed} ({} messages)",
                agent.messages.len()
            )),
            Err(e) => startup_notes.push(format!("could not resume session: {e}")),
        }
    }
    let status = StatusInfo {
        model: agent.model().to_string(),
        mode: agent.mode(),
        context_pct: agent.context_pct(),
        input_tokens: agent.budget.input_tokens,
        output_tokens: agent.budget.output_tokens,
        cost_usd: agent.budget.cost_usd,
        branch: git_branch(&root),
    };
    let theme = ThemeKind::parse(&config.ui.theme).unwrap_or(ThemeKind::Dark);
    let mut app = App::new(theme, config.ui.anim, status);
    app.show_hints = config.ui.hints;
    app.set_commands(slash::command_items(&agent));
    app.set_files(collect_files(&root));
    for msg in &agent.messages {
        let text = msg.text();
        if text.trim().is_empty() {
            continue;
        }
        match msg.role {
            taskcode_llm::Role::User => app.push_entry(EntryKind::User, text),
            taskcode_llm::Role::Assistant => app.push_entry(EntryKind::Assistant, text),
            taskcode_llm::Role::System => {}
        }
    }
    for note in startup_notes {
        app.push_entry(EntryKind::Info, note);
    }
    if agent
        .mcp
        .try_lock()
        .map(|m| m.server_count() > 0 || !m.warnings.is_empty())
        .unwrap_or(false)
    {
        if let Ok(m) = agent.mcp.try_lock() {
            for w in &m.warnings {
                app.push_entry(EntryKind::Info, w.clone());
            }
        }
    }

    let cancel = agent.cancel_handle();
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel();
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (test_tx, mut test_rx) = mpsc::unbounded_channel::<ProviderTestOutcome>();
    let worker = tokio::spawn(worker_loop(agent, cmd_rx, ev_tx));

    let (key_tx, mut key_rx) = mpsc::unbounded_channel();
    std::thread::spawn(move || loop {
        match crossterm::event::poll(Duration::from_millis(60)) {
            Ok(true) => match crossterm::event::read() {
                Ok(ev) => {
                    if key_tx.send(ev).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            },
            Ok(false) => {}
            Err(_) => break,
        }
    });

    let mut terminal = ratatui::init();
    if config.ui.mouse {
        let _ = execute!(io::stdout(), EnableMouseCapture);
    }
    let mut ticker = tokio::time::interval(Duration::from_millis(33));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_tick = Instant::now();
    let mut dirty = true;
    let mut result: Result<()> = Ok(());

    if let Some(prompt) = initial {
        if !prompt.trim().is_empty() && !prompt.trim_start().starts_with('/') {
            app.anim.skip_boot();
            app.push_entry(EntryKind::User, prompt.trim().to_string());
            app.set_busy(true);
            let _ = cmd_tx.send(WorkerCmd::Prompt(prompt.trim().to_string()));
        }
    }

    loop {
        if dirty {
            if let Err(e) = terminal.draw(|frame| taskcode_tui::draw(frame, &app)) {
                result = Err(e.into());
                break;
            }
            dirty = false;
        }
        tokio::select! {
            maybe_key = key_rx.recv() => {
                let Some(event) = maybe_key else { break };
                match event {
                    crossterm::event::Event::Key(key) if key.kind == crossterm::event::KeyEventKind::Press => {
                        match map_key(&mut app, key) {
                            UiAction::Submit(text) => {
                                app.push_entry(EntryKind::User, text.clone());
                                app.set_busy(true);
                                app.set_note("");
                                app.toast_ack();
                                let cmd = if let Some(shell) = shell_command(&text) {
                                    WorkerCmd::Shell(shell.to_string())
                                } else {
                                    WorkerCmd::Prompt(text)
                                };
                                let _ = cmd_tx.send(cmd);
                            }
                            UiAction::Command(cmd) => handle_command(
                                &mut app,
                                &cmd_tx,
                                &mut ui_config,
                                &root,
                                &test_tx,
                                cmd,
                            ),
                            UiAction::Cancel => {
                                if let Ok(guard) = cancel.lock() { guard.cancel(); }
                                app.set_note("cancelling");
                            }
                            UiAction::Quit => app.should_quit = true,
                            UiAction::ThemeChanged(t) => app.toast(format!("theme: {}", t.name()), false),
                            UiAction::ProviderSave(data) => {
                                match crate::provider::apply_form(
                                    &root,
                                    &mut ui_config,
                                    &data,
                                    ConfigScope::User,
                                ) {
                                    Ok((section, explicit_key, path)) => {
                                        app.refresh_provider_entries(
                                            crate::provider::entries(&ui_config),
                                            Some(&section.kind),
                                        );
                                        app.provider_ui.screen = ProviderScreen::List;
                                        app.provider_ui.form = None;
                                        app.provider_ui.test = None;
                                        app.provider_ui.selected = app
                                            .provider_ui
                                            .entries
                                            .iter()
                                            .position(|e| e.kind == section.kind)
                                            .unwrap_or(0);
                                        app.toast(
                                            format!(
                                                "saved & activated {} · {} → {}",
                                                section.kind,
                                                section.model,
                                                path.display()
                                            ),
                                            false,
                                        );
                                        let _ = cmd_tx.send(WorkerCmd::ApplyProvider {
                                            section,
                                            api_key: explicit_key,
                                        });
                                    }
                                    Err(e) => app
                                        .provider_ui
                                        .set_form_error(format!("{e:#}")),
                                }
                            }
                            UiAction::ProviderTest(data) => {
                                let cfg = crate::provider::provider_config_for_form(
                                    &data,
                                    &ui_config,
                                );
                                app.provider_ui.set_form_test(ProviderTestState::Running);
                                spawn_provider_test(&test_tx, cfg);
                            }
                            UiAction::None => {}
                        }
                        dirty = true;
                    }
                    crossterm::event::Event::Mouse(mouse) if config.ui.mouse => {
                        match mouse.kind {
                            MouseEventKind::ScrollUp => app.scroll_up(),
                            MouseEventKind::ScrollDown => app.scroll_down(),
                            _ => {}
                        }
                        dirty = true;
                    }
                    crossterm::event::Event::Resize(_, _) => dirty = true,
                    _ => {}
                }
            }
            maybe_ev = ev_rx.recv() => {
                match maybe_ev {
                    Some(ev) => {
                        app.on_agent_event(ev);
                        dirty = true;
                    }
                    None => break,
                }
            }
            maybe_test = test_rx.recv() => {
                if let Some(outcome) = maybe_test {
                    let state = if outcome.ok {
                        ProviderTestState::Passed(outcome.message.clone())
                    } else {
                        ProviderTestState::Failed(outcome.message.clone())
                    };
                    app.provider_ui.set_form_test(state);
                    app.toast(
                        format!("provider test: {}", outcome.message),
                        !outcome.ok,
                    );
                    dirty = true;
                }
            }
            _ = ticker.tick() => {
                let dt = last_tick.elapsed().as_millis() as u64;
                last_tick = Instant::now();
                if app.tick(dt) { dirty = true; }
            }
        }
        if app.should_quit {
            break;
        }
    }

    let _ = cmd_tx.send(WorkerCmd::Quit);
    worker.abort();
    if config.ui.mouse {
        let _ = execute!(io::stdout(), DisableMouseCapture);
    }
    ratatui::restore();
    result?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::shell_command;

    #[test]
    fn bang_prefix_runs_shell_command() {
        assert_eq!(shell_command("! ls -la"), Some("ls -la"));
        assert_eq!(shell_command("  !echo hi  "), Some("echo hi"));
        assert_eq!(shell_command("!   "), None);
        assert_eq!(shell_command("hello"), None);
    }
}
