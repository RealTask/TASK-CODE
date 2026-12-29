//! Semantic colour system and theme presets.
//!
//! Palettes are tuned for contrast and long-session comfort. Every surface,
//! border and text role has a dedicated token so widgets stay consistent across
//! themes instead of reusing one generic "dim" colour everywhere.

use ratatui::style::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeKind {
    Dark,
    Light,
    Neon,
    Warm,
    Mono,
}

impl ThemeKind {
    pub fn parse(name: &str) -> Option<ThemeKind> {
        match name.trim().to_ascii_lowercase().as_str() {
            "dark" => Some(ThemeKind::Dark),
            "light" => Some(ThemeKind::Light),
            "neon" => Some(ThemeKind::Neon),
            "warm" => Some(ThemeKind::Warm),
            "mono" => Some(ThemeKind::Mono),
            _ => None,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            ThemeKind::Dark => "dark",
            ThemeKind::Light => "light",
            ThemeKind::Neon => "neon",
            ThemeKind::Warm => "warm",
            ThemeKind::Mono => "mono",
        }
    }

    pub fn next(&self) -> ThemeKind {
        match self {
            ThemeKind::Dark => ThemeKind::Light,
            ThemeKind::Light => ThemeKind::Warm,
            ThemeKind::Warm => ThemeKind::Neon,
            ThemeKind::Neon => ThemeKind::Mono,
            ThemeKind::Mono => ThemeKind::Dark,
        }
    }

    pub fn palette(&self) -> Palette {
        match self {
            ThemeKind::Dark => Palette {
                fg: rgb(0xE6, 0xE3, 0xDC),
                dim: rgb(0xA3, 0x9E, 0x94),
                muted: rgb(0x8D, 0x88, 0x7E),
                subtle: rgb(0x64, 0x60, 0x59),
                accent: rgb(0xD9, 0x77, 0x57),
                user: rgb(0x8A, 0xD3, 0xB2),
                tool: rgb(0x8A, 0xB4, 0xF8),
                success: rgb(0x73, 0xCC, 0x95),
                error: rgb(0xF0, 0x71, 0x78),
                warn: rgb(0xE5, 0xB5, 0x67),
                border: rgb(0x3D, 0x3A, 0x35),
                border_focus: rgb(0xD9, 0x77, 0x57),
                bg: rgb(0x1C, 0x1B, 0x19),
                surface: rgb(0x26, 0x24, 0x20),
                surface_alt: rgb(0x30, 0x2D, 0x28),
                panel_bg: rgb(0x26, 0x24, 0x20),
                code: rgb(0xF0, 0xDC, 0xC2),
                code_keyword: rgb(0xD9, 0x8A, 0xC7),
                code_string: rgb(0xA8, 0xCF, 0x90),
                code_comment: rgb(0x74, 0x70, 0x68),
                diff_add: rgb(0x73, 0xCC, 0x95),
                diff_del: rgb(0xF0, 0x71, 0x78),
                link: rgb(0x86, 0xC5, 0xF5),
                logo: [
                    rgb(0xD9, 0x77, 0x57),
                    rgb(0xE5, 0xB5, 0x67),
                    rgb(0x8A, 0xD3, 0xB2),
                ],
            },
            ThemeKind::Light => Palette {
                fg: rgb(0x2B, 0x28, 0x23),
                dim: rgb(0x6E, 0x68, 0x60),
                muted: rgb(0x7D, 0x76, 0x6D),
                subtle: rgb(0xA6, 0x9F, 0x95),
                accent: rgb(0xC2, 0x45, 0x1E),
                user: rgb(0x1B, 0x7A, 0x4E),
                tool: rgb(0x25, 0x63, 0xAC),
                success: rgb(0x1B, 0x7A, 0x4E),
                error: rgb(0xC0, 0x2B, 0x33),
                warn: rgb(0xA8, 0x62, 0x00),
                border: rgb(0xD8, 0xD2, 0xC8),
                border_focus: rgb(0xC2, 0x45, 0x1E),
                bg: rgb(0xFA, 0xF8, 0xF4),
                surface: rgb(0xF1, 0xED, 0xE5),
                surface_alt: rgb(0xE7, 0xE2, 0xD8),
                panel_bg: rgb(0xF1, 0xED, 0xE5),
                code: rgb(0x2B, 0x28, 0x23),
                code_keyword: rgb(0x9A, 0x34, 0x8C),
                code_string: rgb(0x1B, 0x6E, 0x42),
                code_comment: rgb(0x8A, 0x83, 0x78),
                diff_add: rgb(0x1B, 0x7A, 0x4E),
                diff_del: rgb(0xC0, 0x2B, 0x33),
                link: rgb(0x1D, 0x5D, 0xA8),
                logo: [
                    rgb(0xC2, 0x45, 0x1E),
                    rgb(0xA8, 0x62, 0x00),
                    rgb(0x1B, 0x7A, 0x4E),
                ],
            },
            ThemeKind::Neon => Palette {
                fg: rgb(0xE8, 0xE4, 0xFF),
                dim: rgb(0xAD, 0xA3, 0xCE),
                muted: rgb(0x93, 0x88, 0xB8),
                subtle: rgb(0x6E, 0x5F, 0x95),
                accent: rgb(0x00, 0xF0, 0xC0),
                user: rgb(0xB8, 0xFF, 0x6B),
                tool: rgb(0x6C, 0xDC, 0xFF),
                success: rgb(0x00, 0xF0, 0x9A),
                error: rgb(0xFF, 0x5C, 0x99),
                warn: rgb(0xFF, 0xD1, 0x66),
                border: rgb(0x45, 0x2C, 0x7A),
                border_focus: rgb(0x00, 0xF0, 0xC0),
                bg: rgb(0x12, 0x08, 0x24),
                surface: rgb(0x1D, 0x10, 0x36),
                surface_alt: rgb(0x27, 0x18, 0x48),
                panel_bg: rgb(0x1D, 0x10, 0x36),
                code: rgb(0xF0, 0xE9, 0xFF),
                code_keyword: rgb(0xE0, 0x8A, 0xFF),
                code_string: rgb(0x9C, 0xF5, 0xB8),
                code_comment: rgb(0x7F, 0x70, 0xA0),
                diff_add: rgb(0x00, 0xF0, 0x9A),
                diff_del: rgb(0xFF, 0x5C, 0x99),
                link: rgb(0x6C, 0xDC, 0xFF),
                logo: [
                    rgb(0x00, 0xF0, 0xC0),
                    rgb(0x9B, 0x6C, 0xFF),
                    rgb(0xFF, 0x5C, 0xC8),
                ],
            },
            ThemeKind::Warm => Palette {
                fg: rgb(0xF5, 0xE8, 0xD0),
                dim: rgb(0xBA, 0xA5, 0x87),
                muted: rgb(0xA0, 0x8B, 0x70),
                subtle: rgb(0x73, 0x61, 0x4C),
                accent: rgb(0xF5, 0xA6, 0x4B),
                user: rgb(0xD9, 0xD2, 0x8A),
                tool: rgb(0xE8, 0xB8, 0x82),
                success: rgb(0xA9, 0xCF, 0x7B),
                error: rgb(0xF2, 0x7E, 0x6D),
                warn: rgb(0xF5, 0xC5, 0x6B),
                border: rgb(0x4A, 0x3A, 0x2B),
                border_focus: rgb(0xF5, 0xA6, 0x4B),
                bg: rgb(0x1F, 0x17, 0x11),
                surface: rgb(0x2B, 0x20, 0x18),
                surface_alt: rgb(0x36, 0x29, 0x1F),
                panel_bg: rgb(0x2B, 0x20, 0x18),
                code: rgb(0xFF, 0xEC, 0xCF),
                code_keyword: rgb(0xF0, 0x9E, 0xC0),
                code_string: rgb(0xC4, 0xDF, 0x91),
                code_comment: rgb(0x87, 0x74, 0x5D),
                diff_add: rgb(0xA9, 0xCF, 0x7B),
                diff_del: rgb(0xF2, 0x7E, 0x6D),
                link: rgb(0xE8, 0xB8, 0x82),
                logo: [
                    rgb(0xF5, 0xA6, 0x4B),
                    rgb(0xE8, 0x7D, 0x5B),
                    rgb(0xD9, 0xD2, 0x8A),
                ],
            },
            ThemeKind::Mono => Palette {
                fg: rgb(0xEA, 0xEA, 0xEA),
                dim: rgb(0xA8, 0xA8, 0xA8),
                muted: rgb(0x90, 0x90, 0x90),
                subtle: rgb(0x66, 0x66, 0x66),
                accent: rgb(0xFF, 0xFF, 0xFF),
                user: rgb(0xD0, 0xD0, 0xD0),
                tool: rgb(0xB8, 0xB8, 0xB8),
                success: rgb(0xD8, 0xD8, 0xD8),
                error: rgb(0xFF, 0x8A, 0x8A),
                warn: rgb(0xD8, 0xD0, 0xB0),
                border: rgb(0x45, 0x45, 0x45),
                border_focus: rgb(0xE0, 0xE0, 0xE0),
                bg: rgb(0x14, 0x14, 0x14),
                surface: rgb(0x1F, 0x1F, 0x1F),
                surface_alt: rgb(0x28, 0x28, 0x28),
                panel_bg: rgb(0x1F, 0x1F, 0x1F),
                code: rgb(0xF2, 0xF2, 0xF2),
                code_keyword: rgb(0xFF, 0xFF, 0xFF),
                code_string: rgb(0xC4, 0xC4, 0xC4),
                code_comment: rgb(0x72, 0x72, 0x72),
                diff_add: rgb(0xC8, 0xC8, 0xC8),
                diff_del: rgb(0xFF, 0x8A, 0x8A),
                link: rgb(0xD0, 0xD0, 0xD0),
                logo: [
                    rgb(0xFF, 0xFF, 0xFF),
                    rgb(0xC0, 0xC0, 0xC0),
                    rgb(0x88, 0x88, 0x88),
                ],
            },
        }
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb(r, g, b)
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub fg: Color,
    pub dim: Color,
    pub muted: Color,
    pub subtle: Color,
    pub accent: Color,
    pub user: Color,
    pub tool: Color,
    pub success: Color,
    pub error: Color,
    pub warn: Color,
    pub border: Color,
    pub border_focus: Color,
    pub bg: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub panel_bg: Color,
    pub code: Color,
    pub code_keyword: Color,
    pub code_string: Color,
    pub code_comment: Color,
    pub diff_add: Color,
    pub diff_del: Color,
    pub link: Color,
    pub logo: [Color; 3],
}

impl Palette {
    /// Interpolate across the three logo colours: t in 0.0..=1.0.
    pub fn logo_color(&self, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        let (a, b, local) = if t < 0.5 {
            (self.logo[0], self.logo[1], t * 2.0)
        } else {
            (self.logo[1], self.logo[2], (t - 0.5) * 2.0)
        };
        match (a, b) {
            (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
                let mix = |x: u8, y: u8| {
                    (x as f32 + (y as f32 - x as f32) * local)
                        .round()
                        .clamp(0.0, 255.0) as u8
                };
                rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2))
            }
            _ => a,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_themes_parse_and_cycle() {
        for name in ["dark", "light", "neon", "warm", "mono"] {
            assert_eq!(ThemeKind::parse(name).unwrap().name(), name);
        }
        assert_eq!(ThemeKind::parse("unknown"), None);
        let mut t = ThemeKind::Dark;
        for _ in 0..5 {
            t = t.next();
        }
        assert_eq!(t, ThemeKind::Dark);
    }

    #[test]
    fn palette_interpolates_logo_colors() {
        let p = ThemeKind::Dark.palette();
        assert_eq!(p.logo_color(0.0), p.logo[0]);
        assert_eq!(p.logo_color(1.0), p.logo[2]);
    }
}
