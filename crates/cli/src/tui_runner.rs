use crate::slash::{self, SlashOutcome};
use anyhow::Result;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use taskcode_core::agent::{Agent, AgentError, AgentEvent};
use taskcode_core::config::Config;
use taskcode_tui::{map_key, App, EntryKind, StatusInfo, ThemeKind, UiAction};
use tokio::sync::mpsc;

enum WorkerCmd {
    Prompt(String),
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
                if text.trim_start().starts_with('/') {
                    match slash::dispatch(&mut agent, &text).await {
                        Some(SlashOutcome::Message(msg)) => {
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
                    continue;
                }
                let result = agent.run_prompt(&text).await;
                if let Err(AgentError::Cancelled) = result {
                    agent.reset_cancel();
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

fn handle_submit(app: &mut App, cmd_tx: &mpsc::UnboundedSender<WorkerCmd>, text: String) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    if trimmed == "/help" {
        app.push_entry(EntryKind::Info, slash::HELP);
        return;
    }
    if trimmed == "/theme" || trimmed.starts_with("/theme ") {
        let arg = trimmed.strip_prefix("/theme").unwrap_or("").trim();
        if arg.is_empty() {
            let next = app.theme.next();
            app.theme = next;
            app.push_entry(EntryKind::Info, format!("theme: {}", next.name()));
        } else {
            match ThemeKind::parse(arg) {
                Some(t) => {
                    app.theme = t;
                    app.push_entry(EntryKind::Info, format!("theme: {}", t.name()));
                }
                None => app.push_entry(EntryKind::Error, "unknown theme (use dark, light or neon)"),
            }
        }
        return;
    }
    if trimmed == "/exit" || trimmed == "/quit" {
        app.should_quit = true;
        return;
    }
    if app.busy {
        app.push_entry(EntryKind::Info, "agent is busy — press Esc to cancel first");
        return;
    }
    app.push_entry(EntryKind::User, trimmed.to_string());
    app.busy = true;
    app.set_note("");
    let _ = cmd_tx.send(WorkerCmd::Prompt(trimmed.to_string()));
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
        match crossterm::event::poll(Duration::from_millis(80)) {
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

    if let Some(prompt) = initial {
        if !prompt.trim().is_empty() && !prompt.trim_start().starts_with('/') {
            app.push_entry(EntryKind::User, prompt.trim().to_string());
            app.busy = true;
            let _ = cmd_tx.send(WorkerCmd::Prompt(prompt.trim().to_string()));
        }
    }

    let mut terminal = ratatui::init();
    let mut ticker = tokio::time::interval(Duration::from_millis(33));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_tick = Instant::now();
    let mut dirty = true;
    let mut result: Result<()> = Ok(());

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
                            UiAction::Submit(text) => handle_submit(&mut app, &cmd_tx, text),
                            UiAction::Cancel => {
                                if let Ok(guard) = cancel.lock() { guard.cancel(); }
                                app.set_note("cancelling");
                            }
                            UiAction::Quit => app.should_quit = true,
                            UiAction::ThemeChanged(t) => app.push_entry(EntryKind::Info, format!("theme: {}", t.name())),
                            UiAction::None => {}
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
    ratatui::restore();
    result?;
    Ok(0)
}
