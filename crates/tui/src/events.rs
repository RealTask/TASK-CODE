//! Keyboard mapping, overlays and inline completion interaction.

use crate::app::{App, CompletionKind, EntryKind, Overlay};
use crate::theme::ThemeKind;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use taskcode_core::agent::ApprovalDecision;

#[derive(Debug)]
pub enum Event {
    Key(KeyEvent),
    Resize,
    Tick,
    Agent(taskcode_core::agent::AgentEvent),
}

#[derive(Debug, PartialEq, Eq)]
pub enum UiAction {
    None,
    /// Submit a plain prompt to the agent.
    Submit(String),
    /// Handle a slash command (local UI commands or agent state changes).
    Command(String),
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

    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);

    if app.approval.is_some() {
        return map_approval_key(app, key.code);
    }
    if app.question.is_some() {
        return map_question_key(app, key.code, ctrl, alt);
    }
    if app.overlay != Overlay::None {
        return map_overlay_key(app, key.code, ctrl, shift);
    }

    // Completion popup takes precedence for navigation keys.
    if let Some(c) = &app.completion {
        match key.code {
            KeyCode::Tab | KeyCode::BackTab => {
                app.accept_completion();
                return UiAction::None;
            }
            KeyCode::Up => {
                app.cycle_completion(-1);
                return UiAction::None;
            }
            KeyCode::Down => {
                app.cycle_completion(1);
                return UiAction::None;
            }
            KeyCode::Esc => {
                app.dismiss_completion();
                return UiAction::None;
            }
            KeyCode::Enter if !alt && !ctrl => {
                let exact = c.kind == CompletionKind::Slash
                    && app.commands.iter().any(|item| item.name == c.query);
                if !exact {
                    app.accept_completion();
                    return UiAction::None;
                }
            }
            _ => {}
        }
    }

    if ctrl && matches!(key.code, KeyCode::Char('c')) {
        return if app.busy {
            UiAction::Cancel
        } else {
            UiAction::Quit
        };
    }
    if ctrl && matches!(key.code, KeyCode::Char('d')) && app.input.is_empty() {
        return UiAction::Quit;
    }
    if ctrl && matches!(key.code, KeyCode::Char('t')) {
        let next = app.theme.next();
        app.theme = next;
        return UiAction::ThemeChanged(next);
    }
    if ctrl && matches!(key.code, KeyCode::Char('p')) {
        app.open_palette();
        return UiAction::None;
    }
    if ctrl && matches!(key.code, KeyCode::Char('b')) {
        app.toggle_todos();
        return UiAction::None;
    }
    if ctrl && matches!(key.code, KeyCode::Char('l')) {
        return UiAction::Command("/clear".into());
    }
    if ctrl && matches!(key.code, KeyCode::Char('s')) {
        return UiAction::Command("/sessions".into());
    }
    if ctrl && matches!(key.code, KeyCode::Char('g')) {
        app.show_status = !app.show_status;
        return UiAction::None;
    }
    if ctrl && matches!(key.code, KeyCode::Char('o')) {
        if let Some(index) = app.last_tool_index() {
            app.open_tool_detail(index);
        }
        return UiAction::None;
    }

    match key.code {
        KeyCode::Esc => {
            if app.busy {
                return UiAction::Cancel;
            }
            app.dismiss_completion();
            app.input.clear();
            app.cursor = 0;
            UiAction::None
        }
        KeyCode::Char('?') if app.input.is_empty() && !ctrl && !alt => {
            app.open_help();
            UiAction::None
        }
        KeyCode::Enter if !alt && !ctrl && app.input.is_empty() => {
            if let Some(index) = app.last_tool_index() {
                app.open_tool_detail(index);
            }
            UiAction::None
        }
        KeyCode::Enter if !alt && !ctrl => {
            if let Some(text) = app.take_input() {
                if text == "/exit" || text == "/quit" {
                    return UiAction::Quit;
                }
                if text.starts_with('/') {
                    return UiAction::Command(text);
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
            apply_edit_key(app, other, ctrl, alt, shift);
            UiAction::None
        }
    }
}

fn map_approval_key(app: &mut App, code: KeyCode) -> UiAction {
    match code {
        KeyCode::Char('y') | KeyCode::Char('Y') => {
            app.resolve_approval(ApprovalDecision::Yes);
        }
        KeyCode::Char('a') | KeyCode::Char('A') => {
            app.resolve_approval(ApprovalDecision::Always);
        }
        KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
            app.resolve_approval(ApprovalDecision::No);
        }
        KeyCode::Left => {
            app.approval_selected = app.approval_selected.saturating_sub(1);
        }
        KeyCode::Right => {
            app.approval_selected = (app.approval_selected + 1).min(2);
        }
        KeyCode::Enter => {
            let decision = match app.approval_selected {
                0 => ApprovalDecision::Yes,
                1 => ApprovalDecision::Always,
                _ => ApprovalDecision::No,
            };
            app.resolve_approval(decision);
        }
        _ => {}
    }
    UiAction::None
}

fn map_question_key(app: &mut App, code: KeyCode, ctrl: bool, alt: bool) -> UiAction {
    match code {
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
        other => apply_edit_key(app, other, ctrl, alt, false),
    }
    UiAction::None
}

fn map_overlay_key(app: &mut App, code: KeyCode, ctrl: bool, shift: bool) -> UiAction {
    match app.overlay {
        Overlay::Help => match code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Enter | KeyCode::Char('?') => {
                app.close_overlay();
            }
            KeyCode::Up => app.help_scroll = app.help_scroll.saturating_sub(2),
            KeyCode::Down => app.help_scroll += 2,
            KeyCode::PageUp => app.help_scroll = app.help_scroll.saturating_sub(10),
            KeyCode::PageDown => app.help_scroll += 10,
            _ => {}
        },
        Overlay::Palette => match code {
            KeyCode::Esc => app.close_overlay(),
            KeyCode::Up => {
                let len = app.palette_items().len();
                if len > 0 {
                    app.palette_selected = (app.palette_selected + len - 1) % len;
                }
            }
            KeyCode::Down => {
                let len = app.palette_items().len();
                if len > 0 {
                    app.palette_selected = (app.palette_selected + 1) % len;
                }
            }
            KeyCode::Enter => {
                let items = app.palette_items();
                if let Some(item) = items.get(app.palette_selected) {
                    let cmd = format!("/{}", item.name);
                    app.close_overlay();
                    return UiAction::Command(cmd);
                }
            }
            KeyCode::Char('c') if ctrl => app.close_overlay(),
            KeyCode::Char('u') if ctrl => {
                app.palette_query.clear();
                app.palette_selected = 0;
            }
            KeyCode::Char('j') if ctrl => app.insert_newline(),
            KeyCode::Char(c) if !ctrl => {
                app.palette_query.push(c);
                app.palette_selected = 0;
            }
            KeyCode::Backspace => {
                app.palette_query.pop();
                app.palette_selected = 0;
            }
            KeyCode::Tab => {
                app.palette_selected += 1;
                let len = app.palette_items().len().max(1);
                app.palette_selected %= len;
            }
            KeyCode::BackTab => {
                let len = app.palette_items().len().max(1);
                app.palette_selected = (app.palette_selected + len - 1) % len;
            }
            _ => {}
        },
        Overlay::ToolDetail { index, scroll } => match code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => app.close_overlay(),
            KeyCode::Up => {
                app.overlay = Overlay::ToolDetail {
                    index,
                    scroll: scroll.saturating_sub(1),
                }
            }
            KeyCode::Down => {
                app.overlay = Overlay::ToolDetail {
                    index,
                    scroll: scroll + 1,
                }
            }
            KeyCode::PageUp => {
                app.overlay = Overlay::ToolDetail {
                    index,
                    scroll: scroll.saturating_sub(10),
                }
            }
            KeyCode::PageDown => {
                app.overlay = Overlay::ToolDetail {
                    index,
                    scroll: scroll + 10,
                }
            }
            _ => {}
        },
        Overlay::None => {}
    }
    let _ = shift;
    UiAction::None
}

fn apply_edit_key(app: &mut App, code: KeyCode, ctrl: bool, alt: bool, shift: bool) {
    match code {
        KeyCode::Char('j') if ctrl => app.insert_newline(),
        KeyCode::Char('w') if ctrl => app.delete_word_backward(),
        KeyCode::Char('u') if ctrl => app.delete_to_line_start(),
        KeyCode::Char('k') if ctrl => app.delete_to_line_end(),
        KeyCode::Char('a') if ctrl => app.move_home(),
        KeyCode::Char('e') if ctrl => app.move_end(),
        KeyCode::Enter if alt || ctrl || shift => app.insert_newline(),
        KeyCode::Char(c) if !ctrl && !alt => app.insert_char(c),
        KeyCode::Backspace => app.backspace(),
        KeyCode::Delete => app.delete(),
        KeyCode::Left if alt || ctrl => app.move_word_left(),
        KeyCode::Right if alt || ctrl => app.move_word_right(),
        KeyCode::Left => app.move_left(),
        KeyCode::Right => app.move_right(),
        KeyCode::Up => {
            if !app.move_up_in_input() && !app.busy && app.input.is_empty() {
                app.history_prev();
            }
        }
        KeyCode::Down => {
            if !app.move_down_in_input() && app.history_pos.is_some() {
                app.history_next();
            }
        }
        KeyCode::Home => app.move_home(),
        KeyCode::End => app.move_end(),
        _ => {}
    }
}

/// Render a short label for an entry kind.
pub fn entry_prefix(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::User => "❯ ",
        EntryKind::Assistant => "● ",
        EntryKind::Tool => "● ",
        EntryKind::Info => "· ",
        EntryKind::Error => "✗ ",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn slash_command_submits_as_command_action() {
        let mut a = App::new(ThemeKind::Dark, false, Default::default());
        a.set_input("/help");
        assert_eq!(
            map_key(&mut a, key(KeyCode::Enter)),
            UiAction::Command("/help".into())
        );
    }

    #[test]
    fn ctrl_p_opens_palette_and_enter_selects() {
        let mut a = App::new(ThemeKind::Dark, false, Default::default());
        a.set_commands(vec![
            crate::app::CommandItem::new("help", "help", ""),
            crate::app::CommandItem::new("clear", "clear", ""),
        ]);
        let ctrl_p = KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL);
        assert_eq!(map_key(&mut a, ctrl_p), UiAction::None);
        assert_eq!(a.overlay, Overlay::Palette);
        assert_eq!(
            map_key(&mut a, key(KeyCode::Enter)),
            UiAction::Command("/help".into())
        );
        assert_eq!(a.overlay, Overlay::None);
    }

    #[test]
    fn question_mark_opens_help_when_input_empty() {
        let mut a = App::new(ThemeKind::Dark, false, Default::default());
        assert_eq!(map_key(&mut a, key(KeyCode::Char('?'))), UiAction::None);
        assert_eq!(a.overlay, Overlay::Help);
        assert_eq!(map_key(&mut a, key(KeyCode::Esc)), UiAction::None);
        assert_eq!(a.overlay, Overlay::None);
    }

    #[test]
    fn ctrl_w_deletes_previous_word() {
        let mut a = App::new(ThemeKind::Dark, false, Default::default());
        a.set_input("hello world");
        let ctrl_w = KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL);
        map_key(&mut a, ctrl_w);
        assert_eq!(a.input, "hello ");
    }
}
