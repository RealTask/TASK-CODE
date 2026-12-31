//! Production terminal renderer.
//!
//! Layout: compact header → conversation (with optional todos sidebar) →
//! contextual status line → multiline composer → key hints. Overlays render
//! above the canvas with rounded borders and clear focus states.

use crate::anim::{logo_lines, progress_bar, SMALL_LOGO};
use crate::app::{
    App, CompletionKind, EntryKind, FileAction, FileMeta, Overlay, ToolStatus, FILE_PREVIEW_LINES,
};
use crate::diff::{DiffKind, DiffLine};
use crate::events::entry_prefix;
use crate::markdown::{inline_spans, preview, render_markdown};
use crate::provider::{
    ProviderEntry, ProviderScreen, ProviderTestState, FIELD_API_KEY, FIELD_API_KEY_ENV,
    FIELD_BASE_URL, FIELD_CONTEXT, FIELD_INPUT_COST, FIELD_KIND, FIELD_LABELS, FIELD_MODEL,
    FIELD_OUTPUT_COST,
};
use crate::theme::Palette;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::prelude::Stylize;
use ratatui::style::{Modifier, Style};
use ratatui::symbols::border;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Wrap,
};
use ratatui::Frame;
use taskcode_safety::Mode;

pub fn draw(frame: &mut Frame, app: &App) {
    let palette = app.theme.palette();
    let area = frame.area();
    if app.boot_active() {
        draw_boot(frame, app, &palette, area);
        return;
    }

    let input_height = composer_height(app, area.width);
    let hints_height = if app.show_hints && area.height >= 10 {
        1
    } else {
        0
    };
    let chunks = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(input_height),
        Constraint::Length(hints_height),
    ])
    .split(area);

    draw_header(frame, chunks[0], app, &palette);
    let body = chunks[1];
    if app.show_todos && !app.todos.is_empty() && body.width >= 76 {
        let cols = Layout::horizontal([Constraint::Min(30), Constraint::Length(30)]).split(body);
        draw_chat(frame, cols[0], app, &palette);
        draw_todos(frame, cols[1], app, &palette);
    } else {
        draw_chat(frame, body, app, &palette);
    }
    draw_status_line(frame, chunks[2], app, &palette);
    draw_composer(frame, chunks[3], app, &palette);
    if hints_height > 0 {
        draw_hints(frame, chunks[4], app, &palette);
    }

    if app.completion.is_some() {
        draw_completion(frame, chunks[3], app, &palette);
    }
    match app.overlay {
        Overlay::Help => draw_help(frame, area, app, &palette),
        Overlay::Palette => draw_palette(frame, area, app, &palette),
        Overlay::Provider => draw_provider(frame, area, app, &palette),
        Overlay::ToolDetail { index, scroll } => {
            draw_tool_detail(frame, area, app, index, scroll, &palette)
        }
        Overlay::None => {}
    }
    if app.approval.is_some() {
        draw_approval(frame, area, app, &palette);
    }
    if app.question.is_some() {
        draw_question(frame, area, app, &palette);
    }
}

fn composer_height(app: &App, width: u16) -> u16 {
    let lines = app
        .input
        .lines()
        .count()
        .max(1)
        .max((app.input.len() / width.saturating_sub(4).max(1) as usize).min(6));
    (lines as u16 + 2).clamp(3, 7)
}

fn rounded_block(title: Line<'static>, border: ratatui::style::Color) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_set(border::ROUNDED)
        .border_style(Style::default().fg(border))
        .title(title)
}

fn draw_boot(frame: &mut Frame, app: &App, palette: &Palette, area: Rect) {
    frame.render_widget(Clear, area);
    let logo = logo_lines(SMALL_LOGO, palette, None);
    let mut lines: Vec<Line> = logo;
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "TASK CODE",
        Style::default().fg(palette.fg).add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(Span::styled(
        "Reads your code, plans, edits, verifies.",
        Style::default().fg(palette.dim),
    )));
    let pct = ((app.anim.boot_elapsed_ms as f32 / crate::anim::BOOT_MS as f32).clamp(0.0, 1.0)
        * 100.0) as u8;
    lines.push(Line::from(Span::styled(
        format!("{}  press any key to skip", progress_bar(pct, 14)),
        Style::default().fg(palette.subtle),
    )));
    let height = lines.len() as u16;
    let rect = Rect {
        x: area.x,
        y: area.y + area.height.saturating_sub(height) / 2,
        width: area.width,
        height: height.min(area.height),
    };
    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center), rect);
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App, p: &Palette) {
    if area.height == 0 || area.width < 8 {
        return;
    }
    let s = &app.status;
    if !app.show_status {
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    " ◆ ",
                    Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    "TASK CODE",
                    Style::default().fg(p.fg).add_modifier(Modifier::BOLD),
                ),
            ])),
            area,
        );
        return;
    }
    let mode_color = match s.mode {
        Mode::Plan => p.tool,
        Mode::Ask => p.warn,
        Mode::AutoEdit => p.success,
        Mode::FullAuto => p.error,
    };

    // Right-aligned metrics: mode · model · context bar · cost
    let ctx = s.context_pct.min(100);
    let filled = ((ctx as usize * 8) + 50) / 100;
    let bar = format!("{}{}", "█".repeat(filled), "░".repeat(8 - filled));
    let mut right = vec![
        Span::styled(
            format!(" {} ", s.mode.as_str()),
            Style::default()
                .fg(mode_color)
                .bg(p.surface_alt)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" ", Style::default()),
        Span::styled(fit(&s.model, 28), Style::default().fg(p.fg)),
        Span::styled("  ", Style::default()),
        Span::styled(
            bar,
            Style::default().fg(if ctx >= 80 { p.warn } else { p.accent }),
        ),
        Span::styled(format!(" {}%", ctx), Style::default().fg(p.muted)),
        Span::styled("  ", Style::default()),
        Span::styled(format!("${:.4}", s.cost_usd), Style::default().fg(p.dim)),
    ];
    if app.busy {
        right.push(Span::styled(
            format!("  {} working", app.anim.thinking()),
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
        ));
    }

    let right_width: usize = right.iter().map(|s| s.width()).sum();
    let left_max = (area.width as usize).saturating_sub(right_width + 2);
    let mut left = vec![
        Span::styled(
            " ◆ ",
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "TASK CODE",
            Style::default().fg(p.fg).add_modifier(Modifier::BOLD),
        ),
    ];
    if let Some(branch) = &s.branch {
        if left_max > 16 {
            left.push(Span::styled("  ", Style::default()));
            left.push(Span::styled(
                fit(&format!("⎇ {branch}"), left_max.saturating_sub(14)),
                Style::default().fg(p.muted),
            ));
        }
    }
    let left_width: usize = left.iter().map(|s| s.width()).sum();
    let pad = (area.width as usize).saturating_sub(left_width + right_width);
    let mut spans = left;
    spans.push(Span::raw(" ".repeat(pad)));
    spans.extend(right);
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_chat(frame: &mut Frame, area: Rect, app: &App, p: &Palette) {
    if area.height == 0 || area.width < 4 {
        return;
    }
    let mut lines: Vec<Line<'static>> = Vec::new();
    if app.entries.is_empty() {
        push_welcome(&mut lines, app, p);
    } else {
        for entry in &app.entries {
            push_entry(&mut lines, entry, app, p);
        }
    }
    if app.busy {
        let elapsed = app
            .busy_elapsed()
            .map(|d| format!("{}s", d.as_secs().max(1)))
            .unwrap_or_default();
        let note = if app.note.is_empty() {
            "Thinking".to_string()
        } else {
            app.note.clone()
        };
        let streamed = if app.stream_chars > 0 {
            format!(" · ↓ {} chars", app.stream_chars)
        } else {
            String::new()
        };
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {} ", app.anim.thinking()),
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(
                    "{note}…{streamed}{}",
                    if elapsed.is_empty() {
                        String::new()
                    } else {
                        format!(" · {elapsed}")
                    }
                ),
                Style::default().fg(p.accent),
            ),
            Span::styled("  ·  Esc to interrupt", Style::default().fg(p.subtle)),
        ]));
    }

    let total = wrapped_line_count(&lines, area.width);
    let visible = area.height as usize;
    let max_scroll = total.saturating_sub(visible);
    let offset = max_scroll.saturating_sub(app.scroll.min(max_scroll));
    let show_scrollbar = max_scroll > 0;
    let text_width = if show_scrollbar {
        area.width.saturating_sub(1)
    } else {
        area.width
    };

    let paragraph = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((offset.min(u16::MAX as usize) as u16, 0));
    frame.render_widget(
        paragraph,
        Rect {
            width: text_width,
            ..area
        },
    );

    if show_scrollbar {
        let mut state = ScrollbarState::new(max_scroll).position(offset);
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(None)
                .end_symbol(None)
                .thumb_symbol("▓")
                .track_symbol(Some("░"))
                .thumb_style(Style::default().fg(p.border_focus))
                .track_style(Style::default().fg(p.subtle)),
            area,
            &mut state,
        );
        if app.scroll > 0 {
            let badge = format!(" ↑ {} lines below ", app.scroll.min(9999));
            let rect = Rect {
                x: area.x + area.width.saturating_sub(badge.len() as u16 + 2),
                y: area.y,
                width: badge.len() as u16,
                height: 1,
            };
            frame.render_widget(
                Paragraph::new(Span::styled(
                    badge,
                    Style::default().fg(p.accent).bg(p.surface),
                )),
                rect,
            );
        }
    }
}

fn push_welcome(lines: &mut Vec<Line<'static>>, app: &App, p: &Palette) {
    for l in logo_lines(SMALL_LOGO, p, None) {
        lines.push(l);
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  Ask TASK CODE to build, fix, review or explain code.",
        Style::default().fg(p.fg).add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(vec![
        Span::styled("  ", Style::default()),
        Span::styled(
            "❯",
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" Type ", Style::default().fg(p.dim)),
        Span::styled("/help", Style::default().fg(p.accent)),
        Span::styled(" for commands, ", Style::default().fg(p.dim)),
        Span::styled("@", Style::default().fg(p.accent)),
        Span::styled(" to reference files, ", Style::default().fg(p.dim)),
        Span::styled("Ctrl+P", Style::default().fg(p.accent)),
        Span::styled(" for the command palette.", Style::default().fg(p.dim)),
    ]));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        format!("  {}  Ready · {}", app.anim.mascot(), app.status.model),
        Style::default().fg(p.subtle),
    )));
}

fn push_entry(
    lines: &mut Vec<Line<'static>>,
    entry: &crate::app::ChatEntry,
    app: &App,
    p: &Palette,
) {
    match entry.kind {
        EntryKind::User => {
            lines.push(Line::from(""));
            let prefix = Span::styled(
                entry_prefix(EntryKind::User),
                Style::default().fg(p.user).add_modifier(Modifier::BOLD),
            );
            let base = Style::default().fg(p.fg).add_modifier(Modifier::BOLD);
            let mut first = true;
            for raw in entry.text.lines() {
                let mut spans = Vec::new();
                if first {
                    spans.push(prefix.clone());
                    first = false;
                } else {
                    spans.push(Span::raw("  "));
                }
                spans.extend(inline_spans(raw, p, base, 0));
                lines.push(Line::from(spans));
            }
        }
        EntryKind::Assistant => {
            lines.push(Line::from(""));
            let prefix = Span::styled(
                entry_prefix(EntryKind::Assistant),
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            );
            if entry.text.trim().is_empty() && !entry.done {
                lines.push(Line::from(vec![
                    prefix,
                    Span::styled(
                        format!("{} thinking…", app.anim.spinner()),
                        Style::default().fg(p.muted),
                    ),
                ]));
            } else {
                let md = render_markdown(&entry.text, p);
                for (i, l) in md.into_iter().enumerate() {
                    if l.width() == 0 {
                        lines.push(Line::from(""));
                        continue;
                    }
                    let mut spans = Vec::new();
                    if i == 0 {
                        spans.push(prefix.clone());
                    } else {
                        spans.push(Span::raw("  "));
                    }
                    spans.extend(l.spans);
                    lines.push(Line::from(spans));
                }
                if !entry.done {
                    lines.push(Line::from(vec![
                        Span::raw("  "),
                        Span::styled("▍", Style::default().fg(p.accent)),
                    ]));
                }
            }
        }
        EntryKind::Tool => {
            push_tool_entry(lines, entry, app, p);
        }
        EntryKind::Info => {
            for raw in entry.text.lines() {
                lines.push(Line::from(vec![
                    Span::styled("· ", Style::default().fg(p.accent)),
                    Span::styled(raw.to_string(), Style::default().fg(p.muted)),
                ]));
            }
        }
        EntryKind::Error => {
            lines.push(Line::from(""));
            for raw in entry.text.lines() {
                lines.push(Line::from(vec![
                    Span::styled(
                        "✗ ",
                        Style::default().fg(p.error).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(raw.to_string(), Style::default().fg(p.error)),
                ]));
            }
        }
    }
}

fn push_tool_entry(
    lines: &mut Vec<Line<'static>>,
    entry: &crate::app::ChatEntry,
    app: &App,
    p: &Palette,
) {
    let Some(meta) = &entry.tool else {
        lines.push(Line::from(Span::styled(
            format!("● {}", entry.text),
            Style::default().fg(p.tool),
        )));
        return;
    };
    if let Some(file) = &meta.file {
        push_file_tool_entry(lines, meta, file, app, p);
        return;
    }
    let (status_glyph, status_color) = match meta.status {
        ToolStatus::Running => (app.anim.spinner(), p.accent),
        ToolStatus::Success => ("✓", p.success),
        ToolStatus::Error => ("✗", p.error),
    };
    let duration = meta
        .duration_ms
        .map(|ms| {
            if ms < 1000 {
                format!("{ms}ms")
            } else {
                format!("{:.1}s", ms as f64 / 1000.0)
            }
        })
        .unwrap_or_default();

    let mut head = vec![
        Span::styled(
            entry_prefix(EntryKind::Tool),
            Style::default().fg(p.tool).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            meta.name.clone(),
            Style::default().fg(p.fg).add_modifier(Modifier::BOLD),
        ),
    ];
    if !meta.summary.is_empty() {
        head.push(Span::styled(
            format!("({})", fit(&meta.summary, 60)),
            Style::default().fg(p.muted),
        ));
    }
    head.push(Span::styled(
        format!("  {status_glyph} {duration}"),
        Style::default().fg(status_color),
    ));
    lines.push(Line::from(head));

    if !meta.output.is_empty() {
        let (preview_lines, total) = preview(&meta.output, 3, 180);
        let color = if meta.status == ToolStatus::Error {
            p.error
        } else {
            p.dim
        };
        for l in &preview_lines {
            lines.push(Line::from(vec![
                Span::styled("  │ ", Style::default().fg(p.subtle)),
                Span::styled(l.clone(), Style::default().fg(color)),
            ]));
        }
        if total > preview_lines.len() {
            let extra = total - preview_lines.len();
            lines.push(Line::from(vec![
                Span::styled("  │ ", Style::default().fg(p.subtle)),
                Span::styled(
                    format!("… {extra} more lines · Enter to inspect"),
                    Style::default().fg(p.accent),
                ),
            ]));
        }
    } else if meta.status == ToolStatus::Running {
        lines.push(Line::from(Span::styled(
            "  │ running…",
            Style::default().fg(p.subtle),
        )));
    }
}

fn tool_duration(meta: &crate::app::ToolMeta) -> String {
    meta.duration_ms
        .map(|ms| {
            if ms < 1000 {
                format!("{ms}ms")
            } else {
                format!("{:.1}s", ms as f64 / 1000.0)
            }
        })
        .unwrap_or_default()
}

fn diff_gutter(line: &DiffLine, width: usize) -> String {
    match line.number() {
        Some(n) => format!("{n:>width$} "),
        None => " ".repeat(width + 1),
    }
}

/// Push one colored diff line (`+`/`-`/context) used by tool cards, approval
/// prompts and the tool detail overlay.
fn push_diff_line(
    lines: &mut Vec<Line<'static>>,
    line: &DiffLine,
    indent: &str,
    p: &Palette,
    cursor: bool,
) {
    let (color, marker_color) = match line.kind {
        DiffKind::Add => (p.success, p.success),
        DiffKind::Remove => (p.error, p.error),
        DiffKind::Context => (p.dim, p.subtle),
    };
    let mut spans = vec![
        Span::styled(indent.to_string(), Style::default().fg(p.subtle)),
        Span::styled(diff_gutter(line, 4), Style::default().fg(p.subtle)),
        Span::styled(
            format!("{} ", line.marker()),
            Style::default()
                .fg(marker_color)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(line.text.clone(), Style::default().fg(color)),
    ];
    if cursor {
        spans.push(Span::styled(
            "▍",
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
        ));
    }
    lines.push(Line::from(spans));
}

fn push_file_tool_entry(
    lines: &mut Vec<Line<'static>>,
    meta: &crate::app::ToolMeta,
    file: &FileMeta,
    app: &App,
    p: &Palette,
) {
    let (status_glyph, status_color) = match meta.status {
        ToolStatus::Running => (app.anim.thinking(), p.accent),
        ToolStatus::Success => ("✓", p.success),
        ToolStatus::Error => ("✗", p.error),
    };
    let label = match file.action {
        FileAction::Create => "Write",
        FileAction::Update => "Update",
    };
    let head = vec![
        Span::styled(
            entry_prefix(EntryKind::Tool),
            Style::default().fg(p.tool).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            label.to_string(),
            Style::default().fg(p.fg).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("({})", fit(&file.path, 60)),
            Style::default().fg(p.accent),
        ),
        Span::styled(
            format!("  {status_glyph} {}", tool_duration(meta)),
            Style::default().fg(status_color),
        ),
    ];
    lines.push(Line::from(head));

    if meta.status == ToolStatus::Error {
        let (preview_lines, total) = preview(&meta.output, 4, 180);
        for l in &preview_lines {
            lines.push(Line::from(vec![
                Span::styled("  ⎿  ", Style::default().fg(p.subtle)),
                Span::styled(l.clone(), Style::default().fg(p.error)),
            ]));
        }
        if total > preview_lines.len() {
            lines.push(Line::from(vec![
                Span::styled("     ", Style::default().fg(p.subtle)),
                Span::styled(
                    format!(
                        "… {} more lines · Enter to inspect",
                        total - preview_lines.len()
                    ),
                    Style::default().fg(p.accent),
                ),
            ]));
        }
        return;
    }

    let total = file.total_lines();
    let visible = file.visible_lines(&app.anim);
    let revealed = file.is_fully_revealed(&app.anim);
    let shown = visible.min(FILE_PREVIEW_LINES).min(total);

    if !revealed {
        let pct = (visible * 100).checked_div(total).unwrap_or(100).min(100) as u8;
        let verb = match file.action {
            FileAction::Create => "Creating file",
            FileAction::Update => "Updating file",
        };
        lines.push(Line::from(vec![
            Span::styled("  ⎿  ", Style::default().fg(p.subtle)),
            Span::styled(
                format!("{verb}… {visible}/{total} lines  "),
                Style::default().fg(p.accent),
            ),
            Span::styled(progress_bar(pct, 10), Style::default().fg(p.subtle)),
        ]));
    } else {
        let summary = match file.action {
            FileAction::Create => {
                if file.additions == 0 {
                    "Created empty file".to_string()
                } else {
                    format!("Created {} line(s) · +{}", file.additions, file.additions)
                }
            }
            FileAction::Update => format!(
                "Updated {} · +{} -{}",
                fit(&file.path, 44),
                file.additions,
                file.deletions
            ),
        };
        lines.push(Line::from(vec![
            Span::styled("  ⎿  ", Style::default().fg(p.subtle)),
            Span::styled(summary, Style::default().fg(p.fg)),
        ]));
    }

    let animating = !revealed || meta.status == ToolStatus::Running;
    for (i, line) in file.diff.iter().take(shown).enumerate() {
        let is_last = i + 1 == shown;
        push_diff_line(lines, line, "     ", p, animating && is_last);
    }
    if revealed && total > shown {
        lines.push(Line::from(vec![
            Span::styled("     ", Style::default().fg(p.subtle)),
            Span::styled(
                format!("… {} more lines · Enter to inspect", total - shown),
                Style::default().fg(p.accent),
            ),
        ]));
    }
}

fn draw_todos(frame: &mut Frame, area: Rect, app: &App, p: &Palette) {
    let done = app.todos.iter().filter(|t| t.status == "completed").count();
    let total = app.todos.len().max(1);
    let pct = ((done * 100) / total) as u8;
    let title = Line::from(vec![
        Span::styled(
            " Todos ",
            Style::default().fg(p.fg).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{done}/{} ", app.todos.len()),
            Style::default().fg(p.muted),
        ),
    ]);
    let block = rounded_block(title, p.border);
    let mut lines = vec![
        Line::from(Span::styled(
            progress_bar(pct, 18),
            Style::default().fg(p.accent),
        )),
        Line::from(""),
    ];
    for item in &app.todos {
        let (mark, color) = match item.status.as_str() {
            "completed" => ("✓", p.success),
            "in_progress" => ("◉", p.warn),
            _ => ("○", p.subtle),
        };
        lines.push(Line::from(vec![
            Span::styled(format!("{mark} "), Style::default().fg(color)),
            Span::styled(
                fit(&item.content, 24),
                Style::default().fg(if item.status == "completed" {
                    p.muted
                } else {
                    p.fg
                }),
            ),
        ]));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block),
        area,
    );
}

fn draw_status_line(frame: &mut Frame, area: Rect, app: &App, p: &Palette) {
    if area.height == 0 {
        return;
    }
    let mut left = Vec::new();
    if let Some(toast) = &app.toast {
        left.push(Span::styled(
            if toast.is_error { "✗ " } else { "✓ " },
            Style::default().fg(if toast.is_error { p.error } else { p.success }),
        ));
        left.push(Span::styled(
            fit(&toast.message, area.width as usize / 2),
            Style::default().fg(if toast.is_error { p.error } else { p.fg }),
        ));
    } else if app.busy {
        left.push(Span::styled(
            format!(
                "{} {}",
                app.anim.thinking(),
                if app.note.is_empty() {
                    "thinking"
                } else {
                    &app.note
                }
            ),
            Style::default().fg(p.accent),
        ));
        left.push(Span::styled(
            "  ·  Esc to cancel",
            Style::default().fg(p.subtle),
        ));
    } else {
        let tokens = format!(
            "↑ {} ↓ {} · {} tokens",
            app.status.input_tokens,
            app.status.output_tokens,
            token_k(app.status.input_tokens + app.status.output_tokens)
        );
        left.push(Span::styled("· ", Style::default().fg(p.accent)));
        left.push(Span::styled(tokens, Style::default().fg(p.subtle)));
    }
    let mut right = Vec::new();
    if app.scroll > 0 {
        right.push(Span::styled(
            format!("↑ {} lines · PgDn ", app.scroll.min(9999)),
            Style::default().fg(p.accent),
        ));
    }
    right.push(Span::styled(
        format!("{} ", app.theme.name()),
        Style::default().fg(p.subtle),
    ));
    let left_w: usize = left.iter().map(|s| s.width()).sum();
    let right_w: usize = right.iter().map(|s| s.width()).sum();
    let pad = (area.width as usize).saturating_sub(left_w + right_w);
    left.push(Span::raw(" ".repeat(pad)));
    left.extend(right);
    frame.render_widget(Paragraph::new(Line::from(left)), area);
}

fn token_k(n: u32) -> String {
    if n >= 1000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

fn draw_composer(frame: &mut Frame, area: Rect, app: &App, p: &Palette) {
    if area.height == 0 {
        return;
    }
    let title = if app.note.is_empty() {
        Line::from(vec![
            Span::styled(
                " ❯ ",
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled("Message", Style::default().fg(p.muted)),
        ])
    } else {
        Line::from(Span::styled(
            format!(" {} ", app.note),
            Style::default().fg(p.accent),
        ))
    };
    let border = if app.busy { p.border } else { p.border_focus };
    let block = rounded_block(title, border);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if inner.height == 0 || inner.width == 0 {
        return;
    }
    let chars: Vec<char> = app.input.chars().collect();
    let cursor = app.cursor.min(chars.len());
    let (cur_line, cur_col) = cursor_position(&chars, cursor);

    let mut display_lines: Vec<String> = app.input.lines().map(|s| s.to_string()).collect();
    if display_lines.is_empty() {
        display_lines.push(String::new());
    }
    let first_visible = cur_line.saturating_sub(inner.height as usize - 1);
    let visible_lines = &display_lines[first_visible.min(display_lines.len().saturating_sub(1))..];

    if app.input.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                "  Ask anything, / for commands, @ to attach a file…",
                Style::default().fg(p.subtle),
            )),
            inner,
        );
        return;
    }

    let mut lines = Vec::new();
    for (offset, raw) in visible_lines.iter().enumerate() {
        let line_idx = first_visible + offset;
        let prefix = if line_idx == 0 { " ❯ " } else { "   " };
        let mut spans = vec![Span::styled(
            prefix,
            Style::default()
                .fg(if line_idx == 0 { p.accent } else { p.subtle })
                .add_modifier(Modifier::BOLD),
        )];
        let raw_chars: Vec<char> = raw.chars().collect();
        if line_idx == cur_line {
            let col = cur_col.min(raw_chars.len());
            let before: String = raw_chars[..col].iter().collect();
            spans.push(Span::styled(before, Style::default().fg(p.fg)));
            if col < raw_chars.len() {
                spans.push(Span::styled(
                    raw_chars[col].to_string(),
                    Style::default()
                        .fg(p.fg)
                        .bg(p.surface_alt)
                        .add_modifier(Modifier::REVERSED),
                ));
                let after: String = raw_chars[col + 1..].iter().collect();
                spans.push(Span::styled(after, Style::default().fg(p.fg)));
            } else {
                spans.push(Span::styled(" ", Style::default().bg(p.accent)));
            }
        } else {
            spans.push(Span::styled(raw.clone(), Style::default().fg(p.fg)));
        }
        lines.push(Line::from(spans));
    }
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn cursor_position(chars: &[char], cursor: usize) -> (usize, usize) {
    let mut line = 0;
    let mut col = 0;
    for &c in &chars[..cursor] {
        if c == '\n' {
            line += 1;
            col = 0;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn draw_completion(frame: &mut Frame, composer: Rect, app: &App, p: &Palette) {
    let Some(c) = &app.completion else { return };
    let max_items = c.items.len().min(7);
    if max_items == 0 {
        return;
    }
    let height = (max_items + 2) as u16;
    let sidebar = if app.show_todos && !app.todos.is_empty() && composer.width >= 76 {
        32
    } else {
        0
    };
    let width = composer
        .width
        .saturating_sub(2 + sidebar)
        .clamp(24, 72)
        .min(composer.width.saturating_sub(sidebar));
    let y = composer.y.saturating_sub(height + 1);
    let popup = Rect {
        x: composer.x + 1,
        y,
        width,
        height,
    };
    frame.render_widget(Clear, popup);
    let title = match c.kind {
        CompletionKind::Slash => " Commands ",
        CompletionKind::Mention => " Files ",
    };
    let block = rounded_block(
        Line::from(Span::styled(title, Style::default().fg(p.accent))),
        p.border_focus,
    );
    let mut lines = Vec::new();
    for (i, item) in c.items.iter().take(max_items).enumerate() {
        let selected = i == c.selected;
        let prefix = if c.kind == CompletionKind::Slash {
            format!("/{}", item.name)
        } else {
            item.name.clone()
        };
        let mut spans = vec![
            Span::styled(
                if selected { " ❯ " } else { "   " },
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                fit(&prefix, 28),
                Style::default()
                    .fg(if selected { p.accent } else { p.fg })
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  {}", fit(&item.description, 46)),
                Style::default().fg(p.muted),
            ),
        ];
        if selected {
            let used: usize = spans.iter().map(|s| s.width()).sum();
            spans.push(Span::styled(
                " ".repeat((popup.width.saturating_sub(2) as usize).saturating_sub(used)),
                Style::default().bg(p.surface_alt),
            ));
        }
        lines.push(Line::from(spans));
    }
    frame.render_widget(Paragraph::new(lines).block(block), popup);
}

fn draw_hints(frame: &mut Frame, area: Rect, app: &App, p: &Palette) {
    if area.height == 0 {
        return;
    }
    let pairs: &[(&str, &str)] = if app.completion.is_some() {
        &[("Tab", "accept"), ("↑↓", "choose"), ("Esc", "dismiss")]
    } else {
        &[
            ("⏎", "send"),
            ("⇧⏎", "newline"),
            ("/", "commands"),
            ("@", "files"),
            ("!", "bash"),
            ("Ctrl+P", "palette"),
            ("?", "help"),
            ("Ctrl+C", "quit"),
        ]
    };
    let mut spans = Vec::new();
    for (key, label) in pairs {
        spans.push(Span::styled(
            format!(" {key} "),
            Style::default()
                .fg(p.accent)
                .bg(p.surface)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!("{label}  "),
            Style::default().fg(p.subtle),
        ));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_backdrop(frame: &mut Frame, area: Rect, p: &Palette) {
    frame.render_widget(Clear, area);
    frame.render_widget(Block::default().style(Style::default().bg(p.bg)), area);
}

fn modal_rect(area: Rect, pct_w: u16, pct_h: u16) -> Rect {
    let w = (area.width.saturating_mul(pct_w) / 100)
        .min(area.width.saturating_sub(2))
        .max(24)
        .min(area.width);
    let h = (area.height.saturating_mul(pct_h) / 100)
        .min(area.height.saturating_sub(2))
        .max(8)
        .min(area.height);
    Rect {
        x: area.x + (area.width.saturating_sub(w)) / 2,
        y: area.y + (area.height.saturating_sub(h)) / 2,
        width: w,
        height: h,
    }
}

fn draw_help(frame: &mut Frame, area: Rect, app: &App, p: &Palette) {
    let rect = modal_rect(area, 76, 78);
    draw_backdrop(frame, area, p);
    frame.render_widget(Clear, rect);
    let block = rounded_block(
        Line::from(vec![
            Span::styled(
                " Keybindings ",
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled("· Esc to close", Style::default().fg(p.subtle)),
        ]),
        p.border_focus,
    )
    .bg(p.bg);
    let groups: &[(&str, &[(&str, &str)])] = &[
        (
            "COMPOSER",
            &[
                ("Enter", "send message or slash command"),
                ("!command", "run a bash command directly"),
                ("Shift+Enter / Ctrl+J", "insert newline"),
                ("Tab / ↑↓", "accept or browse autocomplete"),
                (
                    "Ctrl+W / Ctrl+U / Ctrl+K",
                    "delete word / line start / line end",
                ),
                ("Alt+← / Alt+→", "move by word"),
                ("↑ / ↓", "command history (empty input)"),
            ],
        ),
        (
            "NAVIGATION",
            &[
                ("PgUp / PgDn / Wheel", "scroll conversation"),
                ("Ctrl+B", "toggle todos sidebar"),
                ("Ctrl+G", "toggle header metrics"),
                ("Enter / Ctrl+O", "inspect last tool output"),
            ],
        ),
        (
            "SESSION",
            &[
                ("Ctrl+P", "command palette"),
                ("Ctrl+L", "clear conversation"),
                ("Ctrl+S", "list saved sessions"),
                ("Ctrl+T", "cycle theme (dark/light/warm/neon/mono)"),
                ("Esc", "cancel running turn or clear input"),
                ("Ctrl+C / Ctrl+D", "quit"),
            ],
        ),
        (
            "APPROVAL",
            &[
                ("y / a / n", "approve once / always / deny"),
                ("← → Enter", "choose an approval option"),
            ],
        ),
    ];
    let mut lines = Vec::new();
    for (title, items) in groups {
        lines.push(Line::from(Span::styled(
            format!("  {title}"),
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
        )));
        for (key, desc) in *items {
            lines.push(Line::from(vec![
                Span::raw("    "),
                Span::styled(
                    format!("{key:<26}"),
                    Style::default().fg(p.fg).add_modifier(Modifier::BOLD),
                ),
                Span::styled(*desc, Style::default().fg(p.dim)),
            ]));
        }
        lines.push(Line::from(""));
    }
    let inner_h = rect.height.saturating_sub(2) as usize;
    let max_scroll = lines.len().saturating_sub(inner_h);
    frame.render_widget(
        Paragraph::new(lines).block(block).scroll((
            app.help_scroll.min(max_scroll).min(u16::MAX as usize) as u16,
            0,
        )),
        rect,
    );
}

fn draw_palette(frame: &mut Frame, area: Rect, app: &App, p: &Palette) {
    let rect = modal_rect(area, 68, 62);
    draw_backdrop(frame, area, p);
    frame.render_widget(Clear, rect);
    let block = rounded_block(
        Line::from(Span::styled(
            " Command Palette ",
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
        )),
        p.border_focus,
    )
    .bg(p.bg);
    let items = app.palette_items();
    let mut lines = vec![
        Line::from(vec![
            Span::styled(
                " ❯ ",
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                if app.palette_query.is_empty() {
                    "Type a command…".to_string()
                } else {
                    app.palette_query.clone()
                },
                Style::default().fg(if app.palette_query.is_empty() {
                    p.subtle
                } else {
                    p.fg
                }),
            ),
        ]),
        Line::from(""),
    ];
    for (i, item) in items.iter().take(20).enumerate() {
        let selected = i == app.palette_selected;
        let name = format!("  /{:<18}", item.name);
        lines.push(Line::from(vec![
            Span::styled(
                fit(&name, 22),
                Style::default()
                    .fg(if selected { p.accent } else { p.fg })
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                fit(&item.description, rect.width.saturating_sub(26) as usize),
                Style::default().fg(if selected { p.fg } else { p.muted }),
            ),
        ]));
    }
    if items.is_empty() {
        lines.push(Line::from(Span::styled(
            "  No matching commands.",
            Style::default().fg(p.muted),
        )));
    }
    frame.render_widget(Paragraph::new(lines).block(block), rect);
}

fn fmt_cost(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        let text = format!("{value:.4}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn draw_provider(frame: &mut Frame, area: Rect, app: &App, p: &Palette) {
    let rect = modal_rect(area, 90, 88);
    draw_backdrop(frame, area, p);
    frame.render_widget(Clear, rect);
    match app.provider_ui.screen {
        ProviderScreen::List => draw_provider_list(frame, rect, app, p),
        ProviderScreen::Form => draw_provider_form(frame, rect, app, p),
    }
}

fn provider_detail_lines(entry: &ProviderEntry, p: &Palette) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(Span::styled(
            entry.label.clone(),
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            entry.description.clone(),
            Style::default().fg(p.dim),
        )),
        Line::from(""),
    ];
    let kv = |label: &'static str, value: String, style: Style| -> Line<'static> {
        Line::from(vec![
            Span::styled(format!(" {label:<12}"), Style::default().fg(p.subtle)),
            Span::styled(value, style),
        ])
    };
    let status = if entry.active {
        "● active"
    } else {
        "○ available"
    };
    lines.push(kv(
        "Status",
        status.into(),
        Style::default()
            .fg(if entry.active { p.success } else { p.muted })
            .add_modifier(Modifier::BOLD),
    ));
    lines.push(kv(
        "API style",
        entry.api_style.clone(),
        Style::default().fg(p.fg),
    ));
    lines.push(kv(
        "Base URL",
        entry.base_url.clone(),
        Style::default().fg(p.link),
    ));
    lines.push(kv("Model", entry.model.clone(), Style::default().fg(p.fg)));
    if entry.default_model != entry.model {
        lines.push(kv(
            "Default",
            entry.default_model.clone(),
            Style::default().fg(p.muted),
        ));
    }
    lines.push(kv(
        "API key env",
        entry.api_key_env.clone(),
        Style::default().fg(p.fg),
    ));
    let key_text = match entry.key_source.as_str() {
        "env" => "found in environment".to_string(),
        "saved" => "saved in credentials.toml".to_string(),
        _ if entry.requires_key => "missing — add a key to use this provider".to_string(),
        _ => "not required".to_string(),
    };
    let key_style = if entry.has_key() || !entry.requires_key {
        Style::default().fg(p.success)
    } else {
        Style::default().fg(p.warn)
    };
    lines.push(kv("API key", key_text, key_style));
    lines.push(kv(
        "Context",
        format!("{} tokens", entry.context_tokens),
        Style::default().fg(p.fg),
    ));
    lines.push(kv(
        "Cost",
        format!(
            "${} in / ${} out per MTok",
            fmt_cost(entry.input_cost_per_mtok),
            fmt_cost(entry.output_cost_per_mtok)
        ),
        Style::default().fg(p.muted),
    ));
    lines.push(Line::from(""));
    let hint = if entry.custom {
        " Enter to edit · t to test"
    } else {
        " Enter to configure · t to test"
    };
    lines.push(Line::from(Span::styled(
        hint,
        Style::default().fg(p.subtle),
    )));
    lines
}

fn draw_provider_list(frame: &mut Frame, rect: Rect, app: &App, p: &Palette) {
    let ui = &app.provider_ui;
    let block = rounded_block(
        Line::from(vec![
            Span::styled(
                " Provider Manager ",
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled("· Esc to close", Style::default().fg(p.subtle)),
        ]),
        p.border_focus,
    )
    .bg(p.bg);
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let chunks = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(4),
        Constraint::Length(1),
    ])
    .split(inner);

    let active = ui.entries.iter().find(|e| e.active);
    let header_line = match active {
        Some(entry) => Line::from(vec![
            Span::styled(" Active  ", Style::default().fg(p.subtle)),
            Span::styled(
                format!("{} · {}", entry.label, entry.model),
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("   {} provider(s) available", ui.entries.len()),
                Style::default().fg(p.subtle),
            ),
        ]),
        None => Line::from(Span::styled(
            " No active provider selected",
            Style::default().fg(p.warn),
        )),
    };
    frame.render_widget(Paragraph::new(vec![header_line, Line::from("")]), chunks[0]);

    let cols = Layout::horizontal([
        Constraint::Percentage(44),
        Constraint::Length(2),
        Constraint::Min(20),
    ])
    .split(chunks[1]);

    let mut lines: Vec<Line> = Vec::new();
    let mut selected_line = 0usize;
    for (index, entry) in ui.entries.iter().enumerate() {
        let selected = index == ui.selected;
        if selected {
            selected_line = lines.len();
        }
        let marker = if entry.active { " ◆ " } else { "   " };
        let badge = if entry.has_key() {
            "key ✓"
        } else if entry.requires_key {
            "key —"
        } else {
            "no key"
        };
        let badge_style = if entry.has_key() || !entry.requires_key {
            Style::default().fg(p.success)
        } else {
            Style::default().fg(p.warn)
        };
        let name_style = if selected {
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(p.fg).add_modifier(Modifier::BOLD)
        };
        let row_style = if selected {
            Style::default().bg(p.surface_alt)
        } else {
            Style::default()
        };
        lines.push(
            Line::from(vec![
                Span::styled(marker, Style::default().fg(p.accent)),
                Span::styled(
                    fit(&entry.label, cols[0].width.saturating_sub(13) as usize),
                    name_style,
                ),
                Span::raw(" "),
                Span::styled(badge, badge_style),
            ])
            .style(row_style),
        );
        let sub = format!("     {} · {}", entry.model, entry.base_url);
        lines.push(
            Line::from(Span::styled(
                fit(&sub, cols[0].width.saturating_sub(1) as usize),
                Style::default().fg(if selected { p.fg } else { p.muted }),
            ))
            .style(row_style),
        );
    }
    let add_selected = ui.is_add_row();
    if add_selected {
        selected_line = lines.len();
    }
    lines.push(Line::from(Span::styled(
        "   + Add OpenAI-compatible provider…",
        if add_selected {
            Style::default()
                .fg(p.accent)
                .add_modifier(Modifier::BOLD)
                .bg(p.surface_alt)
        } else {
            Style::default().fg(p.accent)
        },
    )));
    let visible = cols[0].height as usize;
    let max_scroll = lines.len().saturating_sub(visible);
    let scroll = selected_line.saturating_sub(visible / 2).min(max_scroll);
    frame.render_widget(
        Paragraph::new(lines).scroll((scroll.min(u16::MAX as usize) as u16, 0)),
        cols[0],
    );

    let detail_lines = if let Some(entry) = ui.selected_entry() {
        provider_detail_lines(entry, p)
    } else {
        vec![
            Line::from(Span::styled(
                " Custom OpenAI-compatible endpoint",
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from(Span::styled(
                " Works with vLLM, LM Studio, llama.cpp, LiteLLM, gateways",
                Style::default().fg(p.dim),
            )),
            Line::from(Span::styled(
                " and any server exposing /v1/chat/completions.",
                Style::default().fg(p.dim),
            )),
            Line::from(""),
            Line::from(Span::styled(
                " Press Enter to enter: name, base URL, model, API key.",
                Style::default().fg(p.fg),
            )),
        ]
    };
    frame.render_widget(
        Paragraph::new(detail_lines).wrap(Wrap { trim: false }),
        cols[2],
    );

    let footer = match &ui.test {
        Some(ProviderTestState::Running) => Line::from(Span::styled(
            " … testing connection…",
            Style::default().fg(p.warn),
        )),
        Some(ProviderTestState::Passed(msg)) => Line::from(Span::styled(
            format!(" ✓ {msg}"),
            Style::default().fg(p.success),
        )),
        Some(ProviderTestState::Failed(msg)) => Line::from(Span::styled(
            format!(" ✗ {msg}"),
            Style::default().fg(p.error),
        )),
        None => Line::from(Span::styled(
            " ↑↓ select · ⏎ configure · a add OpenAI-compatible · t test connection · Esc close",
            Style::default().fg(p.subtle),
        )),
    };
    frame.render_widget(Paragraph::new(footer), chunks[2]);
}

fn draw_provider_form(frame: &mut Frame, rect: Rect, app: &App, p: &Palette) {
    let Some(form) = &app.provider_ui.form else {
        return;
    };
    let title_text = if form.custom && form.original_kind.is_empty() {
        " Add OpenAI-compatible provider ".to_string()
    } else {
        format!(" Configure {} ", form.field(FIELD_KIND))
    };
    let block = rounded_block(
        Line::from(vec![
            Span::styled(
                title_text,
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled("· Esc back", Style::default().fg(p.subtle)),
        ]),
        p.border_focus,
    )
    .bg(p.bg);
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let chunks = Layout::vertical([
        Constraint::Length(FIELD_LABELS.len() as u16 + 1),
        Constraint::Min(2),
        Constraint::Length(1),
    ])
    .split(inner);

    let mut lines: Vec<Line> = Vec::new();
    for (i, label) in FIELD_LABELS.iter().enumerate() {
        let focused = form.focus == i;
        let editable = form.editable(i);
        let row_style = if focused {
            Style::default().bg(p.surface_alt)
        } else {
            Style::default()
        };
        let label_style = if focused {
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD)
        } else if editable {
            Style::default().fg(p.dim)
        } else {
            Style::default().fg(p.subtle)
        };
        let mut spans = vec![Span::styled(format!("  {label:<15} "), label_style)];
        if i == FIELD_API_KEY {
            let typed = form.field(i);
            if focused {
                if typed.is_empty() {
                    let hint = if form.has_stored_key {
                        "••••••••  stored — type to replace"
                    } else {
                        "type API key…"
                    };
                    spans.push(Span::styled(
                        "▏",
                        Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
                    ));
                    spans.push(Span::styled(
                        hint.to_string(),
                        Style::default().fg(p.subtle),
                    ));
                } else {
                    let chars = typed.chars().count();
                    let cursor = form.cursor.min(chars);
                    spans.push(Span::styled("•".repeat(cursor), Style::default().fg(p.fg)));
                    spans.push(Span::styled(
                        "▏",
                        Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
                    ));
                    spans.push(Span::styled(
                        "•".repeat(chars - cursor),
                        Style::default().fg(p.fg),
                    ));
                }
            } else if !typed.is_empty() {
                spans.push(Span::styled(
                    format!("{}  (new key)", "•".repeat(typed.chars().count().min(12))),
                    Style::default().fg(p.fg),
                ));
            } else if form.has_stored_key {
                let source = if form.key_source == "env" {
                    "from environment"
                } else {
                    "saved"
                };
                spans.push(Span::styled(
                    format!("••••••••  ({source})"),
                    Style::default().fg(p.success),
                ));
            } else {
                spans.push(Span::styled(
                    if form.requires_key {
                        "(not set)"
                    } else {
                        "(optional)"
                    }
                    .to_string(),
                    Style::default().fg(if form.requires_key { p.warn } else { p.subtle }),
                ));
            }
        } else {
            let value = form.field(i);
            if !editable {
                spans.push(Span::styled(
                    format!("{value}  (built-in)"),
                    Style::default().fg(p.muted),
                ));
            } else if focused {
                let byte = form.cursor_byte();
                let (before, after) = value.split_at(byte);
                spans.push(Span::styled(before.to_string(), Style::default().fg(p.fg)));
                spans.push(Span::styled(
                    "▏",
                    Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
                ));
                spans.push(Span::styled(after.to_string(), Style::default().fg(p.fg)));
            } else if value.is_empty() {
                let placeholder = if i == FIELD_BASE_URL {
                    if form.custom {
                        "https://api.example.com/v1"
                    } else {
                        "(preset default)"
                    }
                } else if i == FIELD_MODEL {
                    "taskcode-default"
                } else if i == FIELD_API_KEY_ENV {
                    "(preset default)"
                } else if i == FIELD_CONTEXT {
                    "200000"
                } else if i == FIELD_INPUT_COST || i == FIELD_OUTPUT_COST {
                    "0"
                } else {
                    ""
                };
                spans.push(Span::styled(
                    placeholder.to_string(),
                    Style::default().fg(p.subtle),
                ));
            } else {
                spans.push(Span::styled(value.to_string(), Style::default().fg(p.fg)));
            }
        }
        lines.push(Line::from(spans).style(row_style));
    }
    frame.render_widget(Paragraph::new(lines), chunks[0]);

    let status_lines = if let Some(error) = &form.error {
        vec![Line::from(Span::styled(
            format!(" ✗ {error}"),
            Style::default().fg(p.error),
        ))]
    } else if let Some(test) = &form.test {
        match test {
            ProviderTestState::Running => vec![Line::from(Span::styled(
                " … testing connection…",
                Style::default().fg(p.warn),
            ))],
            ProviderTestState::Passed(msg) => vec![Line::from(Span::styled(
                format!(" ✓ {msg}"),
                Style::default().fg(p.success),
            ))],
            ProviderTestState::Failed(msg) => vec![Line::from(Span::styled(
                format!(" ✗ {msg}"),
                Style::default().fg(p.error),
            ))],
        }
    } else {
        vec![Line::from(Span::styled(
            " Saved to ~/.taskcode/config.toml and activated immediately.",
            Style::default().fg(p.subtle),
        ))]
    };
    frame.render_widget(
        Paragraph::new(status_lines).wrap(Wrap { trim: false }),
        chunks[1],
    );

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " Tab/↑↓ field · Ctrl+S save & activate · Ctrl+T test · Esc back",
            Style::default().fg(p.subtle),
        ))),
        chunks[2],
    );
}

fn draw_tool_detail(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    index: usize,
    scroll: usize,
    p: &Palette,
) {
    let Some(entry) = app.entries.get(index) else {
        return;
    };
    let Some(meta) = &entry.tool else {
        return;
    };
    let rect = modal_rect(area, 82, 76);
    draw_backdrop(frame, area, p);
    frame.render_widget(Clear, rect);
    let title = Line::from(vec![
        Span::styled(
            format!(" {} ", meta.name),
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
        ),
        Span::styled(fit(&meta.summary, 48), Style::default().fg(p.muted)),
    ]);
    let block = rounded_block(title, p.border_focus).bg(p.bg);
    let mut lines = vec![
        Line::from(vec![
            Span::styled("status ", Style::default().fg(p.subtle)),
            Span::styled(
                match meta.status {
                    ToolStatus::Running => "running",
                    ToolStatus::Success => "success",
                    ToolStatus::Error => "failed",
                },
                Style::default().fg(match meta.status {
                    ToolStatus::Running => p.accent,
                    ToolStatus::Success => p.success,
                    ToolStatus::Error => p.error,
                }),
            ),
            Span::styled(
                format!(
                    "  ·  {}",
                    meta.duration_ms
                        .map(|ms| format!("{ms} ms"))
                        .unwrap_or_else(|| "—".into())
                ),
                Style::default().fg(p.subtle),
            ),
        ]),
        Line::from(""),
    ];
    if let Some(file) = &meta.file {
        let label = match file.action {
            FileAction::Create => "Create",
            FileAction::Update => "Update",
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!("{label} "),
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled(file.path.clone(), Style::default().fg(p.fg)),
            Span::styled(
                format!("  +{} -{}", file.additions, file.deletions),
                Style::default().fg(p.muted),
            ),
        ]));
        lines.push(Line::from(""));
        for line in &file.diff {
            push_diff_line(&mut lines, line, "", p, false);
        }
        if !meta.output.is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "output",
                Style::default().fg(p.subtle).add_modifier(Modifier::BOLD),
            )));
        }
    }
    if meta.output.is_empty() && meta.file.is_none() {
        lines.push(Line::from(Span::styled(
            "No output captured.",
            Style::default().fg(p.muted),
        )));
    } else if !meta.output.is_empty() {
        for l in meta.output.lines() {
            lines.push(Line::from(Span::styled(
                l.to_string(),
                Style::default().fg(if meta.status == ToolStatus::Error {
                    p.error
                } else {
                    p.fg
                }),
            )));
        }
    }
    let inner_h = rect.height.saturating_sub(2) as usize;
    let max_scroll = lines.len().saturating_sub(inner_h);
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block)
            .scroll((scroll.min(max_scroll).min(u16::MAX as usize) as u16, 0)),
        rect,
    );
}

fn draw_approval(frame: &mut Frame, area: Rect, app: &App, p: &Palette) {
    let Some(approval) = &app.approval else {
        return;
    };
    let rect = modal_rect(area, 74, 62);
    draw_backdrop(frame, area, p);
    frame.render_widget(Clear, rect);
    let block = rounded_block(
        Line::from(vec![
            Span::styled(
                " ⚠ ",
                Style::default().fg(p.warn).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "Approve tool call",
                Style::default().fg(p.warn).add_modifier(Modifier::BOLD),
            ),
        ]),
        p.warn,
    )
    .bg(p.bg);
    let mut lines = vec![
        Line::from(vec![
            Span::styled("tool  ", Style::default().fg(p.subtle)),
            Span::styled(
                approval.tool.clone(),
                Style::default().fg(p.fg).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("what  ", Style::default().fg(p.subtle)),
            Span::styled(fit(&approval.summary, 64), Style::default().fg(p.fg)),
        ]),
    ];
    if let Some(reason) = &approval.reason {
        lines.push(Line::from(vec![
            Span::styled("why   ", Style::default().fg(p.subtle)),
            Span::styled(reason.clone(), Style::default().fg(p.warn)),
        ]));
    }
    lines.push(Line::from(""));
    if let Some(file) = &approval.file {
        let label = match file.action {
            FileAction::Create => "Create",
            FileAction::Update => "Update",
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!("{label} "),
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled(file.path.clone(), Style::default().fg(p.fg)),
            Span::styled(
                format!("  +{} -{}", file.additions, file.deletions),
                Style::default().fg(p.muted),
            ),
        ]));
        let max_lines = rect.height.saturating_sub(12) as usize;
        for line in file.diff.iter().take(max_lines) {
            let text = fit(&line.text, rect.width.saturating_sub(14) as usize);
            let mut shown = line.clone();
            shown.text = text;
            push_diff_line(&mut lines, &shown, "  ", p, false);
        }
        if file.diff.len() > max_lines {
            lines.push(Line::from(Span::styled(
                format!("  … {} more lines", file.diff.len() - max_lines),
                Style::default().fg(p.accent),
            )));
        }
    } else {
        for l in approval.args_preview.lines().take(10) {
            lines.push(Line::from(Span::styled(
                fit(l, rect.width.saturating_sub(4) as usize),
                Style::default().fg(p.muted),
            )));
        }
    }
    lines.push(Line::from(""));
    let options = ["[y] Approve once ", "[a] Always allow ", "[n] Deny"];
    let mut spans = Vec::new();
    for (i, label) in options.iter().enumerate() {
        spans.push(Span::styled(
            (*label).to_string(),
            Style::default()
                .fg(if i == app.approval_selected {
                    p.bg
                } else {
                    p.dim
                })
                .bg(if i == app.approval_selected {
                    match i {
                        0 => p.success,
                        1 => p.accent,
                        _ => p.error,
                    }
                } else {
                    p.surface_alt
                })
                .add_modifier(Modifier::BOLD),
        ));
    }
    lines.push(Line::from(spans));
    frame.render_widget(Paragraph::new(lines).block(block), rect);
}

fn draw_question(frame: &mut Frame, area: Rect, app: &App, p: &Palette) {
    let Some(q) = &app.question else { return };
    let rect = modal_rect(area, 66, 36);
    draw_backdrop(frame, area, p);
    frame.render_widget(Clear, rect);
    let block = rounded_block(
        Line::from(Span::styled(
            " Question ",
            Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
        )),
        p.border_focus,
    )
    .bg(p.bg);
    let lines = vec![
        Line::from(Span::styled(q.question.clone(), Style::default().fg(p.fg))),
        Line::from(""),
        Line::from(vec![
            Span::styled(
                "❯ ",
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                if app.input.is_empty() {
                    "Type your answer…".to_string()
                } else {
                    app.input.clone()
                },
                Style::default().fg(if app.input.is_empty() { p.subtle } else { p.fg }),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "Enter to send · Esc to skip",
            Style::default().fg(p.subtle),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block),
        rect,
    );
}

fn wrapped_line_count(lines: &[Line], width: u16) -> usize {
    let w = width.max(1) as usize;
    lines
        .iter()
        .map(|l| {
            let len = l.width();
            if len == 0 {
                1
            } else {
                len.div_ceil(w)
            }
        })
        .sum()
}

/// Fit a string to a maximum display width, appending an ellipsis if clipped.
fn fit(s: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    let mut width = 0;
    let mut out = String::new();
    for ch in s.chars() {
        let cw = Span::raw(ch.to_string()).width();
        if width + cw > max_width.saturating_sub(1) {
            out.push('…');
            return out;
        }
        width += cw;
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{CommandItem, StatusInfo};
    use crate::ThemeKind;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use taskcode_core::agent::AgentEvent;

    fn render(setup: impl FnOnce(&mut App)) -> String {
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new(ThemeKind::Dark, false, StatusInfo::default());
        setup(&mut app);
        terminal.draw(|f| draw(f, &app)).unwrap();
        let buf = terminal.backend().buffer();
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn renders_welcome_header_and_hints() {
        let out = render(|_| {});
        assert!(out.contains("TASK CODE"));
        assert!(out.contains("Ask TASK CODE"));
        assert!(out.contains("Message"));
        assert!(out.contains("send"));
    }

    #[test]
    fn renders_markdown_and_tool_cards() {
        let out = render(|app| {
            app.push_entry(EntryKind::User, "Explain **this**");
            app.on_agent_event(AgentEvent::TextDelta(
                "# Summary\n\nUse `cargo test` for **checks**.\n\n```rust\nfn main() {}\n```\n"
                    .into(),
            ));
            app.on_agent_event(AgentEvent::ToolStarted {
                name: "read".into(),
                summary: "src/main.rs".into(),
                file: None,
            });
            app.on_agent_event(AgentEvent::ToolFinished {
                name: "read".into(),
                output: "line one\nline two".into(),
                is_error: false,
            });
            app.on_agent_event(AgentEvent::Idle);
        });
        assert!(out.contains("Summary"));
        assert!(out.contains("Use cargo test for checks."));
        assert!(out.contains("┌─ rust"));
        assert!(out.contains("read(src/main.rs)"));
        assert!(out.contains("line one"));
        assert!(out.contains("✓"));
    }

    #[test]
    fn renders_file_write_card_with_diff() {
        use taskcode_core::agent::{FileChangeKind, ToolFileChange};
        let out = render(|app| {
            app.on_agent_event(AgentEvent::ToolStarted {
                name: "write_file".into(),
                summary: "src/hello.rs".into(),
                file: Some(ToolFileChange {
                    path: "src/hello.rs".into(),
                    kind: FileChangeKind::Create,
                    old: String::new(),
                    new: "fn main() {\n    println!(\"hi\");\n}".into(),
                }),
            });
            app.on_agent_event(AgentEvent::ToolFinished {
                name: "write_file".into(),
                output: "Wrote 40 bytes (3 lines) to src/hello.rs".into(),
                is_error: false,
            });
            app.on_agent_event(AgentEvent::Idle);
        });
        assert!(out.contains("Write(src/hello.rs)"));
        assert!(out.contains("Created 3 line(s)"));
        assert!(out.contains("fn main()"));
        assert!(out.contains("println!"));
    }

    #[test]
    fn renders_edit_card_with_add_and_remove() {
        use taskcode_core::agent::{FileChangeKind, ToolFileChange};
        let out = render(|app| {
            app.on_agent_event(AgentEvent::ToolStarted {
                name: "edit_file".into(),
                summary: "src/lib.rs".into(),
                file: Some(ToolFileChange {
                    path: "src/lib.rs".into(),
                    kind: FileChangeKind::Update,
                    old: "let value = 1;".into(),
                    new: "let value = 2;".into(),
                }),
            });
            app.on_agent_event(AgentEvent::ToolFinished {
                name: "edit_file".into(),
                output: "Edited src/lib.rs: 1 replacement(s)".into(),
                is_error: false,
            });
            app.on_agent_event(AgentEvent::Idle);
        });
        assert!(out.contains("Update(src/lib.rs)"));
        assert!(out.contains("+1 -1"));
        assert!(out.contains("let value = 1;"));
        assert!(out.contains("let value = 2;"));
    }

    #[test]
    fn renders_completion_and_palette() {
        let out = render(|app| {
            app.set_commands(vec![
                CommandItem::new("help", "show help", ""),
                CommandItem::new("model", "switch model", ""),
            ]);
            app.set_input("/mo");
        });
        assert!(out.contains("Commands"));
        assert!(out.contains("/model"));
        assert!(out.contains("switch model"));
    }

    #[test]
    fn renders_help_overlay() {
        let out = render(|app| app.open_help());
        assert!(out.contains("Keybindings"));
        assert!(out.contains("COMPOSER"));
        assert!(out.contains("Ctrl+P"));
    }

    #[test]
    fn renders_todos_sidebar() {
        let out = render(|app| {
            app.show_todos = true;
            app.todos = vec![
                taskcode_tools::TodoItem {
                    content: "Write tests".into(),
                    status: "completed".into(),
                },
                taskcode_tools::TodoItem {
                    content: "Polish UI".into(),
                    status: "in_progress".into(),
                },
            ];
        });
        assert!(out.contains("Todos"));
        assert!(out.contains("1/2"));
        assert!(out.contains("Polish UI"));
    }
}
