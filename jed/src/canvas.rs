//! `Canvas`: a grid of neutral styled cells (`jtui::style::Style`) over a `Rect`, written like a
//! ratatui buffer (`set_style` patches a rect, `set_stringn` puts graphemes and patches their
//! cells) so layout code reads the same. `runs` reads it back as `editor_rows::Run`s per row.
//! Shared by the neutral row models (`diff_rows`, `hex_rows`).

use jtui::style::Style;
use ratatui::layout::Rect;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::editor_rows::{Run, RunKind};

/// One cell: where its symbol is in the canvas's text (`BLANK`: a space, `HIDDEN`: the second
/// half of a wide symbol) and its style.
#[derive(Clone, Copy)]
struct Cell {
    at: u32,
    len: u16,
    style: Style,
}

const BLANK: u16 = 0;
const HIDDEN: u16 = u16::MAX;

/// A grid of neutral styled cells over `area`, written like a ratatui buffer (`set_style` patches
/// a rect, `set_stringn` puts graphemes and patches their cells) so the layout code reads the
/// same; symbols live in one shared string, not one allocation per cell.
pub(crate) struct Canvas {
    area: Rect,
    text: String,
    cells: Vec<Cell>,
}

impl Canvas {
    pub(crate) fn new(area: Rect) -> Canvas {
        let blank = Cell {
            at: 0,
            len: BLANK,
            style: Style::new(),
        };
        Canvas {
            area,
            text: String::new(),
            cells: vec![blank; usize::from(area.width) * usize::from(area.height)],
        }
    }

    pub(crate) fn index(&self, x: u16, y: u16) -> Option<usize> {
        let a = self.area;
        (x >= a.x && y >= a.y && x < a.right() && y < a.bottom())
            .then(|| usize::from(y - a.y) * usize::from(a.width) + usize::from(x - a.x))
    }

    /// Patches `style` over the cells of `rect` (the part inside the canvas).
    pub(crate) fn set_style(&mut self, rect: Rect, style: Style) {
        let rect = rect.intersection(self.area);
        for y in rect.top()..rect.bottom() {
            for x in rect.left()..rect.right() {
                if let Some(i) = self.index(x, y) {
                    self.cells[i].style = self.cells[i].style.patch(style);
                }
            }
        }
    }

    /// Resets the cells of `rect` (the part inside the canvas) to blank with no style, as a
    /// ratatui `Clear` before drawing over a region (the terminal search bar).
    pub(crate) fn clear(&mut self, rect: Rect) {
        let rect = rect.intersection(self.area);
        for y in rect.top()..rect.bottom() {
            for x in rect.left()..rect.right() {
                if let Some(i) = self.index(x, y) {
                    self.cells[i] = Cell {
                        at: 0,
                        len: BLANK,
                        style: Style::new(),
                    };
                }
            }
        }
    }

    /// Patches `style` over one cell.
    pub(crate) fn style_cell(&mut self, x: u16, y: u16, style: Style) {
        if let Some(i) = self.index(x, y) {
            self.cells[i].style = self.cells[i].style.patch(style);
        }
    }

    /// Puts `text`'s graphemes at (`x`, `y`), at most `max` cells and to the canvas's right edge
    /// (control characters and zero-width ones skipped), their cells patched with `style`; the
    /// cells a wide symbol covers are reset. Returns where the next cell would be.
    pub(crate) fn set_stringn(
        &mut self,
        x: u16,
        y: u16,
        text: impl AsRef<str>,
        max: usize,
        style: Style,
    ) -> (u16, u16) {
        let mut x = x;
        let mut remaining = self
            .area
            .right()
            .saturating_sub(x)
            .min(max.min(usize::from(u16::MAX)) as u16);
        for g in text.as_ref().graphemes(true) {
            if g.contains(char::is_control) {
                continue;
            }
            let w = g.width() as u16;
            if w == 0 {
                continue;
            }
            if w > remaining {
                break;
            }
            remaining -= w;
            let Some(i) = self.index(x, y) else { break };
            let (at, len) = if g == " " {
                (0, BLANK)
            } else {
                let at = self.text.len() as u32;
                self.text.push_str(g);
                (at, g.len().min(usize::from(HIDDEN) - 1) as u16)
            };
            let cell = &mut self.cells[i];
            *cell = Cell {
                at,
                len,
                style: cell.style.patch(style),
            };
            for k in 1..w {
                if let Some(j) = self.index(x + k, y) {
                    self.cells[j] = Cell {
                        at: 0,
                        len: HIDDEN,
                        style: Style::new(),
                    };
                }
            }
            x += w;
        }
        (x, y)
    }

    /// The rows as runs: equal-styled neighbours merged, blank cells of the `base` style left out.
    pub(crate) fn runs(&self, base: Style) -> Vec<Vec<Run>> {
        let width = usize::from(self.area.width);
        let mut rows = Vec::with_capacity(usize::from(self.area.height));
        for line in self.cells.chunks(width.max(1)).take(usize::from(self.area.height)) {
            let mut runs: Vec<Run> = Vec::new();
            let mut end = 0;
            for (col, cell) in line.iter().enumerate() {
                let symbol = match cell.len {
                    HIDDEN => continue,
                    BLANK => " ",
                    n => &self.text[cell.at as usize..cell.at as usize + usize::from(n)],
                };
                if cell.len == BLANK && cell.style == base {
                    continue;
                }
                match runs.last_mut() {
                    Some(last) if last.style == cell.style && col == end => last.text.push_str(symbol),
                    _ => runs.push(Run {
                        col,
                        text: symbol.to_string(),
                        style: cell.style,
                        kind: RunKind::Text,
                    }),
                }
                end = col + symbol.width().max(1);
            }
            rows.push(runs);
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jtui::style::Rgb;

    fn red() -> Style {
        Style::new().fg(Rgb::hex(0xff0000))
    }

    fn canvas(w: u16) -> Canvas {
        Canvas::new(Rect::new(3, 2, w, 1))
    }

    fn texts(c: &Canvas, base: Style) -> Vec<(usize, String)> {
        c.runs(base)[0].iter().map(|r| (r.col, r.text.clone())).collect()
    }

    #[test]
    fn canvas_merges_equal_styles_and_leaves_blank_base_cells_out() {
        let mut c = canvas(12);
        c.set_stringn(3, 2, "ab", 10, red());
        c.set_stringn(5, 2, "cd", 10, red());
        c.set_stringn(9, 2, "e", 10, Style::new());
        // The red neighbours are one run; the blank base cells in between are not runs.
        assert_eq!(texts(&c, Style::new()), [(0, "abcd".to_string()), (6, "e".to_string())]);
        // A blank cell of another style is a run of its own.
        c.set_style(Rect::new(7, 2, 1, 1), Style::new().bg(Rgb::hex(0x00ff00)));
        assert_eq!(
            texts(&c, Style::new()),
            [(0, "abcd".to_string()), (4, " ".to_string()), (6, "e".to_string())]
        );
    }

    #[test]
    fn canvas_wide_symbols_take_two_columns_once() {
        let mut c = canvas(8);
        c.set_stringn(3, 2, "a漢b", 8, red());
        c.set_stringn(7, 2, "x", 8, Style::new());
        // Nothing doubled: the hidden half is no run text, and the next run starts at column 4.
        let runs = c.runs(Style::new());
        assert_eq!(runs[0][0].text, "a漢b");
        assert_eq!(runs[0][0].text.width(), 4);
        assert_eq!((runs[0][1].col, runs[0][1].text.as_str()), (4, "x"));
    }

    #[test]
    fn canvas_skips_controls_and_clips_wide_symbols_at_the_edge() {
        let mut c = canvas(3);
        // The tab is dropped; the wide symbol that doesn't fit in the last column is not drawn.
        let end = c.set_stringn(3, 2, "\ta\t漢漢", 3, red());
        assert_eq!(end, (6, 2));
        assert_eq!(texts(&c, Style::new()), [(0, "a漢".to_string())]);
        // Writing past the canvas's right edge or below it draws nothing.
        let mut c = canvas(3);
        c.set_stringn(6, 2, "zz", 5, red());
        c.set_stringn(3, 9, "zz", 5, red());
        assert!(c.runs(Style::new())[0].is_empty());
    }

    #[test]
    fn canvas_patches_like_a_buffer() {
        let bg = Style::new().bg(Rgb::hex(0x00ff00));
        let mut c = canvas(4);
        c.set_style(Rect::new(3, 2, 4, 1), bg);
        c.set_stringn(3, 2, "ab", 4, red());
        let runs = c.runs(Style::new());
        // The text keeps the row's background and gains its foreground; the rest is the background.
        assert_eq!(runs[0][0].style, bg.patch(red()));
        assert_eq!(runs[0][0].text, "ab");
        assert_eq!(runs[0][1].style, bg);
        // A style set over text already there is patched in: the foreground survives.
        let mut c2 = canvas(4);
        c2.set_stringn(3, 2, "ab", 4, red());
        c2.set_style(Rect::new(3, 2, 4, 1), bg);
        c2.style_cell(4, 2, Style::new().add_modifier(jtui::style::Mods::BOLD));
        let runs = c2.runs(Style::new());
        assert_eq!(runs[0][0].style, red().patch(bg));
        assert_eq!(runs[0][0].text, "a");
        assert_eq!(runs[0][1].style.fg, red().fg);
        assert!(runs[0][1].style.mods.contains(jtui::style::Mods::BOLD));
        // Cells of the base style that are blank are left out.
        assert_eq!(c.runs(bg)[0].len(), 1);
    }
}
