use ratatui::style::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeKind {
    Dark,
    Light,
    Neon,
}

impl ThemeKind {
    pub fn parse(name: &str) -> Option<ThemeKind> {
        match name.trim().to_ascii_lowercase().as_str() {
            "dark" => Some(ThemeKind::Dark),
            "light" => Some(ThemeKind::Light),
            "neon" => Some(ThemeKind::Neon),
            _ => None,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            ThemeKind::Dark => "dark",
            ThemeKind::Light => "light",
            ThemeKind::Neon => "neon",
        }
    }

    pub fn next(&self) -> ThemeKind {
        match self {
            ThemeKind::Dark => ThemeKind::Light,
            ThemeKind::Light => ThemeKind::Neon,
            ThemeKind::Neon => ThemeKind::Dark,
        }
    }

    pub fn palette(&self) -> Palette {
        match self {
            ThemeKind::Dark => Palette {
                fg: Color::Rgb(220, 223, 228),
                dim: Color::Rgb(120, 128, 142),
                accent: Color::Rgb(122, 162, 247),
                user: Color::Rgb(158, 206, 106),
                tool: Color::Rgb(125, 196, 220),
                success: Color::Rgb(90, 200, 130),
                error: Color::Rgb(240, 100, 100),
                warn: Color::Rgb(230, 180, 90),
                border: Color::Rgb(70, 78, 95),
                panel_bg: Color::Rgb(24, 27, 36),
                logo: [
                    Color::Rgb(80, 170, 255),
                    Color::Rgb(150, 120, 255),
                    Color::Rgb(255, 120, 180),
                ],
            },
            ThemeKind::Light => Palette {
                fg: Color::Rgb(30, 34, 42),
                dim: Color::Rgb(110, 118, 130),
                accent: Color::Rgb(30, 90, 200),
                user: Color::Rgb(20, 120, 60),
                tool: Color::Rgb(20, 110, 140),
                success: Color::Rgb(20, 130, 60),
                error: Color::Rgb(190, 30, 30),
                warn: Color::Rgb(160, 100, 0),
                border: Color::Rgb(170, 178, 190),
                panel_bg: Color::Rgb(235, 238, 244),
                logo: [
                    Color::Rgb(30, 90, 200),
                    Color::Rgb(110, 60, 190),
                    Color::Rgb(190, 50, 110),
                ],
            },
            ThemeKind::Neon => Palette {
                fg: Color::Rgb(230, 225, 255),
                dim: Color::Rgb(130, 120, 160),
                accent: Color::Rgb(0, 255, 200),
                user: Color::Rgb(180, 255, 90),
                tool: Color::Rgb(90, 220, 255),
                success: Color::Rgb(0, 255, 140),
                error: Color::Rgb(255, 70, 120),
                warn: Color::Rgb(255, 210, 70),
                border: Color::Rgb(120, 60, 200),
                panel_bg: Color::Rgb(18, 6, 36),
                logo: [
                    Color::Rgb(0, 255, 200),
                    Color::Rgb(120, 80, 255),
                    Color::Rgb(255, 60, 200),
                ],
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub fg: Color,
    pub dim: Color,
    pub accent: Color,
    pub user: Color,
    pub tool: Color,
    pub success: Color,
    pub error: Color,
    pub warn: Color,
    pub border: Color,
    pub panel_bg: Color,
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
                Color::Rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2))
            }
            _ => a,
        }
    }
}
