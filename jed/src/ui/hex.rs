//! A hex tab (`hex::HexTab`) in the terminal: paints `hex_rows::hex_rows`' neutral rows (the
//! layout, in that module's doc) into the frame: the area's base style, each run converted to
//! ratatui, the terminal cursor on the caret. Returns the rows' rect and the inspector's `HexHit`
//! for the mouse.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};

use crate::hex::HexTab;
use crate::hex_rows::{Overlay, hex_rows};
use crate::layout::HexHit;
use crate::theme::Theme;

/// Draws `tab` in `full` (`max`: the `hex_bytes_per_line` setting); returns the rows' rect
/// (`GroupHit::text`, for the mouse) and the inspector's hit data.
pub fn render(
    f: &mut Frame,
    full: Rect,
    tab: &mut HexTab,
    theme: &Theme,
    max: usize,
    overlay: Overlay,
) -> (Rect, Option<HexHit>) {
    let rows = hex_rows(tab, theme, max, overlay, full);
    let truecolor = theme.truecolor();
    let out = f.buffer_mut();
    out.set_style(full, rows.base.to_ratatui(truecolor));
    for (i, row) in rows.rows.iter().enumerate() {
        let y = full.y + i as u16;
        for run in row {
            let x = full.x + run.col as u16;
            let room = full.right().saturating_sub(x) as usize;
            out.set_stringn(x, y, &run.text, room, run.style.to_ratatui(truecolor));
        }
    }
    if let Some((x, y)) = rows.cursor {
        f.set_cursor_position(Position { x, y });
    }
    (rows.text.into(), rows.hit)
}
