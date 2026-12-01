//! A terminal's screen, from `term_rows`' neutral rows (the model jed-gui draws), painted into the
//! ratatui buffer: a task tab in the bottom panel (`render`), and a shell tab in an editor group
//! (`render_shell`). The task tab's frame (info line, scroll bar) is `render`'s; a shell tab's
//! scroll bar is the caller's.
//!
//! Render-time state written back: every running task's PTY is resized to the tab's area
//! (`layout::task_area`, its last column kept for the scroll bar `render` draws in
//! `layout::task_bar`), and `app.tasks.size` is set to it. A screen taller than the area (an
//! ended run that started bigger) is drawn from the row that keeps its last line in view.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use unicode_width::UnicodeWidthStr;

use crate::app::{App, Focus};
use crate::layout::{self, PanelTab, ScrollBarHit, ScrollTarget};
use crate::scrollbar::Scrollable;
use crate::shell::ShellTab;
use crate::tasks::RunId;
use crate::tasks::search::TermSearch;
use crate::term_rows::{TermRows, term_rows};
use crate::theme::Theme;
use jterm::draw::program_cursor;

/// Paints `term` into the frame: its base fill, each run converted to ratatui, the cursor.
fn paint_term(f: &mut Frame, term: &TermRows, truecolor: bool) {
    let out = f.buffer_mut();
    out.set_style(term.area, term.base.to_ratatui(truecolor));
    for (i, row) in term.rows.iter().enumerate() {
        let y = term.area.y + i as u16;
        for run in row {
            let x = term.area.x + run.col as u16;
            let room = term.area.right().saturating_sub(x) as usize;
            out.set_stringn(x, y, &run.text, room, run.style.to_ratatui(truecolor));
        }
    }
    if let Some((x, y)) = term.cursor {
        f.set_cursor_position(Position { x, y });
    }
}

/// Draws run `id` in the panel `panel` (border row included); `info` is what's left of the tab
/// strip's row: the "scrolled back" note, else the command (and its folder when not the root),
/// dimmed. Returns the run's scroll bar (`None` when the area is too small).
pub fn render(f: &mut Frame, panel: Rect, info: Rect, app: &mut App, id: RunId) -> Option<ScrollBarHit> {
    let content = layout::task_area(panel);
    if content.width == 0 || content.height == 0 {
        return None;
    }
    app.tasks.fit(content.height, content.width);
    let run = app.tasks.get(id)?;
    let focused =
        app.ui.focus == Focus::Panel && app.prompt.is_none() && app.palette.is_none() && app.cheat_sheet.is_none();
    let theme = &app.theme;
    let base = theme.get("panel");
    let below_tabs = Rect {
        y: content.y,
        height: content.height,
        ..panel
    };
    f.buffer_mut()
        .set_style(below_tabs, base.patch(theme.get("terminal.background")));

    let search = app.term_search.as_ref().filter(|s| s.run == id);
    let truecolor = theme.truecolor();
    let term = term_rows(run, theme, focused, search, content);
    let back = term.back;
    paint_term(f, &term, truecolor);
    // The scroll bar in the panel's last column (`task_area` kept it), over the terminal's
    // background.
    let look = super::scrollbar::look(app, ScrollTarget::Panel(PanelTab::Task(id)));
    let bar = super::scrollbar::render(
        f.buffer_mut(),
        layout::task_bar(panel),
        run.scrollable().scroll(),
        look,
        base.patch(theme.get("terminal.background")),
        theme,
    );
    let note = if back > 0 {
        format!("{back} lines back (Shift+PageDown, Ctrl+End)")
    } else {
        let command = run.command.replace(['\n', '\r', '\t'], " ");
        match run.cwd.strip_prefix(&app.workspace.root) {
            Ok(rel) if rel.as_os_str().is_empty() => command,
            Ok(rel) => format!("{command}  (in {})", rel.display()),
            Err(_) => format!("{command}  (in {})", run.cwd.display()),
        }
    };
    if info.width > 4 {
        let w = (note.width() as u16).min(info.width - 4);
        let x = info.x + info.width - w - 1;
        f.buffer_mut()
            .set_stringn(x, info.y, &note, w as usize, base.patch(theme.get("panel.dim")));
    }
    Some(bar)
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
