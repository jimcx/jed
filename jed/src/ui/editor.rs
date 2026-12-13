//! The text area in the terminal: paints `editor_rows`' rows (gutter with line numbers and quick
//! diff's markers, styled text runs, rulers) into the ratatui buffer and puts the terminal's
//! cursor on the primary selection. What is drawn and how it is styled is `crate::editor_rows`.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};

use crate::buffer::Buffer;
use crate::edit::Settings;
pub use crate::editor_rows::{Overlay, text_width};
use crate::editor_rows::{RunKind, editor_rows};
use crate::layout::MergeButtonHit;
use crate::theme::Theme;
use crate::view::View;

/// What `render` drew that the mouse needs.
pub struct Drawn {
    /// The text area (excluding the gutter).
    pub text: Rect,
    /// The merge conflicts' action-row buttons.
    pub buttons: Vec<MergeButtonHit>,
    /// The inline blame's hash and the commit it opens.
    pub hash: Option<(Rect, String)>,
    /// The lines sticky scroll pinned over the top rows (one row each).
    pub sticky: Vec<usize>,
}

/// Draws the editor and returns what the mouse hit-tests.
pub fn render(
    f: &mut Frame,
    area: Rect,
    buf: &mut Buffer,
    view: &mut View,
    theme: &Theme,
    s: &Settings,
    overlay: Overlay,
) -> Drawn {
    let layout = editor_rows(buf, view, theme, s, overlay, area.width as usize, area.height as usize);
    let truecolor = theme.truecolor();
    let gutter_w = layout.gutter_cols as u16;
    let text = Rect {
        x: area.x + gutter_w,
        width: area.width.saturating_sub(gutter_w),
        ..area
    };
    let right = text.x + text.width;

    let out = f.buffer_mut();
    out.set_style(area, layout.base.to_ratatui(truecolor));
    for (offset, row) in layout.rows.iter().enumerate() {
        let y = area.y + offset as u16;
        out.set_style(Rect { y, height: 1, ..area }, row.style.to_ratatui(truecolor));
        if let Some((num, style)) = &row.number {
            out.set_stringn(area.x, y, num, gutter_w as usize, style.to_ratatui(truecolor));
        }
        if let Some((glyph, style)) = row.marker {
            out.set_stringn(area.x + gutter_w - 1, y, glyph, 1, style.to_ratatui(truecolor));
        }
        for run in &row.runs {
            let x = text.x + run.col as u16;
            let max = if run.kind == RunKind::Eol {
                1
            } else {
                right.saturating_sub(x) as usize
            };
            out.set_stringn(x, y, &run.text, max, run.style.to_ratatui(truecolor));
        }
    }

    // Sticky scroll's pinned lines over the top rows, as the rows above are drawn.
    for (offset, row) in layout.sticky.iter().enumerate() {
        let y = area.y + offset as u16;
        out.set_style(Rect { y, height: 1, ..area }, row.style.to_ratatui(truecolor));
        out.set_stringn(
            area.x,
            y,
            " ".repeat(area.width as usize),
            area.width as usize,
            row.style.to_ratatui(truecolor),
        );
        if let Some((num, style)) = &row.number {
            out.set_stringn(area.x, y, num, gutter_w as usize, style.to_ratatui(truecolor));
        }
        for run in &row.runs {
            let x = text.x + run.col as u16;
            out.set_stringn(
                x,
                y,
                &run.text,
                right.saturating_sub(x) as usize,
                run.style.to_ratatui(truecolor),
            );
        }
    }

    // Rulers: a thin line in each visible ruler column, only in cells that show no text (behind
    // the text); a cell with a modifier (a secondary cursor) keeps its look.
    if !layout.rulers.is_empty() {
        let style = layout.ruler_style.to_ratatui(truecolor);
        for &col in &layout.rulers {
            let x = text.x + col as u16;
            for y in text.y..text.y + text.height {
                let cell = &mut out[(x, y)];
                if cell.symbol() == " " && cell.modifier.is_empty() {
                    cell.set_char('\u{2502}');
                    cell.fg = style.fg.unwrap_or_default();
                }
            }
        }
    }

    // The terminal's own cursor goes on the primary selection, on the screen row it lands on.
    if let Some((col, row)) = layout.cursor {
        f.set_cursor_position(Position {
            x: text.x + col as u16,
            y: area.y + row as u16,
        });
    }
    let buttons = layout
        .merge_buttons
        .iter()
        .map(|b| {
            let rect = Rect::new(text.x + b.col as u16, area.y + b.row as u16, b.cells as u16, 1);
            (rect, b.button, b.conflict)
        })
        .collect();
    let hash = layout.blame_hash.map(|h| {
        (
            Rect::new(text.x + h.col as u16, area.y + h.row as u16, h.cells as u16, 1),
            h.id,
        )
    });
    Drawn {
        text,
        buttons,
        hash,
        sticky: layout.sticky.iter().map(|r| r.line).collect(),
    }
}
