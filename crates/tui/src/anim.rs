use crate::theme::Palette;

pub const LOGO: &[&str] = &[
    "#####  ###   #### #   #     ####  ###  ####  #####",
    "  #   #   # #     #  #     #     #   # #   # #",
    "  #   #####  ###  ###      #     #   # #   # ####",
    "  #   #   #     # #  #     #     #   # #   # #",
    "  #   #   # ####  #   #     ####  ###  ####  #####",
];

pub const SMALL_LOGO: &[&str] = &[
    "╔╦╗╔═╗╔═╗╦╔═  ╔═╗╔═╗╔╦╗╔═╗",
    " ║ ╠═╣╚═╗╠╩╗  ║  ║ ║ ║║║╣ ",
    " ╩ ╩ ╩╚═╝╩ ╩  ╚═╝╚═╝═╩╝╚═╝",
];

pub const CRAB: [&str; 3] = ["(\\/) (o_o) (\\/)", "(\\/) (-_-) (\\/)", "(\\|) (^_^) (|/)"];

pub const SPINNER: [&str; 8] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"];

/// Claude Code-style thinking glyphs (animated star sequence).
pub const THINKING: [&str; 6] = ["·", "✢", "✳", "✶", "✻", "✽"];

pub const BOOT_MS: u64 = 450;

#[derive(Clone, Debug)]
pub struct AnimState {
    pub enabled: bool,
    pub tick: u64,
    pub boot_elapsed_ms: u64,
    pub boot_done: bool,
    pub happy_until_tick: Option<u64>,
}

impl AnimState {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            tick: 0,
            boot_elapsed_ms: 0,
            boot_done: !enabled,
            happy_until_tick: None,
        }
    }

    /// Advance the shared clock by `dt_ms`. Returns true when something visual changed.
    pub fn advance(&mut self, dt_ms: u64) -> bool {
        if !self.enabled {
            return false;
        }
        self.tick = self.tick.wrapping_add(1);
        if !self.boot_done {
            self.boot_elapsed_ms = self.boot_elapsed_ms.saturating_add(dt_ms);
            if self.boot_elapsed_ms >= BOOT_MS {
                self.boot_done = true;
            }
        }
        true
    }

    pub fn skip_boot(&mut self) {
        self.boot_done = true;
    }

    pub fn celebrate(&mut self) {
        self.happy_until_tick = Some(self.tick + 45);
    }

    /// Number of logo columns revealed so far during boot.
    pub fn revealed_columns(&self, total_width: usize) -> usize {
        if self.boot_done || !self.enabled {
            return total_width;
        }
        let frac = (self.boot_elapsed_ms as f32 / BOOT_MS as f32).clamp(0.0, 1.0);
        ((frac * total_width as f32).ceil() as usize).min(total_width)
    }

    /// Spinner frame advances every 3 ticks (~10 fps at 30 fps tick).
    pub fn spinner(&self) -> &'static str {
        SPINNER[((self.tick / 3) % SPINNER.len() as u64) as usize]
    }

    /// Claude Code-style thinking indicator, advances every 4 ticks.
    pub fn thinking(&self) -> &'static str {
        THINKING[((self.tick / 4) % THINKING.len() as u64) as usize]
    }

    /// Reveal progress (0..=total) for a line animation started at `start_tick`.
    /// One line is revealed per tick; when animation is disabled everything is
    /// visible immediately.
    pub fn revealed_lines(&self, start_tick: u64, total: usize) -> usize {
        if !self.enabled {
            return total;
        }
        let elapsed = self.tick.saturating_sub(start_tick) as usize;
        elapsed.max(1).min(total)
    }

    /// Idle mascot alternates between open eyes and blinking; happy after a finished turn.
    pub fn mascot(&self) -> &'static str {
        if let Some(until) = self.happy_until_tick {
            if self.tick < until {
                return CRAB[2];
            }
        }
        let phase = (self.tick / 30) % 8;
        if phase == 7 {
            CRAB[1]
        } else {
            CRAB[0]
        }
    }
}

/// Pick the logo lines that fit the terminal width.
pub fn logo_for_width(width: u16) -> &'static [&'static str] {
    if width >= 58 {
        LOGO
    } else if width >= 40 {
        SMALL_LOGO
    } else {
        &SMALL_LOGO[..1]
    }
}

/// Render the logo with a per-column gradient, optionally revealing only the first `reveal` columns.
pub fn logo_lines(
    logo: &[&str],
    palette: &Palette,
    reveal: Option<usize>,
) -> Vec<ratatui::text::Line<'static>> {
    use ratatui::style::{Modifier, Style};
    use ratatui::text::{Line, Span};
    let width = logo
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(0)
        .max(1);
    logo.iter()
        .map(|line| {
            let chars: Vec<char> = line.chars().collect();
            let mut spans = Vec::new();
            for (i, ch) in chars.iter().enumerate() {
                let visible = reveal.map(|r| i < r).unwrap_or(true);
                let t = i as f32 / (width - 1).max(1) as f32;
                let style = if visible {
                    Style::default()
                        .fg(palette.logo_color(t))
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(palette.border)
                };
                spans.push(Span::styled(ch.to_string(), style));
            }
            Line::from(spans)
        })
        .collect()
}

/// `[########....] 66%`
pub fn progress_bar(pct: u8, width: usize) -> String {
    let pct = pct.min(100);
    let filled = (pct as usize * width) / 100;
    format!(
        "[{}{}] {pct}%",
        "#".repeat(filled),
        ".".repeat(width - filled)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_reveals_columns_and_skips() {
        let mut a = AnimState::new(true);
        assert_eq!(a.revealed_columns(50), 0);
        a.advance(BOOT_MS / 2);
        assert_eq!(a.revealed_columns(50), 25);
        a.skip_boot();
        assert!(a.boot_done);
        assert_eq!(a.revealed_columns(50), 50);
    }

    #[test]
    fn disabled_animation_never_advances() {
        let mut a = AnimState::new(false);
        assert!(a.boot_done);
        assert!(!a.advance(33));
        assert_eq!(a.revealed_columns(40), 40);
    }

    #[test]
    fn progress_bar_formats() {
        assert_eq!(progress_bar(66, 10), "[######....] 66%");
        assert_eq!(progress_bar(100, 4), "[####] 100%");
        assert_eq!(progress_bar(0, 4), "[....] 0%");
    }

    #[test]
    fn thinking_and_reveal_progress() {
        let mut a = AnimState::new(true);
        assert_eq!(a.revealed_lines(0, 5), 1);
        a.advance(16);
        a.advance(16);
        assert_eq!(a.revealed_lines(0, 5), 2);
        a.advance(16);
        assert_eq!(a.revealed_lines(0, 5), 3);
        assert_eq!(a.revealed_lines(0, 0), 0);
        let first = a.thinking();
        a.advance(16);
        a.advance(16);
        a.advance(16);
        a.advance(16);
        assert_ne!(first, a.thinking());
        let off = AnimState::new(false);
        assert_eq!(off.revealed_lines(0, 5), 5);
    }

    #[test]
    fn spinner_cycles_and_mascot_blinks() {
        let mut a = AnimState::new(true);
        let first = a.spinner();
        a.advance(16);
        a.advance(16);
        a.advance(16);
        assert_ne!(first, a.spinner());
        a.celebrate();
        assert_eq!(a.mascot(), CRAB[2]);
    }
}
