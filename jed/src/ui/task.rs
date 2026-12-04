//! A terminal's screen, from `term_rows`' neutral rows (the model jed-gui draws), painted into the
//! ratatui buffer: a shell tab in an editor group (`render_shell`). A task tab in the bottom panel
//! is `panel_rows`' (the panel's `render` paints its `TermRows` with `paint_term` here).

use ratatui::Frame;
use ratatui::layout::{Position, Rect};

use crate::shell::ShellTab;
use crate::tasks::search::TermSearch;
use crate::term_rows::{TermRows, term_rows};
use crate::theme::Theme;
use jterm::draw::program_cursor;

/// Paints `term` into the frame: its base fill, each run converted to ratatui, the cursor.
pub(super) fn paint_term(f: &mut Frame, term: &TermRows, truecolor: bool) {
    let out = f.buffer_mut();
    let area = Rect::from(term.area);
    out.set_style(area, term.base.to_ratatui(truecolor));
    for (i, row) in term.rows.iter().enumerate() {
        let y = area.y + i as u16;
        for run in row {
            let x = area.x + run.col as u16;
            let room = area.right().saturating_sub(x) as usize;
            out.set_stringn(x, y, &run.text, room, run.style.to_ratatui(truecolor));
        }
    }
    if let Some((x, y)) = term.cursor {
        f.set_cursor_position(Position { x, y });
    }
}

/// Draws a shell tab's screen in `area` (the editor area less its scroll bar column: no tab
/// strip or info line). The caller resizes the run to `area` each frame and draws the bar;
/// `focused` shows the terminal cursor only on the live screen, as a task tab does. No `App`: the
/// caller still holds the group mutably. Returns the program's cursor shape when it placed the
/// terminal cursor.
pub fn render_shell(
    f: &mut Frame,
    area: Rect,
    shell: &ShellTab,
    theme: &Theme,
    focused: bool,
    search: Option<&TermSearch>,
) -> Option<jtui::terminal::CursorShape> {
    if area.width == 0 || area.height == 0 {
        return None;
    }
    let search = search.filter(|s| s.run == shell.run.id);
    let truecolor = theme.truecolor();
    let term = term_rows(&shell.run, theme, focused, search, area);
    paint_term(f, &term, truecolor);
    // The cursor is the terminal's (not the search field's) only without a search: its shape.
    if search.is_none() && term.cursor.is_some() {
        let parser = shell.run.screen();
        return program_cursor(parser.screen());
    }
    None
}
