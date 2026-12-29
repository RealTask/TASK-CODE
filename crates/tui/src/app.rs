use crate::anim::AnimState;
use crate::theme::ThemeKind;
use taskcode_core::agent::{AgentEvent, ApprovalDecision};
use taskcode_safety::Mode;
use taskcode_tools::TodoItem;
use tokio::sync::oneshot;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    User,
    Assistant,
    Tool,
    Info,
    Error,
}

#[derive(Clone, Debug)]
pub struct ChatEntry {
    pub kind: EntryKind,
    pub text: String,
    pub done: bool,
}

pub struct PendingApproval {
    pub tool: String,
    pub summary: String,
    pub args_preview: String,
    pub reason: Option<String>,
    pub respond: oneshot::Sender<ApprovalDecision>,
}

pub struct PendingQuestion {
    pub question: String,
    pub respond: oneshot::Sender<Option<String>>,
}

#[derive(Clone, Debug)]
pub struct StatusInfo {
    pub model: String,
    pub mode: Mode,
    pub context_pct: u8,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub cost_usd: f64,
    pub branch: Option<String>,
}

pub struct App {
    pub entries: Vec<ChatEntry>,
    pub input: String,
    pub cursor: usize,
    pub history: Vec<String>,
    pub history_pos: Option<usize>,
    pub todos: Vec<TodoItem>,
    pub status: StatusInfo,
    pub anim: AnimState,
    pub theme: ThemeKind,
    pub approval: Option<PendingApproval>,
    pub question: Option<PendingQuestion>,
    pub busy: bool,
    pub should_quit: bool,
    pub scroll: usize,
    pub note: String,
}

impl App {
    pub fn new(theme: ThemeKind, anim_enabled: bool, status: StatusInfo) -> Self {
        Self {
            entries: Vec::new(),
            input: String::new(),
            cursor: 0,
            history: Vec::new(),
            history_pos: None,
            todos: Vec::new(),
            status,
            anim: AnimState::new(anim_enabled),
            theme,
            approval: None,
            question: None,
            busy: false,
            should_quit: false,
            scroll: 0,
            note: String::new(),
        }
    }

    pub fn set_note(&mut self, note: impl Into<String>) {
        self.note = note.into();
    }

    pub fn push_entry(&mut self, kind: EntryKind, text: impl Into<String>) {
        self.entries.push(ChatEntry {
            kind,
            text: text.into(),
            done: true,
        });
        self.scroll = 0;
    }

    pub fn on_agent_event(&mut self, ev: AgentEvent) {
        match ev {
            AgentEvent::TextDelta(text) => {
                self.busy = true;
                let append = match self.entries.last_mut() {
                    Some(last) if last.kind == EntryKind::Assistant && !last.done => {
                        last.text.push_str(&text);
                        true
                    }
                    _ => false,
                };
                if !append {
                    self.entries.push(ChatEntry {
                        kind: EntryKind::Assistant,
                        text,
                        done: false,
                    });
                }
                self.scroll = 0;
            }
            AgentEvent::ToolStarted { name, summary } => {
                self.entries.push(ChatEntry {
                    kind: EntryKind::Tool,
                    text: format!("{name}: {summary}"),
                    done: false,
                });
                self.scroll = 0;
            }
            AgentEvent::ToolFinished {
                name,
                output,
                is_error,
            } => {
                let marker = if is_error { "error" } else { "ok" };
                let preview: String = output.lines().take(12).collect::<Vec<_>>().join("\n");
                if let Some(entry) = self.entries.iter_mut().rev().find(|e| {
                    e.kind == EntryKind::Tool && !e.done && e.text.starts_with(&format!("{name}:"))
                }) {
                    entry.text = format!(
                        "{name} ({marker}): {}\n{preview}",
                        entry.text.split_once(": ").map(|x| x.1).unwrap_or("")
                    );
                    entry.done = true;
                } else {
                    self.entries.push(ChatEntry {
                        kind: EntryKind::Tool,
                        text: format!("{name} ({marker}):\n{preview}"),
                        done: true,
                    });
                }
                self.scroll = 0;
            }
            AgentEvent::ApprovalRequest {
                tool,
                summary,
                args,
                reason,
                respond,
            } => {
                let args_preview: String = serde_json::to_string_pretty(&args)
                    .unwrap_or_default()
                    .chars()
                    .take(600)
                    .collect();
                self.approval = Some(PendingApproval {
                    tool,
                    summary,
                    args_preview,
                    reason,
                    respond,
                });
            }
            AgentEvent::UserQuestion { question, respond } => {
                self.question = Some(PendingQuestion { question, respond });
            }
            AgentEvent::Usage {
                input_tokens,
                output_tokens,
                total_cost_usd,
                context_pct,
                ..
            } => {
                self.status.input_tokens = self.status.input_tokens.saturating_add(input_tokens);
                self.status.output_tokens = self.status.output_tokens.saturating_add(output_tokens);
                self.status.cost_usd = total_cost_usd;
                self.status.context_pct = context_pct;
            }
            AgentEvent::Info(msg) => {
                self.push_entry(EntryKind::Info, msg);
            }
            AgentEvent::TurnFinished { text } => {
                for e in self.entries.iter_mut() {
                    e.done = true;
                }
                if text.trim().is_empty() {
                    self.push_entry(EntryKind::Info, "(no text response)");
                }
                self.busy = false;
                self.anim.celebrate();
                self.scroll = 0;
            }
            AgentEvent::Error(msg) => {
                for e in self.entries.iter_mut() {
                    e.done = true;
                }
                self.push_entry(EntryKind::Error, msg);
                self.busy = false;
            }
            AgentEvent::Idle => {
                for e in self.entries.iter_mut() {
                    e.done = true;
                }
                self.busy = false;
                self.scroll = 0;
            }
        }
    }

    pub fn resolve_approval(&mut self, decision: ApprovalDecision) {
        if let Some(p) = self.approval.take() {
            let _ = p.respond.send(decision);
        }
    }

    pub fn answer_question(&mut self, answer: Option<String>) {
        if let Some(q) = self.question.take() {
            let _ = q.respond.send(answer);
        }
    }

    /// Take the current input as a submission, recording history.
    pub fn take_input(&mut self) -> Option<String> {
        let text = self.input.trim().to_string();
        self.input.clear();
        self.cursor = 0;
        self.history_pos = None;
        if text.is_empty() {
            None
        } else {
            self.history.push(text.clone());
            Some(text)
        }
    }

    pub fn set_input(&mut self, text: impl Into<String>) {
        self.input = text.into();
        self.cursor = self.input.chars().count();
    }

    pub fn insert_char(&mut self, c: char) {
        let byte = char_to_byte(&self.input, self.cursor);
        self.input.insert(byte, c);
        self.cursor += 1;
    }

    pub fn insert_str(&mut self, s: &str) {
        let byte = char_to_byte(&self.input, self.cursor);
        self.input.insert_str(byte, s);
        self.cursor += s.chars().count();
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let end = char_to_byte(&self.input, self.cursor);
        let start = char_to_byte(&self.input, self.cursor - 1);
        self.input.replace_range(start..end, "");
        self.cursor -= 1;
    }

    pub fn delete(&mut self) {
        let len = self.input.chars().count();
        if self.cursor >= len {
            return;
        }
        let start = char_to_byte(&self.input, self.cursor);
        let end = char_to_byte(&self.input, self.cursor + 1);
        self.input.replace_range(start..end, "");
    }

    pub fn move_left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn move_right(&mut self) {
        if self.cursor < self.input.chars().count() {
            self.cursor += 1;
        }
    }

    pub fn move_home(&mut self) {
        self.cursor = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor = self.input.chars().count();
    }

    pub fn history_prev(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let pos = match self.history_pos {
            None => self.history.len() - 1,
            Some(0) => 0,
            Some(p) => p - 1,
        };
        self.history_pos = Some(pos);
        let text = self.history[pos].clone();
        self.set_input(text);
    }

    pub fn history_next(&mut self) {
        match self.history_pos {
            None => {}
            Some(p) if p + 1 >= self.history.len() => {
                self.history_pos = None;
                self.set_input("");
            }
            Some(p) => {
                let pos = p + 1;
                self.history_pos = Some(pos);
                let text = self.history[pos].clone();
                self.set_input(text);
            }
        }
    }

    pub fn scroll_up(&mut self) {
        self.scroll = self.scroll.saturating_add(3);
    }

    pub fn scroll_down(&mut self) {
        self.scroll = self.scroll.saturating_sub(3);
    }

    pub fn tick(&mut self, dt_ms: u64) -> bool {
        self.anim.advance(dt_ms)
    }

    pub fn boot_active(&self) -> bool {
        self.anim.enabled && !self.anim.boot_done
    }
}

fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use taskcode_core::agent::AgentEvent;

    fn app() -> App {
        let status = StatusInfo {
            model: "mock".into(),
            mode: Mode::Ask,
            context_pct: 0,
            input_tokens: 0,
            output_tokens: 0,
            cost_usd: 0.0,
            branch: None,
        };
        App::new(ThemeKind::Dark, false, status)
    }

    #[test]
    fn streams_text_into_one_assistant_entry() {
        let mut a = app();
        a.on_agent_event(AgentEvent::TextDelta("Hel".into()));
        a.on_agent_event(AgentEvent::TextDelta("lo".into()));
        assert_eq!(a.entries.len(), 1);
        assert_eq!(a.entries[0].text, "Hello");
        assert!(!a.entries[0].done);
        a.on_agent_event(AgentEvent::TurnFinished {
            text: "Hello".into(),
        });
        assert!(a.entries[0].done);
        assert!(!a.busy);
    }

    #[test]
    fn edits_input_with_cursor() {
        let mut a = app();
        a.insert_str("hello");
        a.move_left();
        a.backspace();
        a.insert_char('!');
        assert_eq!(a.input, "hel!o");
        a.move_home();
        a.delete();
        assert_eq!(a.input, "el!o");
        a.move_end();
        a.insert_str(" world");
        assert_eq!(a.input, "el!o world");
        assert_eq!(a.take_input().as_deref(), Some("el!o world"));
        assert!(a.input.is_empty());
    }

    #[test]
    fn history_navigation_restores_input() {
        let mut a = app();
        a.set_input("first");
        a.take_input();
        a.set_input("second");
        a.take_input();
        a.history_prev();
        assert_eq!(a.input, "second");
        a.history_prev();
        assert_eq!(a.input, "first");
        a.history_next();
        assert_eq!(a.input, "second");
        a.history_next();
        assert_eq!(a.input, "");
    }

    #[test]
    fn approval_and_question_oneshots_resolve() {
        let mut a = app();
        let (tx, mut rx) = oneshot::channel();
        a.on_agent_event(AgentEvent::ApprovalRequest {
            tool: "bash".into(),
            summary: "ls".into(),
            args: serde_json::json!({"command": "ls"}),
            reason: None,
            respond: tx,
        });
        assert!(a.approval.is_some());
        a.resolve_approval(ApprovalDecision::Always);
        assert!(a.approval.is_none());
        assert_eq!(
            futures_lite_block(rx.try_recv()),
            Some(ApprovalDecision::Always)
        );

        let (qtx, mut qrx) = oneshot::channel();
        a.on_agent_event(AgentEvent::UserQuestion {
            question: "which?".into(),
            respond: qtx,
        });
        a.answer_question(Some("A".into()));
        assert_eq!(
            futures_lite_block(qrx.try_recv()),
            Some(Some("A".to_string()))
        );
    }

    fn futures_lite_block<T: PartialEq + std::fmt::Debug>(
        r: Result<T, oneshot::error::TryRecvError>,
    ) -> Option<T> {
        r.ok()
    }
}
