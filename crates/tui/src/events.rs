use crate::app::{App, EntryKind};
use crate::theme::ThemeKind;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use taskcode_core::agent::{AgentEvent, ApprovalDecision};

#[derive(Debug)]
pub enum Event {
    Key(KeyEvent),
    Resize,
    Tick,
    Agent(AgentEvent),
}

#[derive(Debug, PartialEq, Eq)]
pub enum UiAction {
    None,
    Submit(String),
    Cancel,
    Quit,
    ThemeChanged(ThemeKind),
}

/// Map a key press to app state changes and an optional high-level action.
pub fn map_key(app: &mut App, key: KeyEvent) -> UiAction {
    if app.boot_active() {
        app.anim.skip_boot();
        return UiAction::None;
    }

    if app.approval.is_some() {
        match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') => app.resolve_approval(ApprovalDecision::Yes),
            KeyCode::Char('a') | KeyCode::Char('A') => {
                app.resolve_approval(ApprovalDecision::Always)
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                app.resolve_approval(ApprovalDecision::No)
            }
            _ => {}
        }
        return UiAction::None;
    }

    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);

    if app.question.is_some() {
        match key.code {
            KeyCode::Enter if !alt => {
                let answer = if app.input.trim().is_empty() {
                    None
                } else {
                    Some(app.input.trim().to_string())
                };
                app.input.clear();
                app.cursor = 0;
                app.answer_question(answer);
            }
            KeyCode::Esc => {
                app.input.clear();
                app.cursor = 0;
                app.answer_question(None);
            }
            other => apply_edit_key(app, other, ctrl, alt),
        }
        return UiAction::None;
    }

    if ctrl && matches!(key.code, KeyCode::Char('c')) {
        return UiAction::Quit;
    }
    if ctrl && matches!(key.code, KeyCode::Char('d')) && app.input.is_empty() {
        return UiAction::Quit;
    }
    if ctrl && matches!(key.code, KeyCode::Char('t')) {
        let next = app.theme.next();
        app.theme = next;
        return UiAction::ThemeChanged(next);
    }
    match key.code {
        KeyCode::Esc => {
            if app.busy {
                return UiAction::Cancel;
            }
            app.input.clear();
            app.cursor = 0;
            UiAction::None
        }
        KeyCode::Enter if !alt => {
            if let Some(text) = app.take_input() {
                if text == "/exit" || text == "/quit" {
                    return UiAction::Quit;
                }
                return UiAction::Submit(text);
            }
            UiAction::None
        }
        KeyCode::PageUp => {
            app.scroll_up();
            UiAction::None
        }
        KeyCode::PageDown => {
            app.scroll_down();
            UiAction::None
        }
        KeyCode::Up if app.input.is_empty() || app.history_pos.is_some() => {
            app.history_prev();
            UiAction::None
        }
        KeyCode::Down if app.history_pos.is_some() => {
            app.history_next();
            UiAction::None
        }
        other => {
            apply_edit_key(app, other, ctrl, alt);
            UiAction::None
        }
    }
}

fn apply_edit_key(app: &mut App, code: KeyCode, ctrl: bool, alt: bool) {
    match code {
        KeyCode::Char('j') if ctrl => app.insert_char('\n'),
        KeyCode::Enter if alt || ctrl => app.insert_char('\n'),
        KeyCode::Char(c) if !ctrl && !alt => app.insert_char(c),
        KeyCode::Backspace => app.backspace(),
        KeyCode::Delete => app.delete(),
        KeyCode::Left => app.move_left(),
        KeyCode::Right => app.move_right(),
        KeyCode::Home => app.move_home(),
        KeyCode::End => app.move_end(),
        KeyCode::Up if !app.busy && app.input.is_empty() => app.history_prev(),
        KeyCode::Down if app.history_pos.is_some() => app.history_next(),
        _ => {}
    }
}

/// Render a short label for an entry kind.
pub fn entry_prefix(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::User => "› ",
        EntryKind::Assistant => "◆ ",
        EntryKind::Tool => "⚙ ",
        EntryKind::Info => "• ",
        EntryKind::Error => "✗ ",
    }
}
