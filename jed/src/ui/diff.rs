//! A diff tab (`diff_view::DiffTab`) in the terminal: paints `diff_rows::diff_rows`' neutral rows
//! (the layout, in that module's doc) into the frame: the area's base style, each run converted
//! to ratatui, the terminal cursor on the caret. Returns the `DiffHit` for the mouse.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};

use crate::buffer::Buffer;
use crate::diff_rows::diff_rows;
use crate::diff_view::DiffTab;
use crate::layout::DiffHit;
use crate::search::Matcher;
use crate::theme::Theme;

/// Draws the diff tab in `area`; `focused` puts the terminal cursor on the caret, `find` (the
/// find widget's query, while it is open over the tab) highlights its matches. Writes back the
/// layout and the rows that fit; returns the rows' rect and the buttons for the mouse. `blame`
/// (inline blame on, a review diff): the file's buffer.
#[allow(clippy::too_many_arguments)]
pub fn render(
    f: &mut Frame,
    area: Rect,
    d: &mut DiffTab,
    theme: &Theme,
    tab_width: usize,
    focused: bool,
    find: Option<&Matcher>,
    now: i64,
    blame: Option<&Buffer>,
) -> DiffHit {
    let rows = diff_rows(d, theme, tab_width, focused, find, now, blame, area);
    let truecolor = theme.truecolor();
    let out = f.buffer_mut();
    out.set_style(area, rows.base.to_ratatui(truecolor));
    for (i, row) in rows.rows.iter().enumerate() {
        let y = area.y + i as u16;
        for run in row {
            let x = area.x + run.col as u16;
            let room = area.right().saturating_sub(x) as usize;
            out.set_stringn(x, y, &run.text, room, run.style.to_ratatui(truecolor));
        }
    }
    if let Some((x, y)) = rows.cursor {
        f.set_cursor_position(Position { x, y });
    }
    rows.hit
}
