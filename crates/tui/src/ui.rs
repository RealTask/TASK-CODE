use crate::anim::{logo_for_width, logo_lines, progress_bar};
use crate::app::{App, EntryKind};
use crate::events::entry_prefix;
use crate::theme::Palette;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph, Wrap};
use ratatui::Frame;
use taskcode_safety::Mode;

pub fn draw(frame: &mut Frame, app: &App) {
    let palette = app.theme.palette();
    let area = frame.area();
    if app.boot_active() {
        draw_boot(frame, app, &palette, area);
        return;
    }

    let chunks = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(3),
    ])
    .split(area);
    let main = chunks[0];
    if app.todos.is_empty() {
        draw_chat(frame, main, app, &palette);
    } else {
        let cols = Layout::horizontal([Constraint::Min(24), Constraint::Length(30)]).split(main);
        draw_chat(frame, cols[0], app, &palette);
        draw_todos(frame, cols[1], app, &palette);
    }
    draw_status(frame, chunks[1], app, &palette);
    draw_input(frame, chunks[2], app, &palette);

    if app.approval.is_some() {
        draw_approval(frame, area, app, &palette);
    }
    if app.question.is_some() {
        draw_question(frame, area, app, &palette);
    }
}

fn draw_boot(frame: &mut Frame, app: &App, palette: &Palette, area: Rect) {
    frame.render_widget(Clear, area);
    let logo = logo_for_width(area.width.saturating_sub(4));
    let width = logo.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let reveal = app.anim.revealed_columns(width);
    let mut lines: Vec<Line> = logo_lines(logo, palette, Some(reveal));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        app.anim.mascot().to_string(),
        Style::default()
            .fg(palette.accent)
            .add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(Span::styled(
        "TASK CODE — terminal coding agent",
        Style::default().fg(palette.dim),
    )));
    let pct = ((app.anim.boot_elapsed_ms as f32 / crate::anim::BOOT_MS as f32).clamp(0.0, 1.0)
        * 100.0) as u8;
    lines.push(Line::from(Span::styled(
        format!("{}  press any key to skip", progress_bar(pct, 16)),
        Style::default().fg(palette.dim),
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

fn draw_chat(frame: &mut Frame, area: Rect, app: &App, palette: &Palette) {
    if area.height < 1 || area.width < 4 {
        return;
    }
    let mut lines: Vec<Line> = Vec::new();
    if app.entries.is_empty() {
        lines.push(Line::from(Span::styled(
            "Ask TASK CODE to build, fix or explain something.  /help for commands.",
            Style::default().fg(palette.dim),
        )));
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("{}  {}", app.anim.mascot(), "ready"),
            Style::default().fg(palette.accent),
        )));
    }
    for entry in &app.entries {
        let color = match entry.kind {
            EntryKind::User => palette.user,
            EntryKind::Assistant => palette.fg,
            EntryKind::Tool => palette.tool,
            EntryKind::Info => palette.dim,
            EntryKind::Error => palette.error,
        };
        let prefix = entry_prefix(entry.kind);
        let mut first = true;
        for raw in entry.text.lines() {
            let mut spans = Vec::new();
            if first {
                spans.push(Span::styled(
                    prefix,
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ));
                first = false;
            } else {
                spans.push(Span::raw("  "));
            }
            let style = match entry.kind {
                EntryKind::Tool => Style::default().fg(palette.dim),
                _ => Style::default().fg(color),
            };
            spans.push(Span::styled(raw.to_string(), style));
            lines.push(Line::from(spans));
        }
        if entry.text.is_empty() && entry.kind == EntryKind::Assistant && !entry.done {
            lines.push(Line::from(vec![
                Span::styled(prefix, Style::default().fg(palette.accent)),
                Span::styled(
                    format!("{} thinking…", app.anim.spinner()),
                    Style::default().fg(palette.dim),
                ),
            ]));
        }
        lines.push(Line::from(""));
    }
    if app.busy {
        let note = if app.note.is_empty() {
            "working".to_string()
        } else {
            app.note.clone()
        };
        lines.push(Line::from(Span::styled(
            format!("{} {note}…  Esc to cancel", app.anim.spinner()),
            Style::default().fg(palette.accent),
        )));
    }

    let total = wrapped_line_count(&lines, area.width);
    let paragraph = Paragraph::new(lines).wrap(Wrap { trim: false });
    let visible = area.height as usize;
    let max_scroll = total.saturating_sub(visible);
    let offset = max_scroll.saturating_sub(app.scroll.min(max_scroll));
    frame.render_widget(paragraph.scroll((offset as u16, 0)), area);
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

fn draw_todos(frame: &mut Frame, area: Rect, app: &App, palette: &Palette) {
    let done = app.todos.iter().filter(|t| t.status == "completed").count();
    let block = Block::bordered()
        .border_style(Style::default().fg(palette.border))
        .title(format!(" Todos {done}/{} ", app.todos.len()));
    let mut lines = Vec::new();
    for item in &app.todos {
        let (mark, color) = match item.status.as_str() {
            "completed" => ("[x]", palette.success),
            "in_progress" => ("[~]", palette.warn),
            _ => ("[ ]", palette.dim),
        };
        lines.push(Line::from(vec![
            Span::styled(format!("{mark} "), Style::default().fg(color)),
            Span::styled(item.content.clone(), Style::default().fg(palette.fg)),
        ]));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block),
        area,
    );
}

fn draw_status(frame: &mut Frame, area: Rect, app: &App, palette: &Palette) {
    let s = &app.status;
    let mode_color = match s.mode {
        Mode::Plan => palette.accent,
        Mode::Ask => palette.warn,
        Mode::AutoEdit => palette.tool,
        Mode::FullAuto => palette.error,
    };
    let mut spans = vec![
        Span::styled(
            format!(" {} ", s.model),
            Style::default().fg(palette.fg).add_modifier(Modifier::BOLD),
        ),
        Span::styled("│ ", Style::default().fg(palette.border)),
        Span::styled(
            format!("{} ", s.mode.as_str()),
            Style::default().fg(mode_color).add_modifier(Modifier::BOLD),
        ),
        Span::styled("│ ", Style::default().fg(palette.border)),
        Span::styled(
            format!("ctx {}% ", s.context_pct),
            Style::default().fg(palette.dim),
        ),
        Span::styled("│ ", Style::default().fg(palette.border)),
        Span::styled(
            format!("tokens {}/{} ", s.input_tokens, s.output_tokens),
            Style::default().fg(palette.dim),
        ),
        Span::styled("│ ", Style::default().fg(palette.border)),
        Span::styled(
            format!("${:.4} ", s.cost_usd),
            Style::default().fg(palette.dim),
        ),
    ];
    if let Some(branch) = &s.branch {
        spans.push(Span::styled("│ ", Style::default().fg(palette.border)));
        spans.push(Span::styled(
            format!("{branch} "),
            Style::default().fg(palette.tool),
        ));
    }
    if app.busy {
        spans.push(Span::styled("│ ", Style::default().fg(palette.border)));
        spans.push(Span::styled(
            format!("{} working ", app.anim.spinner()),
            Style::default().fg(palette.accent),
        ));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_input(frame: &mut Frame, area: Rect, app: &App, palette: &Palette) {
    let title = if app.note.is_empty() {
        " Message ".to_string()
    } else {
        format!(" {} ", app.note)
    };
    let block = Block::bordered()
        .border_style(Style::default().fg(if app.busy {
            palette.border
        } else {
            palette.accent
        }))
        .title(title);
    let chars: Vec<char> = app.input.chars().collect();
    let cursor = app.cursor.min(chars.len());
    let mut with_cursor = String::new();
    for (i, c) in chars.iter().enumerate() {
        if i == cursor {
            with_cursor.push('▏');
        }
        with_cursor.push(*c);
    }
    if cursor == chars.len() {
        with_cursor.push('▏');
    }
    frame.render_widget(
        Paragraph::new(with_cursor)
            .wrap(Wrap { trim: false })
            .block(block),
        area,
    );
}

fn draw_approval(frame: &mut Frame, area: Rect, app: &App, palette: &Palette) {
    let Some(p) = &app.approval else { return };
    let popup = centered(area, 72, 60);
    frame.render_widget(Clear, popup);
    let block = Block::bordered()
        .border_style(Style::default().fg(palette.warn))
        .title(" Approve tool call ");
    let mut lines = vec![
        Line::from(vec![
            Span::styled("tool  ", Style::default().fg(palette.dim)),
            Span::styled(
                p.tool.clone(),
                Style::default().fg(palette.fg).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("what  ", Style::default().fg(palette.dim)),
            Span::styled(p.summary.clone(), Style::default().fg(palette.fg)),
        ]),
    ];
    if let Some(reason) = &p.reason {
        lines.push(Line::from(vec![
            Span::styled("why   ", Style::default().fg(palette.dim)),
            Span::styled(reason.clone(), Style::default().fg(palette.warn)),
        ]));
    }
    lines.push(Line::from(""));
    for l in p.args_preview.lines().take(10) {
        lines.push(Line::from(Span::styled(
            l.to_string(),
            Style::default().fg(palette.dim),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("[y] approve  ", Style::default().fg(palette.success)),
        Span::styled("[a] always  ", Style::default().fg(palette.accent)),
        Span::styled("[n] deny", Style::default().fg(palette.error)),
    ]));
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block),
        popup,
    );
}

fn draw_question(frame: &mut Frame, area: Rect, app: &App, palette: &Palette) {
    let Some(q) = &app.question else { return };
    let popup = centered(area, 60, 35);
    frame.render_widget(Clear, popup);
    let block = Block::bordered()
        .border_style(Style::default().fg(palette.accent))
        .title(" Question from the agent ");
    let lines = vec![
        Line::from(Span::styled(
            q.question.clone(),
            Style::default().fg(palette.fg),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "Type your answer below and press Enter. Esc skips.",
            Style::default().fg(palette.dim),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block),
        popup,
    );
}

fn centered(area: Rect, pct_w: u16, pct_h: u16) -> Rect {
    let w = (area.width * pct_w / 100).max(24).min(area.width);
    let h = (area.height * pct_h / 100).max(8).min(area.height);
    Rect {
        x: area.x + (area.width.saturating_sub(w)) / 2,
        y: area.y + (area.height.saturating_sub(h)) / 2,
        width: w,
        height: h,
    }
}
