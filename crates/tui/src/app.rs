//! Interactive application state.
//!
//! Holds the transcript, input buffer, completion state, overlays and status
//! metrics. All state transitions are pure enough to drive from key events and
//! agent events alike, and are unit-tested without a real terminal.

use crate::anim::AnimState;
use crate::diff::{diff_lines, diff_stats, DiffLine};
use crate::markdown::strip_ansi;
use crate::provider::{ProviderEntry, ProviderManager};
use crate::theme::ThemeKind;
use std::time::{Duration, Instant};
use taskcode_core::agent::{AgentEvent, ApprovalDecision, FileChangeKind, ToolFileChange};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolStatus {
    Running,
    Success,
    Error,
}

/// Maximum diff lines shown inline in a tool card.
pub const FILE_PREVIEW_LINES: usize = 12;

/// Whether a file tool created a new file or updated an existing one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAction {
    Create,
    Update,
}

/// Diff and reveal-animation state for a file-writing tool call.
#[derive(Clone, Debug)]
pub struct FileMeta {
    pub path: String,
    pub action: FileAction,
    pub diff: Vec<DiffLine>,
    pub additions: usize,
    pub deletions: usize,
    /// Animation tick at which the file change started.
    pub started_tick: u64,
    /// Animation tick at which the tool finished.
    pub finished_tick: Option<u64>,
}

impl FileMeta {
    pub fn from_text(
        path: impl Into<String>,
        action: FileAction,
        old: &str,
        new: &str,
        tick: u64,
    ) -> Self {
        let diff = diff_lines(old, new);
        let stats = diff_stats(&diff);
        Self {
            path: path.into(),
            action,
            diff,
            additions: stats.additions,
            deletions: stats.deletions,
            started_tick: tick,
            finished_tick: None,
        }
    }

    pub fn from_change(change: &ToolFileChange, tick: u64) -> Self {
        let action = match change.kind {
            FileChangeKind::Create => FileAction::Create,
            FileChangeKind::Update => FileAction::Update,
        };
        Self::from_text(change.path.clone(), action, &change.old, &change.new, tick)
    }

    /// Build a preview for an approval prompt from raw tool arguments.
    pub fn from_args(tool: &str, args: &serde_json::Value, tick: u64) -> Option<Self> {
        let text = |key: &str| {
            args.get(key)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        let path = text("path");
        if path.is_empty() {
            return None;
        }
        match tool {
            "write_file" => Some(Self::from_text(
                path,
                FileAction::Create,
                "",
                &text("content"),
                tick,
            )),
            "edit_file" => Some(Self::from_text(
                path,
                FileAction::Update,
                &text("old_string"),
                &text("new_string"),
                tick,
            )),
            "multi_edit" => {
                let edits = args.get("edits")?.as_array()?;
                let mut old = Vec::new();
                let mut new = Vec::new();
                for edit in edits {
                    old.push(
                        edit.get("old_string")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                    );
                    new.push(
                        edit.get("new_string")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                    );
                }
                Some(Self::from_text(
                    path,
                    FileAction::Update,
                    &old.join("\n"),
                    &new.join("\n"),
                    tick,
                ))
            }
            _ => None,
        }
    }

    /// Number of diff lines currently visible, animated over about
    /// `FILE_PREVIEW_LINES` ticks regardless of file size.
    pub fn visible_lines(&self, anim: &AnimState) -> usize {
        let total = self.diff.len();
        if total == 0 || !anim.enabled {
            return total;
        }
        let elapsed = anim.tick.saturating_sub(self.started_tick) as usize;
        let per_tick = (total / FILE_PREVIEW_LINES).max(1);
        (elapsed.max(1).saturating_mul(per_tick)).min(total)
    }

    pub fn total_lines(&self) -> usize {
        self.diff.len()
    }

    pub fn is_fully_revealed(&self, anim: &AnimState) -> bool {
        self.visible_lines(anim) >= self.diff.len()
    }
}

#[derive(Clone, Debug)]
pub struct ToolMeta {
    pub name: String,
    pub summary: String,
    pub output: String,
    pub status: ToolStatus,
    pub started_at: Option<Instant>,
    pub duration_ms: Option<u64>,
    pub file: Option<FileMeta>,
}

#[derive(Clone, Debug)]
pub struct ChatEntry {
    pub kind: EntryKind,
    pub text: String,
    pub done: bool,
    pub tool: Option<ToolMeta>,
}

impl ChatEntry {
    pub fn plain(kind: EntryKind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
            done: true,
            tool: None,
        }
    }
}

pub struct PendingApproval {
    pub tool: String,
    pub summary: String,
    pub args_preview: String,
    pub reason: Option<String>,
    pub file: Option<FileMeta>,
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

impl Default for StatusInfo {
    fn default() -> Self {
        Self {
            model: "unknown".into(),
            mode: Mode::Ask,
            context_pct: 0,
            input_tokens: 0,
            output_tokens: 0,
            cost_usd: 0.0,
            branch: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandItem {
    pub name: String,
    pub description: String,
    pub hint: String,
}

impl CommandItem {
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        hint: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            hint: hint.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlay {
    None,
    Help,
    Palette,
    Provider,
    ToolDetail { index: usize, scroll: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionKind {
    Slash,
    Mention,
}

#[derive(Clone, Debug)]
pub struct Completion {
    pub kind: CompletionKind,
    /// Character index where the token being completed starts.
    pub start: usize,
    pub query: String,
    pub items: Vec<CommandItem>,
    pub selected: usize,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub message: String,
    pub until_tick: u64,
    pub is_error: bool,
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
    /// Characters streamed in the current turn (shown in the thinking line).
    pub stream_chars: usize,
    pub should_quit: bool,
    /// Number of wrapped lines scrolled back from the bottom (0 = pinned to bottom).
    pub scroll: usize,
    pub note: String,
    pub overlay: Overlay,
    pub completion: Option<Completion>,
    pub commands: Vec<CommandItem>,
    pub files: Vec<String>,
    pub show_todos: bool,
    pub show_hints: bool,
    pub show_status: bool,
    pub busy_since: Option<Instant>,
    pub toast: Option<Toast>,
    pub help_scroll: usize,
    pub palette_query: String,
    pub palette_selected: usize,
    pub approval_selected: usize,
    pub provider_ui: ProviderManager,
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
            stream_chars: 0,
            should_quit: false,
            scroll: 0,
            note: String::new(),
            overlay: Overlay::None,
            completion: None,
            commands: Vec::new(),
            files: Vec::new(),
            show_todos: false,
            show_hints: true,
            show_status: true,
            busy_since: None,
            toast: None,
            help_scroll: 0,
            palette_query: String::new(),
            palette_selected: 0,
            approval_selected: 0,
            provider_ui: ProviderManager::default(),
        }
    }

    /// Populate built-in and custom command entries for completion/palette.
    pub fn set_commands(&mut self, commands: Vec<CommandItem>) {
        self.commands = commands;
        self.update_completion();
    }

    pub fn set_files(&mut self, files: Vec<String>) {
        self.files = files;
        self.update_completion();
    }

    pub fn set_note(&mut self, note: impl Into<String>) {
        self.note = note.into();
    }

    pub fn set_busy(&mut self, busy: bool) {
        if busy {
            if self.busy_since.is_none() {
                self.busy_since = Some(Instant::now());
            }
            if !self.busy {
                self.stream_chars = 0;
            }
        } else {
            self.busy_since = None;
        }
        self.busy = busy;
    }

    pub fn busy_elapsed(&self) -> Option<Duration> {
        self.busy_since.map(|t| t.elapsed())
    }

    pub fn toast(&mut self, message: impl Into<String>, is_error: bool) {
        self.toast = Some(Toast {
            message: message.into(),
            until_tick: self.anim.tick.saturating_add(40),
            is_error,
        });
    }

    pub fn toast_ack(&mut self) {
        self.toast = None;
    }

    pub fn push_entry(&mut self, kind: EntryKind, text: impl Into<String>) {
        self.entries.push(ChatEntry::plain(kind, text));
        self.scroll = 0;
    }

    pub fn push_raw(&mut self, entry: ChatEntry) {
        self.entries.push(entry);
        self.scroll = 0;
    }

    pub fn clear_transcript(&mut self) {
        self.entries.clear();
        self.scroll = 0;
        self.overlay = Overlay::None;
    }

    pub fn toggle_todos(&mut self) {
        self.show_todos = !self.show_todos;
    }

    pub fn open_help(&mut self) {
        self.overlay = Overlay::Help;
        self.help_scroll = 0;
        self.completion = None;
    }

    pub fn open_palette(&mut self) {
        self.overlay = Overlay::Palette;
        self.palette_query.clear();
        self.palette_selected = 0;
        self.completion = None;
    }

    /// Open the `/provider` manager overlay with a fresh provider list.
    pub fn open_provider_manager(&mut self, entries: Vec<ProviderEntry>) {
        self.provider_ui.open(entries);
        self.overlay = Overlay::Provider;
        self.completion = None;
    }

    /// Refresh provider entries after a save/switch, keeping the overlay state.
    pub fn refresh_provider_entries(
        &mut self,
        entries: Vec<ProviderEntry>,
        keep_kind: Option<&str>,
    ) {
        self.provider_ui.refresh_entries(entries, keep_kind);
    }

    /// Index of the most recent tool entry that captured output.
    pub fn last_tool_index(&self) -> Option<usize> {
        self.entries.iter().rposition(|e| {
            e.tool
                .as_ref()
                .map(|t| !t.output.is_empty())
                .unwrap_or(false)
        })
    }

    pub fn open_tool_detail(&mut self, index: usize) {
        if index < self.entries.len() && self.entries[index].tool.is_some() {
            self.overlay = Overlay::ToolDetail { index, scroll: 0 };
            self.completion = None;
        }
    }

    pub fn close_overlay(&mut self) {
        self.overlay = Overlay::None;
    }

    pub fn on_agent_event(&mut self, ev: AgentEvent) {
        match ev {
            AgentEvent::TextDelta(text) => {
                self.set_busy(true);
                self.stream_chars = self.stream_chars.saturating_add(text.chars().count());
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
                        tool: None,
                    });
                }
                self.scroll = 0;
            }
            AgentEvent::ToolStarted {
                name,
                summary,
                file,
            } => {
                self.set_busy(true);
                let file = file.map(|change| FileMeta::from_change(&change, self.anim.tick));
                self.entries.push(ChatEntry {
                    kind: EntryKind::Tool,
                    text: summary.clone(),
                    done: false,
                    tool: Some(ToolMeta {
                        name,
                        summary,
                        output: String::new(),
                        status: ToolStatus::Running,
                        started_at: Some(Instant::now()),
                        duration_ms: None,
                        file,
                    }),
                });
                self.scroll = 0;
            }
            AgentEvent::ToolFinished {
                name,
                output,
                is_error,
            } => {
                let status = if is_error {
                    ToolStatus::Error
                } else {
                    ToolStatus::Success
                };
                let clean = strip_ansi(&output).chars().take(30_000).collect::<String>();
                if let Some(entry) = self.entries.iter_mut().rev().find(|e| {
                    e.tool
                        .as_ref()
                        .map(|t| t.status == ToolStatus::Running && t.name == name)
                        .unwrap_or(false)
                }) {
                    if let Some(meta) = entry.tool.as_mut() {
                        meta.status = status;
                        meta.output = clean;
                        meta.duration_ms = meta.started_at.map(|t| t.elapsed().as_millis() as u64);
                        if let Some(file) = meta.file.as_mut() {
                            file.finished_tick = Some(self.anim.tick);
                        }
                    }
                    entry.done = true;
                } else {
                    self.entries.push(ChatEntry {
                        kind: EntryKind::Tool,
                        text: String::new(),
                        done: true,
                        tool: Some(ToolMeta {
                            name,
                            summary: String::new(),
                            output: clean,
                            status,
                            started_at: None,
                            duration_ms: None,
                            file: None,
                        }),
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
                    .take(2000)
                    .collect();
                let file = FileMeta::from_args(&tool, &args, self.anim.tick);
                self.approval = Some(PendingApproval {
                    tool,
                    summary,
                    args_preview,
                    reason,
                    file,
                    respond,
                });
                self.approval_selected = 0;
            }
            AgentEvent::UserQuestion { question, respond } => {
                self.question = Some(PendingQuestion { question, respond });
                self.completion = None;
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
            AgentEvent::Status { model, mode } => {
                self.status.model = model;
                self.status.mode = mode;
            }
            AgentEvent::Info(msg) => {
                self.push_entry(EntryKind::Info, msg);
            }
            AgentEvent::TurnFinished { .. } => {
                for e in self.entries.iter_mut() {
                    e.done = true;
                }
                self.set_busy(false);
                self.anim.celebrate();
                self.scroll = 0;
            }
            AgentEvent::Error(msg) => {
                for e in self.entries.iter_mut() {
                    e.done = true;
                }
                self.push_entry(EntryKind::Error, msg.clone());
                self.toast(msg, true);
                self.set_busy(false);
            }
            AgentEvent::Idle => {
                for e in self.entries.iter_mut() {
                    e.done = true;
                }
                self.set_busy(false);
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
        self.completion = None;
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
        self.update_completion();
    }

    pub fn insert_char(&mut self, c: char) {
        let byte = char_to_byte(&self.input, self.cursor);
        self.input.insert(byte, c);
        self.cursor += 1;
        self.update_completion();
    }

    pub fn insert_str(&mut self, s: &str) {
        let byte = char_to_byte(&self.input, self.cursor);
        self.input.insert_str(byte, s);
        self.cursor += s.chars().count();
        self.update_completion();
    }

    pub fn insert_newline(&mut self) {
        self.insert_char('\n');
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let end = char_to_byte(&self.input, self.cursor);
        let start = char_to_byte(&self.input, self.cursor - 1);
        self.input.replace_range(start..end, "");
        self.cursor -= 1;
        self.update_completion();
    }

    pub fn delete(&mut self) {
        let len = self.input.chars().count();
        if self.cursor >= len {
            return;
        }
        let start = char_to_byte(&self.input, self.cursor);
        let end = char_to_byte(&self.input, self.cursor + 1);
        self.input.replace_range(start..end, "");
        self.update_completion();
    }

    pub fn delete_word_backward(&mut self) {
        let chars: Vec<char> = self.input.chars().collect();
        let mut pos = self.cursor;
        while pos > 0 && chars[pos - 1].is_whitespace() {
            pos -= 1;
        }
        while pos > 0 && !chars[pos - 1].is_whitespace() {
            pos -= 1;
        }
        self.delete_range(pos, self.cursor);
    }

    pub fn delete_to_line_start(&mut self) {
        let chars: Vec<char> = self.input.chars().collect();
        let mut pos = self.cursor;
        while pos > 0 && chars[pos - 1] != '\n' {
            pos -= 1;
        }
        self.delete_range(pos, self.cursor);
    }

    pub fn delete_to_line_end(&mut self) {
        let chars: Vec<char> = self.input.chars().collect();
        let mut pos = self.cursor;
        while pos < chars.len() && chars[pos] != '\n' {
            pos += 1;
        }
        self.delete_range(self.cursor, pos);
    }

    fn delete_range(&mut self, start: usize, end: usize) {
        if start >= end {
            return;
        }
        let sb = char_to_byte(&self.input, start);
        let eb = char_to_byte(&self.input, end);
        self.input.replace_range(sb..eb, "");
        self.cursor = start;
        self.update_completion();
    }

    pub fn move_left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
        self.update_completion();
    }

    pub fn move_right(&mut self) {
        if self.cursor < self.input.chars().count() {
            self.cursor += 1;
        }
        self.update_completion();
    }

    pub fn move_home(&mut self) {
        let chars: Vec<char> = self.input.chars().collect();
        let mut pos = self.cursor;
        while pos > 0 && chars[pos - 1] != '\n' {
            pos -= 1;
        }
        self.cursor = pos;
    }

    pub fn move_end(&mut self) {
        let chars: Vec<char> = self.input.chars().collect();
        let mut pos = self.cursor;
        while pos < chars.len() && chars[pos] != '\n' {
            pos += 1;
        }
        self.cursor = pos;
    }

    pub fn move_word_left(&mut self) {
        let chars: Vec<char> = self.input.chars().collect();
        let mut pos = self.cursor;
        while pos > 0 && chars[pos - 1].is_whitespace() {
            pos -= 1;
        }
        while pos > 0 && !chars[pos - 1].is_whitespace() {
            pos -= 1;
        }
        self.cursor = pos;
    }

    pub fn move_word_right(&mut self) {
        let chars: Vec<char> = self.input.chars().collect();
        let mut pos = self.cursor;
        while pos < chars.len() && chars[pos].is_whitespace() {
            pos += 1;
        }
        while pos < chars.len() && !chars[pos].is_whitespace() {
            pos += 1;
        }
        self.cursor = pos;
    }

    /// Move up one visual line inside a multiline input, preserving the column.
    pub fn move_up_in_input(&mut self) -> bool {
        let chars: Vec<char> = self.input.chars().collect();
        let current_col = self.cursor - self.line_start(&chars, self.cursor);
        let prev_end = match chars[..self.cursor].iter().rposition(|&c| c == '\n') {
            Some(idx) => idx,
            None => return false,
        };
        let line_start = match chars[..prev_end].iter().rposition(|&c| c == '\n') {
            Some(idx) => idx + 1,
            None => 0,
        };
        self.cursor = line_start + current_col.min(prev_end - line_start);
        true
    }

    /// Move down one visual line inside a multiline input, preserving the column.
    pub fn move_down_in_input(&mut self) -> bool {
        let chars: Vec<char> = self.input.chars().collect();
        let current_col = self.cursor - self.line_start(&chars, self.cursor);
        let Some(next_nl) = chars[self.cursor..].iter().position(|&c| c == '\n') else {
            return false;
        };
        let next_line_start = self.cursor + next_nl + 1;
        let line_len = chars[next_line_start..]
            .iter()
            .position(|&c| c == '\n')
            .unwrap_or(chars.len() - next_line_start);
        self.cursor = next_line_start + current_col.min(line_len);
        true
    }

    fn line_start(&self, chars: &[char], pos: usize) -> usize {
        chars[..pos]
            .iter()
            .rposition(|&c| c == '\n')
            .map(|i| i + 1)
            .unwrap_or(0)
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

    pub fn scroll_to_bottom(&mut self) {
        self.scroll = 0;
    }

    /// Recompute inline slash-command or `@file` completion from the input.
    pub fn update_completion(&mut self) {
        let chars: Vec<char> = self.input.chars().collect();
        if chars.first() == Some(&'/') {
            let end = self.cursor;
            if chars[..end].iter().any(|c| c.is_whitespace()) {
                self.completion = None;
                return;
            }
            let query: String = chars[1..end].iter().collect();
            let items: Vec<CommandItem> = self
                .commands
                .iter()
                .filter(|c| {
                    c.name.starts_with(&query)
                        || c.description.to_lowercase().contains(&query.to_lowercase())
                })
                .take(10)
                .cloned()
                .collect();
            self.completion = if items.is_empty() {
                None
            } else {
                Some(Completion {
                    kind: CompletionKind::Slash,
                    start: 0,
                    query,
                    items,
                    selected: 0,
                })
            };
            return;
        }
        // `@path` file mention completion.
        let before: Vec<char> = chars[..self.cursor].to_vec();
        if let Some(at) = before.iter().rposition(|&c| c == '@') {
            let after: Vec<char> = before[at + 1..].to_vec();
            if !after.is_empty() && after.iter().any(|c| c.is_whitespace()) {
                self.completion = None;
                return;
            }
            let query: String = after.iter().collect();
            let mut items: Vec<CommandItem> = self
                .files
                .iter()
                .filter(|f| f.to_lowercase().contains(&query.to_lowercase()))
                .take(10)
                .map(|f| CommandItem::new(f.clone(), "file reference", ""))
                .collect();
            if items.is_empty() && !self.files.is_empty() && query.is_empty() {
                items = self
                    .files
                    .iter()
                    .take(10)
                    .map(|f| CommandItem::new(f.clone(), "file reference", ""))
                    .collect();
            }
            self.completion = if items.is_empty() {
                None
            } else {
                Some(Completion {
                    kind: CompletionKind::Mention,
                    start: at + 1,
                    query,
                    items,
                    selected: 0,
                })
            };
        } else {
            self.completion = None;
        }
    }

    pub fn cycle_completion(&mut self, delta: isize) {
        if let Some(c) = self.completion.as_mut() {
            if !c.items.is_empty() {
                let len = c.items.len() as isize;
                c.selected = (c.selected as isize + delta).rem_euclid(len) as usize;
            }
        }
    }

    /// Accept the highlighted completion suggestion (or dismiss if none).
    pub fn accept_completion(&mut self) -> bool {
        let Some(c) = self.completion.take() else {
            return false;
        };
        let Some(item) = c.items.get(c.selected) else {
            return false;
        };
        let mut chars: Vec<char> = self.input.chars().collect();
        let end = self.cursor.max(c.start);
        let replacement: Vec<char> = if c.kind == CompletionKind::Slash {
            format!("/{}", item.name).chars().collect()
        } else {
            format!("{} ", item.name).chars().collect()
        };
        let cursor = c.start + replacement.len();
        chars.splice(c.start..end, replacement);
        self.cursor = cursor;
        self.input = chars.into_iter().collect();
        self.update_completion();
        true
    }

    pub fn dismiss_completion(&mut self) {
        self.completion = None;
    }

    /// Palette entries filtered by the current query.
    pub fn palette_items(&self) -> Vec<CommandItem> {
        let q = self.palette_query.trim_start_matches('/').to_lowercase();
        self.commands
            .iter()
            .filter(|c| {
                q.is_empty()
                    || c.name.to_lowercase().contains(&q)
                    || c.description.to_lowercase().contains(&q)
            })
            .cloned()
            .collect()
    }

    pub fn tick(&mut self, dt_ms: u64) -> bool {
        let changed = self.anim.advance(dt_ms);
        if let Some(toast) = &self.toast {
            if self.anim.tick >= toast.until_tick {
                self.toast = None;
                return true;
            }
        }
        changed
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
        App::new(
            ThemeKind::Dark,
            false,
            StatusInfo {
                model: "mock".into(),
                mode: Mode::Ask,
                context_pct: 0,
                input_tokens: 0,
                output_tokens: 0,
                cost_usd: 0.0,
                branch: None,
            },
        )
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
        assert_eq!(rx.try_recv().ok(), Some(ApprovalDecision::Always));

        let (qtx, mut qrx) = oneshot::channel();
        a.on_agent_event(AgentEvent::UserQuestion {
            question: "which?".into(),
            respond: qtx,
        });
        a.answer_question(Some("A".into()));
        assert_eq!(qrx.try_recv().ok(), Some(Some("A".to_string())));
    }

    #[test]
    fn tool_events_pair_start_and_finish() {
        let mut a = app();
        a.on_agent_event(AgentEvent::ToolStarted {
            name: "read".into(),
            summary: "src/main.rs".into(),
            file: None,
        });
        assert_eq!(a.entries.len(), 1);
        assert_eq!(
            a.entries[0].tool.as_ref().unwrap().status,
            ToolStatus::Running
        );
        a.on_agent_event(AgentEvent::ToolFinished {
            name: "read".into(),
            output: "\x1b[32mhello\x1b[0m".into(),
            is_error: false,
        });
        let meta = a.entries[0].tool.as_ref().unwrap();
        assert_eq!(meta.status, ToolStatus::Success);
        assert_eq!(meta.output, "hello");
        assert!(meta.duration_ms.is_some());
    }

    #[test]
    fn slash_completion_filters_and_accepts() {
        let mut a = app();
        a.set_commands(vec![
            CommandItem::new("help", "show help", ""),
            CommandItem::new("model", "switch model", ""),
            CommandItem::new("mode", "switch mode", ""),
        ]);
        a.set_input("/mo");
        let c = a.completion.as_ref().unwrap();
        assert_eq!(c.items.len(), 2);
        a.cycle_completion(1);
        assert_eq!(a.completion.as_ref().unwrap().selected, 1);
        assert!(a.accept_completion());
        assert_eq!(a.input, "/mode");
    }

    #[test]
    fn mention_completion_inserts_file_path() {
        let mut a = app();
        a.set_files(vec!["src/main.rs".into(), "README.md".into()]);
        a.set_input("check @main");
        assert_eq!(a.completion.as_ref().unwrap().items[0].name, "src/main.rs");
        assert!(a.accept_completion());
        assert_eq!(a.input, "check @src/main.rs ");
    }

    #[test]
    fn word_editing_and_multiline_navigation() {
        let mut a = app();
        a.set_input("one two\nthree four");
        a.move_end();
        a.delete_word_backward();
        assert_eq!(a.input, "one two\nthree ");
        for _ in 0..4 {
            a.move_right();
        }
        a.move_home();
        a.move_up_in_input();
        for _ in 0..4 {
            a.move_right();
        }
        a.delete_to_line_end();
        assert_eq!(a.input, "one \nthree ");
        a.move_home();
        a.insert_newline();
        assert_eq!(a.input, "\none \nthree ");
    }
}
