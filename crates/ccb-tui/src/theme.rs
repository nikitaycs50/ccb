//! Semantic color tokens, themes and glyph sets (TUI.md §7).

use ratatui::style::{Color, Modifier, Style};

#[derive(Clone)]
pub struct Glyphs {
    pub live: &'static str,
    pub missing: &'static str,
    pub unknown: &'static str,
    pub risk: &'static str,
    pub sel: &'static str,
    pub focus: &'static str,
    pub user: &'static str,
    pub collapsed: &'static str,
    pub expanded: &'static str,
    pub warn: &'static str,
    pub bar_full: &'static str,
    pub bar_empty: &'static str,
    pub dot: &'static str,
    pub arrow: &'static str,
    pub sep: &'static str,
    pub spark: [&'static str; 8],
    pub rounded: bool,
}

impl Glyphs {
    pub fn unicode() -> Self {
        Glyphs {
            live: "●",
            missing: "✗",
            unknown: "?",
            risk: "⏳",
            sel: "◆",
            focus: "▌",
            user: "▍",
            collapsed: "▸",
            expanded: "▾",
            warn: "⚠",
            bar_full: "█",
            bar_empty: "░",
            dot: "·",
            arrow: "›",
            sep: "│",
            spark: ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"],
            rounded: true,
        }
    }
    pub fn ascii() -> Self {
        Glyphs {
            live: "[live]",
            missing: "[missing]",
            unknown: "[?]",
            risk: "[risk]",
            sel: "*",
            focus: ">",
            user: "|",
            collapsed: "+",
            expanded: "-",
            warn: "!",
            bar_full: "#",
            bar_empty: ".",
            dot: "-",
            arrow: ">",
            sep: "|",
            spark: ["_", "_", ".", ".", "-", "-", "=", "#"],
            rounded: false,
        }
    }
}

#[derive(Clone)]
pub struct Theme {
    pub name: String,
    pub mono: bool,
    pub fg: Color,
    pub muted: Color,
    pub panel: Color,
    pub accent: Color,
    pub focus: Color,
    pub sel_bg: Color,
    pub cursor_bg: Color,
    pub matchc: Color,
    pub user: Color,
    pub assistant: Color,
    pub tool: Color,
    pub ok: Color,
    pub warn: Color,
    pub danger: Color,
    pub info: Color,
    pub add: Color,
    pub del: Color,
    pub code_bg: Color,
    pub g: Glyphs,
}

impl Theme {
    pub fn named(name: &str, ascii: bool) -> Theme {
        let mono = name == "mono" || std::env::var_os("NO_COLOR").is_some() || std::env::var("TERM").is_ok_and(|t| t == "dumb");
        let name = if name == "auto" { detect_background() } else { name.to_string() };
        let g = if ascii { Glyphs::ascii() } else { Glyphs::unicode() };
        let mut t = match name.as_str() {
            "light" => Theme {
                name: name.clone(),
                mono,
                fg: Color::Rgb(40, 40, 40),
                muted: Color::Rgb(120, 120, 120),
                panel: Color::Rgb(200, 200, 200),
                accent: Color::Rgb(196, 90, 50),
                focus: Color::Rgb(196, 90, 50),
                sel_bg: Color::Rgb(250, 228, 210),
                cursor_bg: Color::Rgb(225, 225, 232),
                matchc: Color::Rgb(180, 60, 20),
                user: Color::Rgb(30, 100, 180),
                assistant: Color::Rgb(196, 90, 50),
                tool: Color::Rgb(110, 80, 160),
                ok: Color::Rgb(30, 130, 60),
                warn: Color::Rgb(170, 110, 0),
                danger: Color::Rgb(190, 30, 40),
                info: Color::Rgb(30, 110, 170),
                add: Color::Rgb(30, 130, 60),
                del: Color::Rgb(190, 30, 40),
                code_bg: Color::Rgb(238, 238, 238),
                g,
            },
            "high-contrast" => Theme {
                name: name.clone(),
                mono,
                fg: Color::White,
                muted: Color::Rgb(200, 200, 200),
                panel: Color::White,
                accent: Color::Rgb(255, 170, 80),
                focus: Color::Yellow,
                sel_bg: Color::Rgb(70, 50, 0),
                cursor_bg: Color::Rgb(0, 60, 120),
                matchc: Color::Yellow,
                user: Color::Cyan,
                assistant: Color::Rgb(255, 170, 80),
                tool: Color::Magenta,
                ok: Color::LightGreen,
                warn: Color::Yellow,
                danger: Color::LightRed,
                info: Color::LightCyan,
                add: Color::LightGreen,
                del: Color::LightRed,
                code_bg: Color::Black,
                g,
            },
            _ => Theme {
                name: "dark".into(),
                mono,
                fg: Color::Rgb(220, 220, 215),
                muted: Color::Rgb(125, 125, 130),
                panel: Color::Rgb(70, 70, 78),
                accent: Color::Rgb(217, 119, 87),
                focus: Color::Rgb(217, 119, 87),
                sel_bg: Color::Rgb(70, 45, 35),
                cursor_bg: Color::Rgb(48, 50, 62),
                matchc: Color::Rgb(255, 190, 110),
                user: Color::Rgb(120, 180, 255),
                assistant: Color::Rgb(217, 119, 87),
                tool: Color::Rgb(180, 150, 230),
                ok: Color::Rgb(120, 200, 120),
                warn: Color::Rgb(230, 190, 90),
                danger: Color::Rgb(240, 100, 100),
                info: Color::Rgb(110, 180, 220),
                add: Color::Rgb(120, 200, 120),
                del: Color::Rgb(240, 110, 110),
                code_bg: Color::Rgb(36, 36, 42),
                g,
            },
        };
        t.mono = mono;
        t
    }

    pub fn c(&self, c: Color) -> Style {
        if self.mono {
            Style::default()
        } else {
            Style::default().fg(c)
        }
    }
    pub fn fg(&self) -> Style {
        self.c(self.fg)
    }
    pub fn muted(&self) -> Style {
        if self.mono {
            Style::default().add_modifier(Modifier::DIM)
        } else {
            self.c(self.muted)
        }
    }
    pub fn accent(&self) -> Style {
        self.c(self.accent).add_modifier(Modifier::BOLD)
    }
    pub fn bold(&self) -> Style {
        self.fg().add_modifier(Modifier::BOLD)
    }
    pub fn border(&self, focused: bool) -> Style {
        if focused {
            if self.mono {
                Style::default().add_modifier(Modifier::BOLD)
            } else {
                self.c(self.focus)
            }
        } else {
            self.c(self.panel)
        }
    }
    pub fn cursor(&self, focused: bool) -> Style {
        if self.mono {
            if focused {
                Style::default().add_modifier(Modifier::REVERSED)
            } else {
                Style::default().add_modifier(Modifier::UNDERLINED)
            }
        } else if focused {
            Style::default().bg(self.cursor_bg).add_modifier(Modifier::BOLD)
        } else {
            Style::default().bg(self.cursor_bg)
        }
    }
    pub fn selected(&self) -> Style {
        if self.mono {
            Style::default().add_modifier(Modifier::BOLD)
        } else {
            Style::default().bg(self.sel_bg)
        }
    }
    pub fn ok(&self) -> Style {
        self.c(self.ok)
    }
    pub fn warn(&self) -> Style {
        self.c(self.warn)
    }
    pub fn danger(&self) -> Style {
        self.c(self.danger)
    }
    pub fn info(&self) -> Style {
        self.c(self.info)
    }
    pub fn matched(&self) -> Style {
        self.c(self.matchc).add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    }
}

/// Light/dark guess without querying the terminal: `COLORFGBG` ("15;0").
fn detect_background() -> String {
    if let Ok(v) = std::env::var("COLORFGBG") {
        if let Some(bg) = v.rsplit(';').next().and_then(|s| s.parse::<u8>().ok()) {
            return if bg == 7 || bg == 15 || (9..=14).contains(&bg) { "light".into() } else { "dark".into() };
        }
    }
    "dark".into()
}

pub fn utf8_locale() -> bool {
    for k in ["LC_ALL", "LC_CTYPE", "LANG"] {
        if let Ok(v) = std::env::var(k) {
            if !v.is_empty() {
                let v = v.to_ascii_lowercase();
                return v.contains("utf-8") || v.contains("utf8");
            }
        }
    }
    true
}
