//! Popups anchored at a buffer position in an editor view: the hover (`ui::hover`), the
//! completion list (`ui::completion`) and the code actions (`ui::code_action`). Their placement
//! is `popup_place` (`cell_of` re-exported here; `popup_rows` uses `place` / `Side` from
//! there); `frame` draws the border and fill. The caller draws the content and returns the rect
//! for `HitMap` (mouse events on it don't fall through).

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::popup_rows::PopupRun;
use crate::theme::Theme;

pub use crate::popup_place::{cell_of, diff_cell_of};

/// Fills `rect` and draws its border; returns the inside. Cells are reset first: styles only
/// patch, so the text's modifiers and underline colour (squiggles) would show through.
pub fn frame(out: &mut Buffer, rect: Rect, fill: Style, border: Style) -> Rect {
    for y in rect.y..rect.y + rect.height {
        for x in rect.x..rect.x + rect.width {
            out[(x, y)].reset();
            out[(x, y)].set_symbol(" ").set_style(fill);
        }
    }
    let (r, b) = (rect.x + rect.width - 1, rect.y + rect.height - 1);
    let border = fill.patch(border);
    for x in rect.x + 1..r {
        out.set_stringn(x, rect.y, "─", 1, border);
        out.set_stringn(x, b, "─", 1, border);
    }
    for y in rect.y + 1..b {
        out.set_stringn(rect.x, y, "│", 1, border);
        out.set_stringn(r, y, "│", 1, border);
    }
    out.set_stringn(rect.x, rect.y, "┌", 1, border);
    out.set_stringn(r, rect.y, "┐", 1, border);
    out.set_stringn(rect.x, b, "└", 1, border);
    out.set_stringn(r, b, "┘", 1, border);
    Rect {
        x: rect.x + 1,
        y: rect.y + 1,
        width: rect.width - 2,
        height: rect.height - 2,
    }
}

/// Draws `runs` from cell (`x`, `y`) in `base` with each run's theme key patched over it;
/// returns the cell after them.
pub fn draw_runs(out: &mut Buffer, theme: &Theme, (mut x, y): (u16, u16), runs: &[PopupRun], base: Style) -> u16 {
    for run in runs {
        let style = match run.key {
            Some(key) => base.patch(theme.get(key)),
            None => base,
        };
        for g in run.text.graphemes(true) {
            let w = g.width();
            if w > 0 {
                out.set_stringn(x, y, g, w, style);
            }
            x += w as u16;
        }
    }
    x
}
