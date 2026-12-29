use crate::slash::{self, SlashOutcome};
use anyhow::Result;
use crossterm::event::{DisableMouseCapture, EnableMouseCapture, MouseEventKind};
use crossterm::execute;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use taskcode_core::agent::{Agent, AgentError, AgentEvent};
use taskcode_core::config::Config;
use taskcode_tui::{map_key, App, EntryKind, StatusInfo, ThemeKind, UiAction};
use tokio::sync::mpsc;

enum WorkerCmd {
    Prompt(String),
    Slash(String),
    Quit,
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

fn handle_command(app: &mut App, cmd_tx: &mpsc::UnboundedSender<WorkerCmd>, text: String) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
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

pub async fn run(
    config: Config,
    root: PathBuf,
    initial: Option<String>,
    resume: Option<String>,
) -> Result<i32> {
    let mut agent = Agent::new(config.clone(), &root).await?;
    let mut startup_notes = Vec::new();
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
                                let _ = cmd_tx.send(WorkerCmd::Prompt(text));
                            }
                            UiAction::Command(cmd) => handle_command(&mut app, &cmd_tx, cmd),
                            UiAction::Cancel => {
                                if let Ok(guard) = cancel.lock() { guard.cancel(); }
                                app.set_note("cancelling");
                            }
                            UiAction::Quit => app.should_quit = true,
                            UiAction::ThemeChanged(t) => app.toast(format!("theme: {}", t.name()), false),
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
