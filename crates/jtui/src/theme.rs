//! Named colour keys: a `Theme` maps a key to a `Style`; widgets never hard-code colours, they look
//! one up. The app builds its theme from a list of entries; `widget_entries` lists the keys the
//! shared widgets (scroll bars, borders, the tab bar, text fields, menus, terminals) read, so both
//! apps start from the same look for them.

use std::collections::HashMap;

use ratatui::style::{Color, Modifier, Style};

use crate::style::{Mods, Rgb, Style as Neutral};

pub struct Theme {
    /// Each key's neutral style and its ratatui conversion (made once in `new`, so `get` is a lookup).
    styles: HashMap<&'static str, (Neutral, Style)>,
    /// Terminal panes' colours (`terminal_cell`).
    terminal: TerminalColors,
}

/// The 16 ANSI colours (`terminal.ansi*`), the default foreground and background.
struct TerminalColors {
    ansi: [Color; 16],
    fg: Color,
    bg: Color,
    truecolor: bool,
}

/// The `terminal.ansi*` keys, in ANSI order (0–7, then the bright 8–15).
pub const ANSI_KEYS: [&str; 16] = [
    "terminal.ansiBlack",
    "terminal.ansiRed",
    "terminal.ansiGreen",
    "terminal.ansiYellow",
    "terminal.ansiBlue",
    "terminal.ansiMagenta",
    "terminal.ansiCyan",
    "terminal.ansiWhite",
    "terminal.ansiBrightBlack",
    "terminal.ansiBrightRed",
    "terminal.ansiBrightGreen",
    "terminal.ansiBrightYellow",
    "terminal.ansiBrightBlue",
    "terminal.ansiBrightMagenta",
    "terminal.ansiBrightCyan",
    "terminal.ansiBrightWhite",
];

/// Ends what `Theme::ansi` started.
pub const ANSI_RESET: &str = "\x1b[0m";

impl Theme {
    /// A theme of `entries` (a later entry replaces an earlier one with the same key).
    /// `truecolor` says whether the terminal shows 24-bit colour: `get` and `find` convert the
    /// entries to ratatui in it (or the nearest 256 colours), and `terminal_cell` maps RGB cells.
    pub fn new(entries: impl IntoIterator<Item = (&'static str, Neutral)>, truecolor: bool) -> Self {
        let styles: HashMap<&'static str, (Neutral, Style)> = entries
            .into_iter()
            .map(|(k, s)| (k, (s, s.to_ratatui(truecolor))))
            .collect();
        let fg = |key: &str| styles.get(key).and_then(|s| s.1.fg).unwrap_or(Color::Reset);
        let terminal = TerminalColors {
            ansi: ANSI_KEYS.map(fg),
            fg: fg("terminal.foreground"),
            bg: styles
                .get("terminal.background")
                .and_then(|s| s.1.bg)
                .unwrap_or(Color::Reset),
            truecolor,
        };
        Self { styles, terminal }
    }

    /// This theme with `key` set to `style`.
    pub fn with(mut self, key: &'static str, style: Neutral) -> Self {
        let truecolor = self.terminal.truecolor;
        self.styles.insert(key, (style, style.to_ratatui(truecolor)));
        self
    }

    /// Whether the theme was built for a 24-bit colour terminal.
    pub fn truecolor(&self) -> bool {
        self.terminal.truecolor
    }

    pub fn get(&self, key: &str) -> Style {
        self.styles.get(key).map(|e| e.1).unwrap_or_else(|| {
            tracing::warn!(key, "missing theme key");
            Style::default()
        })
    }

    /// `key`'s style, `None` (and no warning) when the theme doesn't define it.
    pub fn find(&self, key: &str) -> Option<Style> {
        self.styles.get(key).map(|e| e.1)
    }

    /// `key`'s neutral style (RGB colours whatever the terminal's depth), `None` when undefined.
    pub fn style(&self, key: &str) -> Option<Neutral> {
        self.styles.get(key).map(|e| e.0)
    }

    /// `key`'s neutral style, the default (and a `missing theme key` warning) when undefined: what
    /// `get` is for the neutral style.
    pub fn neutral(&self, key: &str) -> Neutral {
        self.style(key).unwrap_or_else(|| {
            tracing::warn!(key, "missing theme key");
            Neutral::new()
        })
    }

    /// `dim` for a neutral style: the same blend, from the colours as the terminal shows them
    /// (the nearest of 256 without truecolor), so the TUI's cells come out the same.
    pub fn dim_neutral(&self, style: Neutral) -> Neutral {
        let truecolor = self.truecolor();
        let shown = |c: Rgb| {
            if truecolor {
                c
            } else {
                match rgb_of(Color::Indexed(to_ansi256(c.0, c.1, c.2))) {
                    Some((r, g, b)) => Rgb(r, g, b),
                    None => c,
                }
            }
        };
        let editor = self.neutral("editor");
        match style.fg.or(editor.fg).zip(editor.bg) {
            Some((fg, bg)) => {
                let (f, b) = (shown(fg), shown(bg));
                let mix = |f: u8, b: u8| ((f as u16 + b as u16) / 2) as u8;
                style.fg(Rgb(mix(f.0, b.0), mix(f.1, b.1), mix(f.2, b.2)))
            }
            None => style.patch(self.neutral("semantic.inactive")),
        }
    }

    /// `style` dimmed for code the server says is compiled out: its foreground (the editor's when
    /// it has none) blended halfway into the editor background, so the syntax colours stay
    /// recognisable. Without an RGB colour to blend (one of the terminal's 16) it takes
    /// `semantic.inactive`'s foreground.
    pub fn dim(&self, style: Style) -> Style {
        let editor = self.get("editor");
        let blended = style.fg.or(editor.fg).zip(editor.bg).and_then(|(fg, bg)| {
            let (f, b) = (rgb_of(fg)?, rgb_of(bg)?);
            let mix = |f: u8, b: u8| ((f as u16 + b as u16) / 2) as u8;
            let hex = (mix(f.0, b.0) as u32) << 16 | (mix(f.1, b.1) as u32) << 8 | mix(f.2, b.2) as u32;
            Some(rgb(hex, matches!(fg, Color::Rgb(..))))
        });
        match blended {
            Some(fg) => style.fg(fg),
            None => style.patch(self.get("semantic.inactive")),
        }
    }

    /// The ANSI escape that starts `key`'s style on a terminal (truecolor, or 256 colours as the
    /// theme was built), for text printed outside the UI (a command-line sample); end it
    /// with `ANSI_RESET`.
    pub fn ansi(&self, key: &str) -> String {
        let style = self.get(key);
        let mut codes = Vec::new();
        for (modifier, code) in [
            (Modifier::BOLD, "1"),
            (Modifier::ITALIC, "3"),
            (Modifier::UNDERLINED, "4"),
        ] {
            if style.add_modifier.contains(modifier) {
                codes.push(code.to_string());
            }
        }
        match style.fg {
            Some(Color::Rgb(r, g, b)) => codes.push(format!("38;2;{r};{g};{b}")),
            Some(Color::Indexed(i)) => codes.push(format!("38;5;{i}")),
            _ => {}
        }
        if codes.is_empty() {
            String::new()
        } else {
            format!("\x1b[{}m", codes.join(";"))
        }
    }

    /// Maps a terminal pane's cell as the app draws it from the `vt100` screen (`Reset` for
    /// the defaults, `Indexed` for palette colours, `Rgb`) to the theme: the defaults to
    /// `terminal.foreground` / `.background`, ANSI 0–15 to `terminal.ansi*` (0–7 drawn bright
    /// when bold, VS Code's `drawBoldTextInBrightColors`), 16–255 kept, RGB to the nearest
    /// 256-colour index without truecolor.
    pub fn terminal_cell(&self, cell: &mut ratatui::buffer::Cell) {
        let t = &self.terminal;
        let bold = cell.modifier.contains(Modifier::BOLD);
        let map = |c: Color, default: Color, fg: bool| match c {
            Color::Reset => default,
            Color::Indexed(i) if i < 8 && fg && bold => t.ansi[i as usize + 8],
            Color::Indexed(i) if i < 16 => t.ansi[i as usize],
            Color::Rgb(r, g, b) if !t.truecolor => Color::Indexed(to_ansi256(r, g, b)),
            c => c,
        };
        cell.fg = map(cell.fg, t.fg, true);
        cell.bg = map(cell.bg, t.bg, false);
    }
}

/// The Dark+ entries for the keys the shared widgets read: the scroll bar thumb, border lines, the
/// tab bar, text fields, context menus and terminal panes (default colours and the ANSI palette).
/// Every app's theme starts from these (`Theme::new(widget_entries().into_iter().chain(its own), t)`)
/// and must not repeat a key.
pub fn widget_entries() -> Vec<(&'static str, Neutral)> {
    let c = Rgb::hex;
    let fg_bg = |fg: u32, bg: u32| Neutral::new().fg(c(fg)).bg(c(bg));
    vec![
        // The editors' scroll bar thumb (its track is the editor's background): Dark+'s
        // translucent sliders blended over the editor — #79797966, hover #646464B3, while
        // dragged #BFBFBF66.
        ("scrollbarSlider.background", Neutral::new().bg(c(0x424242))),
        ("scrollbarSlider.hoverBackground", Neutral::new().bg(c(0x4F4F4F))),
        ("scrollbarSlider.activeBackground", Neutral::new().bg(c(0x5E5E5E))),
        ("dialog.input", fg_bg(0xCCCCCC, 0x3C3C3C)),
        ("sideBar.border", Neutral::new().fg(c(0x3C3C3C))),
        ("tabBar", Neutral::new().bg(c(0x252526))),
        ("tab.active", fg_bg(0xFFFFFF, 0x1E1E1E)),
        ("tab.inactive", fg_bg(0x969696, 0x2D2D2D)),
        ("tab.unfocusedActive", fg_bg(0x8F8F8F, 0x1E1E1E)),
        // The tab bar's `‹` / `›` while its tabs overflow it (Dark+'s icon foreground, and
        // dimmed when there's nothing more that way).
        ("tab.scrollArrow", fg_bg(0xC5C5C5, 0x252526)),
        ("tab.scrollArrow.disabled", fg_bg(0x5A5A5A, 0x252526)),
        // A group's number in its tab bar's top-right corner (two or more groups).
        ("tab.groupNumber", fg_bg(0x6E6E6E, 0x252526)),
        // A shell tab's state glyph: `○` at the prompt, `●` while a command runs, and a red
        // `○` when the last command failed.
        ("tab.shellRunning", Neutral::new().fg(c(0x3794FF))),
        ("tab.shellIdle", Neutral::new().fg(c(0x858585))),
        ("tab.shellError", Neutral::new().fg(c(0xF48771))),
        // Where a dragged tab would land on a tab bar (VS Code's `tab.dropBorder`).
        ("tab.dropMarker", fg_bg(0xFFFFFF, 0x007ACC)),
        ("editorGroup.border", fg_bg(0x444444, 0x1E1E1E)),
        ("tab.deleted", Neutral::new().add_modifier(Mods::CROSSED_OUT)),
        ("panel.border", Neutral::new().fg(c(0x4B4B4B))),
        // Terminal panes (Dark+'s integrated terminal: its foreground, the panel's background,
        // the ANSI palette), and their tabs' state marks.
        ("terminal.foreground", Neutral::new().fg(c(0xCCCCCC))),
        ("terminal.background", Neutral::new().bg(c(0x1E1E1E))),
        ("terminal.ansiBlack", Neutral::new().fg(c(0x000000))),
        ("terminal.ansiRed", Neutral::new().fg(c(0xCD3131))),
        ("terminal.ansiGreen", Neutral::new().fg(c(0x0DBC79))),
        ("terminal.ansiYellow", Neutral::new().fg(c(0xE5E510))),
        ("terminal.ansiBlue", Neutral::new().fg(c(0x2472C8))),
        ("terminal.ansiMagenta", Neutral::new().fg(c(0xBC3FBC))),
        ("terminal.ansiCyan", Neutral::new().fg(c(0x11A8CD))),
        ("terminal.ansiWhite", Neutral::new().fg(c(0xE5E5E5))),
        ("terminal.ansiBrightBlack", Neutral::new().fg(c(0x666666))),
        ("terminal.ansiBrightRed", Neutral::new().fg(c(0xF14C4C))),
        ("terminal.ansiBrightGreen", Neutral::new().fg(c(0x23D18B))),
        ("terminal.ansiBrightYellow", Neutral::new().fg(c(0xF5F543))),
        ("terminal.ansiBrightBlue", Neutral::new().fg(c(0x3B8EEA))),
        ("terminal.ansiBrightMagenta", Neutral::new().fg(c(0xD670D6))),
        ("terminal.ansiBrightCyan", Neutral::new().fg(c(0x29B8DB))),
        ("terminal.ansiBrightWhite", Neutral::new().fg(c(0xE5E5E5))),
        // The context menu: a shade lighter than the editor, a filled selected row.
        ("menu.background", Neutral::new().bg(c(0x252526))),
        ("menu.foreground", Neutral::new().fg(c(0xCCCCCC))),
        ("menu.selectionBackground", Neutral::new().bg(c(0x04395E))),
        ("menu.selectionForeground", Neutral::new().fg(c(0xFFFFFF))),
        ("menu.disabledForeground", Neutral::new().fg(c(0x6E6E6E))),
        ("menu.separator", Neutral::new().fg(c(0x454545))),
    ]
}

/// `style` as a ratatui style: RGB colours as they are with `truecolor`, else the nearest of the 256.
pub fn to_ratatui(style: Neutral, truecolor: bool) -> Style {
    let color = |c: Rgb| color_of(c, truecolor);
    let mut modifier = Modifier::empty();
    for (bit, m) in [
        (Mods::BOLD, Modifier::BOLD),
        (Mods::ITALIC, Modifier::ITALIC),
        (Mods::UNDERLINED, Modifier::UNDERLINED),
        (Mods::REVERSED, Modifier::REVERSED),
        (Mods::CROSSED_OUT, Modifier::CROSSED_OUT),
        (Mods::DIM, Modifier::DIM),
    ] {
        if style.mods.contains(bit) {
            modifier |= m;
        }
    }
    let mut s = Style::new().add_modifier(modifier);
    if let Some(c) = style.fg {
        s = s.fg(color(c));
    }
    if let Some(c) = style.bg {
        s = s.bg(color(c));
    }
    if let Some(c) = style.underline {
        s = s.underline_color(color(c));
    }
    s
}

/// An underline in `color`, the text's own colour kept.
pub fn squiggle(color: Rgb) -> Neutral {
    Neutral::new().underline_color(color).add_modifier(Mods::UNDERLINED)
}

/// Whether the terminal advertises 24-bit colour.
pub fn terminal_has_truecolor() -> bool {
    std::env::var("COLORTERM").is_ok_and(|v| v == "truecolor" || v == "24bit")
}

/// A colour's red, green and blue: exact for `Rgb`, xterm's for the 256-colour cube and grey
/// ramp; `None` for the terminal's 16 palette colours and the default.
pub fn rgb_of(color: Color) -> Option<(u8, u8, u8)> {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match color {
        Color::Rgb(r, g, b) => Some((r, g, b)),
        Color::Indexed(i @ 16..=231) => {
            let i = (i - 16) as usize;
            Some((LEVELS[i / 36], LEVELS[i / 6 % 6], LEVELS[i % 6]))
        }
        Color::Indexed(i @ 232..=255) => {
            let v = 8 + 10 * (i - 232);
            Some((v, v, v))
        }
        _ => None,
    }
}

pub fn rgb(hex: u32, truecolor: bool) -> Color {
    color_of(Rgb::hex(hex), truecolor)
}

/// `c` as a ratatui colour: as it is with `truecolor`, else the nearest of the 256.
fn color_of(c: Rgb, truecolor: bool) -> Color {
    if truecolor {
        Color::Rgb(c.0, c.1, c.2)
    } else {
        Color::Indexed(to_ansi256(c.0, c.1, c.2))
    }
}

/// Nearest xterm-256 colour: the 6×6×6 cube or the grey ramp, whichever is closer.
pub fn to_ansi256(r: u8, g: u8, b: u8) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let nearest = |v: u8| (0..6).min_by_key(|&i| (LEVELS[i] as i32 - v as i32).abs()).unwrap();
    let (ri, gi, bi) = (nearest(r), nearest(g), nearest(b));
    let cube = (LEVELS[ri], LEVELS[gi], LEVELS[bi]);

    let avg = (r as u32 + g as u32 + b as u32) / 3;
    let gi_ramp = ((avg.saturating_sub(8)) / 10).min(23) as u8;
    let grey = 8 + gi_ramp * 10;

    let dist = |(a, b2, c2): (u8, u8, u8)| {
        let d = |x: u8, y: u8| (x as i32 - y as i32).pow(2);
        d(a, r) + d(b2, g) + d(c2, b)
    };
    if dist((grey, grey, grey)) < dist(cube) {
        232 + gi_ramp
    } else {
        16 + 36 * ri as u8 + 6 * gi as u8 + bi as u8
    }
}

impl crate::style::Styles for Theme {
    fn get(&self, key: &str) -> Style {
        Theme::get(self, key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The widget entries plus the keys `dim` reads (the editor's colours, the inactive fallback).
    fn test_theme(truecolor: bool) -> Theme {
        let c = Rgb::hex;
        let extra = [
            ("editor", Neutral::new().fg(c(0xD4D4D4)).bg(c(0x1E1E1E))),
            ("semantic.inactive", Neutral::new().fg(c(0x5A5A5A))),
            ("keyword", Neutral::new().fg(c(0x569CD6))),
        ];
        Theme::new(widget_entries().into_iter().chain(extra), truecolor)
    }

    /// `widget_entries` has no repeated key and defines every key `Theme::new` reads.
    #[test]
    fn widget_entries_are_unique_and_cover_the_terminal_keys() {
        let entries = widget_entries();
        let mut keys: Vec<&str> = entries.iter().map(|(k, _)| *k).collect();
        let total = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), total, "a key is listed twice");
        for k in ANSI_KEYS.iter().chain(&["terminal.foreground", "terminal.background"]) {
            assert!(keys.contains(k), "{k} missing");
        }
        assert_eq!(widget_entries().len(), total);
        assert!(test_theme(false).find("scrollbarSlider.background").is_some());
        assert!(test_theme(true).truecolor() && !test_theme(false).truecolor());
    }

    /// A later entry replaces an earlier one with the same key.
    #[test]
    fn later_entries_win() {
        let first = Neutral::new().fg(Rgb(1, 2, 3));
        let second = Neutral::new().fg(Rgb(4, 5, 6));
        let theme = Theme::new([("k", first), ("other", first), ("k", second)], true);
        assert_eq!(theme.find("k"), Some(second.to_ratatui(true)));
        assert_eq!(theme.find("other"), Some(first.to_ratatui(true)));
        assert_eq!(theme.find("missing"), None);
    }

    /// `dim` blends the foreground halfway into the editor background (keeping its hue), in
    /// truecolor and 256 colours; a palette colour falls back to `semantic.inactive`.
    #[test]
    fn dim_blends_the_foreground_into_the_background() {
        let theme = test_theme(true);
        // Keyword blue 0x569CD6 over 0x1E1E1E.
        let dim = theme.dim(Style::new().fg(Color::Rgb(0x56, 0x9C, 0xD6)));
        assert_eq!(dim.fg, Some(Color::Rgb(0x3A, 0x5D, 0x7A)));
        // No foreground: the editor's own text colour (0xD4D4D4), dimmed.
        assert_eq!(theme.dim(Style::new()).fg, Some(Color::Rgb(0x79, 0x79, 0x79)));
        let low = test_theme(false);
        let blue = low.get("keyword").fg.unwrap();
        let dimmed = low.dim(Style::new().fg(blue)).fg.unwrap();
        assert!(matches!(dimmed, Color::Indexed(_)) && dimmed != blue);
        assert_eq!(
            theme.dim(Style::new().fg(Color::Red)).fg,
            theme.get("semantic.inactive").fg
        );
    }

    /// `ansi` writes the modifiers then the foreground in the theme's colour depth; nothing for a style without any.
    #[test]
    fn ansi_escapes_follow_the_style() {
        let styled = Neutral::new()
            .fg(Rgb(1, 2, 3))
            .add_modifier(Mods::BOLD | Mods::UNDERLINED);
        let italic = Neutral::new().fg(Rgb(0, 0x7A, 0xCC)).add_modifier(Mods::ITALIC);
        let entries = [("a", styled), ("b", italic), ("c", Neutral::new())];
        let theme = Theme::new(entries, true);
        assert_eq!(theme.ansi("a"), "\x1b[1;4;38;2;1;2;3m");
        assert_eq!(theme.ansi("c"), "");
        assert_eq!(Theme::new(entries, false).ansi("b"), "\x1b[3;38;5;32m");
    }

    #[test]
    fn terminal_cells_take_the_theme_colours() {
        use ratatui::buffer::Cell;
        for truecolor in [true, false] {
            let theme = test_theme(truecolor);
            let mapped = |fg: Color, bg: Color, bold: bool| {
                let mut cell = Cell::default();
                cell.fg = fg;
                cell.bg = bg;
                if bold {
                    cell.modifier = Modifier::BOLD;
                }
                theme.terminal_cell(&mut cell);
                (cell.fg, cell.bg)
            };
            let key_fg = |k: &str| theme.get(k).fg.unwrap();
            assert_eq!(
                mapped(Color::Reset, Color::Reset, false),
                (
                    key_fg("terminal.foreground"),
                    theme.get("terminal.background").bg.unwrap()
                )
            );
            let (fg, bg) = mapped(Color::Indexed(1), Color::Indexed(4), false);
            assert_eq!((fg, bg), (key_fg("terminal.ansiRed"), key_fg("terminal.ansiBlue")));
            assert_eq!(
                mapped(Color::Indexed(1), Color::Reset, true).0,
                key_fg("terminal.ansiBrightRed")
            );
            assert_eq!(
                mapped(Color::Indexed(9), Color::Reset, false).0,
                key_fg("terminal.ansiBrightRed")
            );
            assert_eq!(mapped(Color::Indexed(208), Color::Reset, false).0, Color::Indexed(208));
            let rgb = mapped(Color::Rgb(0, 0x7A, 0xCC), Color::Reset, false).0;
            if truecolor {
                assert_eq!(rgb, Color::Rgb(0, 0x7A, 0xCC));
                assert_eq!(key_fg("terminal.ansiRed"), Color::Rgb(0xCD, 0x31, 0x31));
            } else {
                assert_eq!(rgb, Color::Indexed(32));
                assert!(matches!(key_fg("terminal.ansiRed"), Color::Indexed(_)));
            }
        }
    }

    /// RGB becomes `Color::Rgb` with truecolor and the nearest 256-colour index without, the
    /// modifiers and underline colour along; `Theme::style` stays RGB while `get` is indexed.
    #[test]
    fn neutral_style_converts_to_ratatui() {
        let s = Neutral::new()
            .fg(Rgb::hex(0x007ACC))
            .bg(Rgb(1, 2, 3))
            .underline_color(Rgb::hex(0xF14C4C))
            .add_modifier(Mods::BOLD | Mods::CROSSED_OUT);
        let t = s.to_ratatui(true);
        assert_eq!(t.fg, Some(Color::Rgb(0, 0x7A, 0xCC)));
        assert_eq!(t.bg, Some(Color::Rgb(1, 2, 3)));
        assert_eq!(t.underline_color, Some(Color::Rgb(0xF1, 0x4C, 0x4C)));
        assert_eq!(t.add_modifier, Modifier::BOLD | Modifier::CROSSED_OUT);
        let low = s.to_ratatui(false);
        assert_eq!(low.fg, Some(Color::Indexed(32)));
        assert!(matches!(low.bg, Some(Color::Indexed(_))));
        assert_eq!(low.add_modifier, t.add_modifier);
        assert_eq!(Neutral::new().to_ratatui(true), Style::new());

        let theme = test_theme(false);
        assert_eq!(theme.style("keyword").unwrap().fg, Some(Rgb(0x56, 0x9C, 0xD6)));
        assert_eq!(
            theme.get("keyword").fg,
            Some(Color::Indexed(to_ansi256(0x56, 0x9C, 0xD6)))
        );
        assert_eq!(theme.style("nope"), None);
    }

    #[test]
    fn ansi256_mapping() {
        assert_eq!(to_ansi256(0, 0, 0), 16);
        assert_eq!(to_ansi256(255, 255, 255), 231);
        assert_eq!(to_ansi256(0x1E, 0x1E, 0x1E), 234);
        assert_eq!(to_ansi256(0, 0x7A, 0xCC), 32);
    }
}
