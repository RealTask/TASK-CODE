//! Lightweight Markdown renderer for terminal output.
//!
//! Supports fenced code blocks (with basic keyword/string/comment tinting and
//! diff highlighting), headings, lists, quotes, rules, and inline emphasis,
//! code spans and links. Output is styled `Line`s so Ratatui handles wrapping.

use crate::theme::Palette;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

const KEYWORDS: &[&str] = &[
    "fn",
    "let",
    "const",
    "static",
    "mut",
    "pub",
    "struct",
    "enum",
    "impl",
    "trait",
    "use",
    "mod",
    "if",
    "else",
    "match",
    "for",
    "while",
    "loop",
    "return",
    "break",
    "continue",
    "async",
    "await",
    "type",
    "where",
    "self",
    "Self",
    "super",
    "crate",
    "ref",
    "move",
    "dyn",
    "as",
    "in",
    "true",
    "false",
    "None",
    "Some",
    "Ok",
    "Err",
    "def",
    "class",
    "import",
    "from",
    "lambda",
    "yield",
    "pass",
    "raise",
    "try",
    "except",
    "finally",
    "with",
    "function",
    "var",
    "export",
    "default",
    "new",
    "interface",
    "extends",
    "implements",
    "public",
    "private",
    "protected",
    "void",
    "null",
    "undefined",
    "package",
    "func",
    "defer",
    "go",
    "select",
    "case",
    "switch",
    "nil",
    "int",
    "str",
    "bool",
    "float",
    "String",
    "Vec",
    "Option",
    "Result",
    "print",
    "println",
];

/// Render Markdown into styled lines suitable for `Paragraph`.
pub fn render_markdown(text: &str, p: &Palette) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let mut in_code = false;
    let mut code_lang = String::new();
    let base = Style::default().fg(p.fg);

    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        let trimmed = line.trim_start();

        if let Some(fence) = trimmed
            .strip_prefix("```")
            .or_else(|| trimmed.strip_prefix("~~~"))
        {
            if !in_code {
                in_code = true;
                code_lang = fence.trim().to_ascii_lowercase();
                let label = if code_lang.is_empty() {
                    "code".to_string()
                } else {
                    code_lang.clone()
                };
                out.push(Line::from(vec![
                    Span::styled("  ┌─ ", Style::default().fg(p.subtle)),
                    Span::styled(
                        label,
                        Style::default().fg(p.muted).add_modifier(Modifier::BOLD),
                    ),
                ]));
            } else {
                in_code = false;
                out.push(Line::from(Span::styled(
                    "  └─",
                    Style::default().fg(p.subtle),
                )));
            }
            continue;
        }

        if in_code {
            let mut spans = vec![Span::styled("  │ ", Style::default().fg(p.subtle))];
            spans.extend(highlight_code(line, &code_lang, p));
            out.push(Line::from(spans));
            continue;
        }

        if trimmed.is_empty() {
            if out.last().map(|l| l.width() == 0).unwrap_or(false) {
                continue;
            }
            out.push(Line::from(""));
            continue;
        }

        if is_rule(trimmed) {
            out.push(Line::from(Span::styled(
                "  ────────────────────────────────────────",
                Style::default().fg(p.border),
            )));
            continue;
        }

        if let Some(heading_level) = heading_level(trimmed) {
            let content = trimmed[heading_level..]
                .trim_start_matches('#')
                .trim_start();
            let style = Style::default()
                .fg(if heading_level <= 1 { p.accent } else { p.fg })
                .add_modifier(Modifier::BOLD);
            out.push(Line::from(""));
            let mut spans = Vec::new();
            spans.extend(inline_spans(content, p, style, 0));
            out.push(Line::from(spans));
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("> ") {
            let mut spans = vec![Span::styled("  │ ", Style::default().fg(p.accent))];
            spans.extend(inline_spans(rest, p, Style::default().fg(p.dim), 0));
            out.push(Line::from(spans));
            continue;
        }

        if let Some(rest) = bullet_content(trimmed) {
            let indent = line.len() - line.trim_start_matches(' ').len();
            let marker = if rest.ordered {
                format!("{}.", rest.index)
            } else {
                "•".to_string()
            };
            let mut spans = vec![Span::styled(
                format!("{} {} ", " ".repeat(indent), marker),
                Style::default().fg(p.accent).add_modifier(Modifier::BOLD),
            )];
            spans.extend(inline_spans(rest.text, p, base, 0));
            out.push(Line::from(spans));
            continue;
        }

        // Task-list checkbox syntax: `- [ ] item` / `- [x] item`.
        let mut spans = inline_spans(line, p, base, 0);
        if spans.is_empty() {
            spans.push(Span::raw(""));
        }
        out.push(Line::from(spans));
    }

    // Trim leading/trailing blank lines so entries stay compact.
    while out.first().map(|l| l.width() == 0).unwrap_or(false) {
        out.remove(0);
    }
    while out.last().map(|l| l.width() == 0).unwrap_or(false) {
        out.pop();
    }
    out
}

/// Parse inline Markdown emphasis, code spans and links into styled spans.
pub fn inline_spans(s: &str, p: &Palette, base: Style, depth: usize) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    if depth > 4 {
        spans.push(Span::styled(s.to_string(), base));
        return spans;
    }
    let mut plain = String::new();
    let bytes = s.as_bytes();
    let mut i = 0;

    let flush = |plain: &mut String, spans: &mut Vec<Span<'static>>| {
        if !plain.is_empty() {
            spans.push(Span::styled(std::mem::take(plain), base));
        }
    };

    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            plain.push(bytes[i + 1] as char);
            i += 2;
            continue;
        }
        if bytes[i] == b'`' {
            if let Some(end) = find_delim(bytes, i + 1, b'`') {
                flush(&mut plain, &mut spans);
                let code = &s[i + 1..end];
                spans.push(Span::styled(
                    code.to_string(),
                    Style::default()
                        .fg(p.code)
                        .bg(p.surface_alt)
                        .add_modifier(Modifier::BOLD),
                ));
                i = end + 1;
                continue;
            }
        }
        if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'*') {
            if let Some(end) = find_double_delim(bytes, i + 2, b'*') {
                flush(&mut plain, &mut spans);
                let inner = &s[i + 2..end];
                let style = base.add_modifier(Modifier::BOLD);
                spans.extend(inline_spans(inner, p, style, depth + 1));
                i = end + 2;
                continue;
            }
        }
        if bytes[i] == b'~' && bytes.get(i + 1) == Some(&b'~') {
            if let Some(end) = find_double_delim(bytes, i + 2, b'~') {
                flush(&mut plain, &mut spans);
                let inner = &s[i + 2..end];
                let style = base.add_modifier(Modifier::CROSSED_OUT);
                spans.extend(inline_spans(inner, p, style, depth + 1));
                i = end + 2;
                continue;
            }
        }
        if bytes[i] == b'*' || bytes[i] == b'_' {
            let delim = bytes[i];
            if let Some(end) = find_delim(bytes, i + 1, delim) {
                if end > i + 1 {
                    flush(&mut plain, &mut spans);
                    let inner = &s[i + 1..end];
                    let style = base.add_modifier(Modifier::ITALIC);
                    spans.extend(inline_spans(inner, p, style, depth + 1));
                    i = end + 1;
                    continue;
                }
            }
        }
        if bytes[i] == b'[' {
            if let Some(close) = find_delim(bytes, i + 1, b']') {
                if bytes.get(close + 1) == Some(&b'(') {
                    if let Some(paren) = find_delim(bytes, close + 2, b')') {
                        flush(&mut plain, &mut spans);
                        let label = &s[i + 1..close];
                        let url = &s[close + 2..paren];
                        spans.extend(inline_spans(
                            label,
                            p,
                            Style::default()
                                .fg(p.link)
                                .add_modifier(Modifier::UNDERLINED),
                            depth + 1,
                        ));
                        if !url.is_empty() {
                            spans.push(Span::styled(
                                format!(" ({url})"),
                                Style::default().fg(p.subtle),
                            ));
                        }
                        i = paren + 1;
                        continue;
                    }
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        plain.push(ch);
        i += ch.len_utf8();
    }
    flush(&mut plain, &mut spans);
    spans
}

fn find_delim(bytes: &[u8], from: usize, delim: u8) -> Option<usize> {
    (from..bytes.len()).find(|&i| bytes[i] == delim)
}

fn find_double_delim(bytes: &[u8], from: usize, delim: u8) -> Option<usize> {
    (from..bytes.len().saturating_sub(1)).find(|&i| bytes[i] == delim && bytes[i + 1] == delim)
}

fn is_rule(s: &str) -> bool {
    let chars: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    chars.len() >= 3 && chars.iter().all(|c| *c == '-' || *c == '*' || *c == '_')
}

fn heading_level(s: &str) -> Option<usize> {
    let hashes = s.bytes().take_while(|b| *b == b'#').count();
    if hashes > 0 && hashes <= 6 && s.as_bytes().get(hashes) == Some(&b' ') {
        Some(hashes)
    } else {
        None
    }
}

struct Bullet<'a> {
    ordered: bool,
    index: u32,
    text: &'a str,
}

fn bullet_content(s: &str) -> Option<Bullet<'_>> {
    if let Some(rest) = s.strip_prefix("- ").or_else(|| s.strip_prefix("* ")) {
        // Task list items are rendered as regular inline text with the checkbox preserved.
        if rest.starts_with("[ ] ") || rest.starts_with("[x] ") || rest.starts_with("[X] ") {
            return None;
        }
        return Some(Bullet {
            ordered: false,
            index: 0,
            text: rest,
        });
    }
    let digits = s.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 && digits <= 3 && s.as_bytes().get(digits) == Some(&b'.') {
        if let Ok(index) = s[..digits].parse::<u32>() {
            if let Some(rest) = s[digits + 1..].strip_prefix(' ') {
                return Some(Bullet {
                    ordered: true,
                    index,
                    text: rest,
                });
            }
        }
    }
    None
}

/// Basic syntax tinting for fenced code blocks and diffs.
fn highlight_code(line: &str, lang: &str, p: &Palette) -> Vec<Span<'static>> {
    let style = Style::default().fg(p.code).bg(p.surface_alt);
    if lang == "diff" || lang == "patch" {
        if line.starts_with("+++") || line.starts_with("---") {
            return vec![Span::styled(line.to_string(), Style::default().fg(p.muted))];
        }
        if line.starts_with('+') {
            return vec![Span::styled(
                line.to_string(),
                Style::default().fg(p.diff_add),
            )];
        }
        if line.starts_with('-') {
            return vec![Span::styled(
                line.to_string(),
                Style::default().fg(p.diff_del),
            )];
        }
        if line.starts_with("@@") {
            return vec![Span::styled(
                line.to_string(),
                Style::default().fg(p.tool).add_modifier(Modifier::BOLD),
            )];
        }
    }

    let trimmed = line.trim_start();
    let comment_marker = if trimmed.starts_with("//") {
        Some("//")
    } else if matches!(
        lang,
        "py" | "python" | "sh" | "bash" | "zsh" | "yaml" | "yml" | "toml" | "rb"
    ) && trimmed.starts_with('#')
    {
        Some("#")
    } else if matches!(lang, "sql" | "lua") && trimmed.starts_with("--") {
        Some("--")
    } else {
        None
    };
    if comment_marker.is_some() {
        return vec![Span::styled(line.to_string(), style.fg(p.code_comment))];
    }

    let mut spans = Vec::new();
    let mut plain = String::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c == '"' || c == '\'' || c == '`' {
            if !plain.is_empty() {
                spans.push(Span::styled(std::mem::take(&mut plain), style));
            }
            let quote = c;
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                } else if bytes[i] == quote as u8 {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            spans.push(Span::styled(
                line[start..i].to_string(),
                style.fg(p.code_string),
            ));
            continue;
        }
        if c.is_alphanumeric() || c == '_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            let word_style = if KEYWORDS.contains(&word) {
                style.fg(p.code_keyword).add_modifier(Modifier::BOLD)
            } else if word.bytes().all(|b| b.is_ascii_digit()) {
                style.fg(p.accent)
            } else {
                style
            };
            if !plain.is_empty() {
                spans.push(Span::styled(std::mem::take(&mut plain), style));
            }
            spans.push(Span::styled(word.to_string(), word_style));
            continue;
        }
        plain.push(c);
        i += 1;
    }
    if !plain.is_empty() {
        spans.push(Span::styled(plain, style));
    }
    if spans.is_empty() {
        spans.push(Span::styled(" ".to_string(), style));
    }
    spans
}

/// Remove ANSI escape sequences from captured command output.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('[') => {
                chars.next();
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() || next == '@' || next == '~' {
                        break;
                    }
                }
            }
            Some(']') => {
                chars.next();
                for next in chars.by_ref() {
                    if next == '\u{7}' {
                        break;
                    }
                    if next == '\u{1b}' {
                        chars.next();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Produce a bounded plain-text preview and the original line count.
pub fn preview(text: &str, max_lines: usize, max_chars: usize) -> (Vec<String>, usize) {
    let clean = strip_ansi(text);
    let all: Vec<&str> = clean.lines().collect();
    let total = all.len();
    let mut result = Vec::new();
    let mut used = 0;
    for line in all.into_iter().take(max_lines) {
        let remaining = max_chars.saturating_sub(used);
        if remaining == 0 {
            break;
        }
        let clipped: String = line.chars().take(remaining).collect();
        used += clipped.chars().count();
        result.push(clipped);
    }
    (result, total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ThemeKind;

    fn p() -> Palette {
        ThemeKind::Dark.palette()
    }

    #[test]
    fn renders_headings_lists_and_inline_styles() {
        let lines = render_markdown(
            "# Title\n\n- **bold** and `code`\n- [docs](https://example.com)",
            &p(),
        );
        let text: Vec<String> = lines.iter().map(|l| spans_text(&l.spans)).collect();
        assert!(text.iter().any(|t| t.contains("Title")));
        assert!(text.iter().any(|t| t.contains("• bold and code")));
        assert!(text
            .iter()
            .any(|t| t.contains("docs (https://example.com)")));
        assert!(lines.iter().any(|l| l
            .spans
            .iter()
            .any(|s| s.style.add_modifier.contains(Modifier::BOLD))));
    }

    #[test]
    fn renders_code_fence_with_highlighting() {
        let lines = render_markdown("```rust\nfn main() { // hi\n}\n```", &p());
        let text: Vec<String> = lines.iter().map(|l| spans_text(&l.spans)).collect();
        assert!(text.iter().any(|t| t.contains("┌─ rust")));
        assert!(text.iter().any(|t| t.contains("fn main() { // hi")));
        assert!(text.iter().any(|t| t.contains("└─")));
        assert!(lines
            .iter()
            .any(|l| l.spans.iter().any(|s| s.style.fg == Some(p().code_keyword))));
    }

    #[test]
    fn highlights_diffs() {
        let lines = render_markdown("```diff\n+added\n-removed\n```", &p());
        assert!(lines
            .iter()
            .any(|l| l.spans.iter().any(|s| s.style.fg == Some(p().diff_add))));
        assert!(lines
            .iter()
            .any(|l| l.spans.iter().any(|s| s.style.fg == Some(p().diff_del))));
    }

    #[test]
    fn strips_ansi_and_bounds_preview() {
        assert_eq!(strip_ansi("\x1b[31mred\x1b[0m"), "red");
        let (lines, total) = preview("a\nb\nc\nd", 2, 100);
        assert_eq!(lines, vec!["a", "b"]);
        assert_eq!(total, 4);
    }

    fn spans_text(spans: &[Span<'_>]) -> String {
        spans.iter().map(|s| s.content.as_ref()).collect()
    }
}
