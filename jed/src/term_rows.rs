//! A shell tab's (and, later, a task's) `jterm` screen as neutral rows for both frontends (the
//! TUI paints them in `ui::task`, jed-gui natively): `term_rows` replicates `jterm::draw`'s
//! `draw_screen` + `draw_search` on a `canvas::Canvas` read back as `editor_rows::Run`s, so the
//! screen's cells (each `vt100::Cell` mapped through `Theme::terminal_neutral`, matching
//! `jtui::theme::Theme::terminal_cell`), the mouse selection in `editor.selection`, the search's
//! matches and bar, and the cursor paint identically from the same model.
//!
//! Positions are cells (`Run::col` from the area's left, rows from the area's top); styles are the
//! theme's neutral `jtui::style::Style`. `jterm::draw` itself stays (jmux uses it); this module
//! holds no app state and draws nothing.

use jtui::style::Style;
use ratatui::layout::{Position, Rect};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::canvas::Canvas;
use crate::editor_rows::Run;
use crate::tasks::Run as TermRun;
use crate::tasks::search::{self, TermSearch};
use crate::tasks::select::{top_row, viewport_row};
use crate::theme::Theme;
use jterm::draw::cursor_in;

/// What `term_rows` lays out: the cells of `area` (a shell tab's screen), the cursor cell and
/// how far the view is scrolled back.
#[derive(Debug, Clone)]
pub struct TermRows {
    pub area: crate::layout::CellRect,
    /// The area's background and default colours (`editor` over `terminal.background`, as
    /// `render_shell` fills it).
    pub base: Style,
    /// One entry per row of the area; runs in increasing column order (`Run::col` from the
    /// area's left), blank cells of the base style left out.
    pub rows: Vec<Vec<Run>>,
    /// The cursor's cell (absolute, as `area`): the terminal's while focused and live, the
    /// search field's while it has the keys.
    pub cursor: Option<(u16, u16)>,
    /// The screen's scrollback rows (0 = the live screen).
    pub back: usize,
    /// How far the rows are scrolled up, as a fraction of a row (`Run::scroll_frac`): `rows` holds
    /// one more row than `area` while it is above 0 (the frontend clips it).
    pub top_frac: f32,
}

/// The search bar's width at most (`" query  Aa  12 of 345 "`).
const SEARCH_WIDTH: u16 = 44;

/// Lays `run`'s screen out in `area` (the caller fills the background and resizes the run): the
/// cells from `top_row` (each `vt100::Cell` through `Theme::terminal_neutral`), the mouse
/// selection, the search's matches and bar, and the cursor. `focused` shows the terminal cursor
/// only on the live screen; `search` (already filtered to this run by the caller) draws its bar
/// and takes the cursor.
pub fn term_rows(run: &TermRun, theme: &Theme, focused: bool, search: Option<&TermSearch>, area: Rect) -> TermRows {
    let running = run.status().is_running();
    let frac = run.scroll_frac();
    let mut parser = run.screen();
    // A partly scrolled screen (a pixel frontend's wheel, only while scrolled back) lays one more
    // row out at the bottom, the next newer one, which the frontend clips; the rows are all
    // drawn `frac` of a row up.
    let extra = u16::from(frac > 0.0 && area.height > 0 && parser.screen().scrollback() > 0);
    let below: Vec<(Option<String>, Style)> = if extra == 1 {
        let back = parser.screen().scrollback();
        parser.screen_mut().set_scrollback(back - 1);
        let row = top_row(parser.screen(), area.height) + area.height - 1;
        let cells = (0..area.width)
            .map(|col| match parser.screen().cell(row, col) {
                Some(c) => (
                    c.has_contents().then(|| c.contents().to_string()),
                    theme.terminal_neutral(c),
                ),
                None => (None, theme.terminal_default()),
            })
            .collect();
        parser.screen_mut().set_scrollback(back);
        cells
    } else {
        Vec::new()
    };
    let screen = parser.screen();
    let top = top_row(screen, area.height);
    let base = theme.neutral("editor").patch(theme.neutral("terminal.background"));
    let default = theme.terminal_default();
    let mut canvas = Canvas::new(Rect {
        height: area.height + extra,
        ..area
    });
    let out = &mut canvas;
    for (col, (contents, style)) in below.iter().enumerate() {
        let (x, y) = (area.x + col as u16, area.y + area.height);
        out.set_stringn(x, y, " ", 1, *style);
        if let Some(contents) = contents {
            out.set_stringn(x, y, contents, 2, *style);
        }
    }
    for row in 0..area.height {
        for col in 0..area.width {
            let x = area.x + col;
            let y = area.y + row;
            let (contents, style) = match screen.cell(row + top, col) {
                Some(c) => (c.has_contents().then_some(c.contents()), theme.terminal_neutral(c)),
                None => (None, default),
            };
            // The cell's style first (a wide character's continuation cell and an empty cell are
            // blanks with the same style), then its symbol: `set_stringn` leaves a wide
            // character's second cell for the next column to write.
            out.set_stringn(x, y, " ", 1, style);
            if let Some(contents) = contents {
                out.set_stringn(x, y, contents, 2, style);
            }
        }
    }
    if let Some(selection) = run.selection()
        && let Some(bg) = theme.neutral("editor.selection").bg
    {
        // `contents_between`'s cells: the first row from its start column, the middle rows the
        // whole width, the last up to its end column; only the rows drawn here are painted.
        let ((start_line, start_col), (end_line, end_col)) = selection.rows();
        let back = screen.scrollback();
        let (start_row, end_row) = (viewport_row(start_line, back), viewport_row(end_line, back));
        let (first, last) = (top as isize, (top + area.height) as isize);
        for row in start_row.max(first)..=end_row.min(last - 1) {
            let (from, to) = match (row == start_row, row == end_row) {
                (true, true) => (start_col, end_col),
                (true, false) => (start_col, area.width),
                (false, true) => (0, end_col),
                (false, false) => (0, area.width),
            };
            let (from, to) = (from.min(area.width), to.min(area.width));
            if from < to {
                let y = area.y + (row - first) as u16;
                out.set_style(Rect::new(area.x + from, y, to - from, 1), Style::new().bg(bg));
            }
        }
    }
    let back = screen.scrollback();
    let mut cursor = None;
    if let Some(search) = search {
        cursor = draw_search(out, area, screen, top, search, theme, focused);
    } else if focused && running && back == 0 && !screen.hide_cursor() {
        let (row, col) = cursor_in(screen, top);
        if row < area.height && col < area.width {
            cursor = Some((area.x + col, area.y + row));
        }
    }
    TermRows {
        area: area.into(),
        base,
        rows: canvas.runs(base),
        cursor,
        back,
        top_frac: if extra == 1 { frac } else { 0.0 },
    }
}

/// The search's matches on the rows shown (`editor.findMatchHighlight`, the current one in
/// `editor.findMatch`) and its bar at the top right of `area`: the query, the case toggle and
/// "3 of 12". Returns the cursor cell (the query field's) while focused and the bar fits.
fn draw_search(
    out: &mut Canvas,
    area: Rect,
    screen: &vt100::Screen,
    top: u16,
    search: &TermSearch,
    theme: &Theme,
    focused: bool,
) -> Option<(u16, u16)> {
    let back = screen.scrollback();
    let (all, current) = (
        theme.neutral("editor.findMatchHighlight"),
        theme.neutral("editor.findMatch"),
    );
    for m in search::find_visible(screen, &search.field.text, search.case) {
        let row = viewport_row(m.line, back) - top as isize;
        if !(0..area.height as isize).contains(&row) {
            continue;
        }
        let style = if search.current == Some(m) { current } else { all };
        if let Some(bg) = style.bg {
            let (from, to) = (m.start.min(area.width), m.end.min(area.width));
            if from < to {
                let y = area.y + row as u16;
                out.set_style(Rect::new(area.x + from, y, to - from, 1), Style::new().bg(bg));
            }
        }
    }
    if area.width < 20 {
        return None;
    }
    let width = area.width.min(SEARCH_WIDTH);
    let rect = Rect::new(area.x + area.width - width, area.y, width, 1);
    let base = theme.neutral("dialog");
    let input = base.patch(theme.neutral("dialog.input"));
    let dim = base.patch(theme.neutral("palette.detail"));
    out.clear(rect);
    out.set_style(rect, base);
    let count = search.label();
    let count_w = (count.width() as u16).min(12);
    // " [query] Aa count "
    let field_w = width.saturating_sub(1 + 3 + count_w + 2).max(4);
    let field = Rect::new(rect.x + 1, rect.y, field_w, 1);
    let drawn = draw_field(
        out,
        field,
        &search.field,
        "Find in terminal",
        input,
        input.patch(theme.neutral("editor.selection")),
        dim,
    );
    let toggle = if search.case {
        "find.option.active"
    } else {
        "find.option"
    };
    out.set_stringn(
        field.x + field_w + 1,
        rect.y,
        "Aa",
        2,
        base.patch(theme.neutral(toggle)),
    );
    out.set_stringn(field.x + field_w + 4, rect.y, &count, count_w as usize, dim);
    focused.then_some((drawn.x, drawn.y))
}

/// The search field drawn onto `out` (copy `jtui::field_draw::draw_field` on the canvas): the
/// input scrolled to keep its cursor in view, the placeholder when empty, the selection in
/// `selected`. Returns where its cursor is (absolute cells).
fn draw_field(
    out: &mut Canvas,
    r: Rect,
    field: &jtui::field::TextField,
    placeholder: &str,
    style: Style,
    selected: Style,
    dim: Style,
) -> Position {
    out.set_style(r, style);
    if field.text.is_empty() {
        // Dimmed, but on the field's own fill (not the dialog's).
        let hint = Style {
            bg: style.bg,
            ..style.patch(dim)
        };
        out.set_stringn(r.x, r.y, placeholder, r.width as usize, hint);
        return Position { x: r.x, y: r.y };
    }
    let width = r.width as usize;
    let cursor_col: usize = field.text[..field.cursor].chars().map(|c| c.width().unwrap_or(0)).sum();
    let scroll = (cursor_col + 1).saturating_sub(width);
    let sel = field.selection().unwrap_or_default();
    let mut col = 0;
    for (i, c) in field.text.char_indices() {
        let w = c.width().unwrap_or(0);
        if col >= scroll && col + w - scroll <= width {
            let s = if sel.contains(&i) { selected } else { style };
            out.set_stringn(r.x + (col - scroll) as u16, r.y, c.to_string(), w, s);
        }
        col += w;
    }
    Position {
        x: r.x + (cursor_col - scroll).min(width.saturating_sub(1)) as u16,
        y: r.y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use ratatui::layout::Position;

    use crate::shell::ShellTab;
    use crate::tasks::select::Selection;
    use crate::tasks::{EnvNames, RunId, StartOptions, Status};
    use crate::theme::Theme as JedTheme;

    const START_OPTIONS: StartOptions = StartOptions {
        env: EnvNames {
            ipc: "TEST_IPC",
            terminal: "TEST_TERMINAL",
        },
        command_ring: 50,
    };

    fn theme() -> JedTheme {
        JedTheme::dark_plus(true)
    }

    /// A shell running `/bin/cat` (it stays up and prints nothing), `rows` x 20, `scrollback` rows.
    async fn shell(rows: u16, scrollback: usize) -> (ShellTab, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let shell = ShellTab::new(
            RunId(2),
            crate::shell::spec(Path::new("/bin/cat"), dir.path(), None),
            rows,
            20,
            Arc::new(|_| {}),
            scrollback,
            START_OPTIONS,
            1,
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while shell.run.status() != Status::Running {
            assert!(std::time::Instant::now() < deadline, "the shell started");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        (shell, dir)
    }

    /// `term` painted as `ui::task::paint_term` does (a copy, for the byte-identical comparison).
    fn paint_new(term: &TermRows, truecolor: bool) -> (ratatui::buffer::Buffer, Position) {
        let area = Rect::from(term.area);
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(area.width, area.height)).unwrap();
        terminal
            .draw(|f| {
                let out = f.buffer_mut();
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
            })
            .unwrap();
        let cursor = terminal.get_cursor_position().unwrap_or(Position { x: 0, y: 0 });
        (terminal.backend().buffer().clone(), cursor)
    }

    /// `render_shell` (the TUI's old path) as a ratatui buffer, for the byte-identical comparison.
    fn paint_old(
        shell: &ShellTab,
        theme: &JedTheme,
        focused: bool,
        search: Option<&TermSearch>,
        w: u16,
        h: u16,
    ) -> (ratatui::buffer::Buffer, Position) {
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        terminal
            .draw(|f| {
                jterm::draw::render_shell(f, Rect::new(0, 0, w, h), shell, theme, focused, search);
            })
            .unwrap();
        let cursor = terminal.get_cursor_position().unwrap_or(Position { x: 0, y: 0 });
        (terminal.backend().buffer().clone(), cursor)
    }

    fn assert_same(a: &ratatui::buffer::Buffer, b: &ratatui::buffer::Buffer, label: &str) {
        assert_eq!(a.area, b.area, "{label}: area");
        for y in 0..a.area.height {
            for x in 0..a.area.width {
                let (ca, cb) = (&a[(x, y)], &b[(x, y)]);
                assert_eq!(
                    (ca.symbol(), ca.fg, ca.bg, ca.modifier, ca.underline_color),
                    (cb.symbol(), cb.fg, cb.bg, cb.modifier, cb.underline_color),
                    "{label}: cell ({x},{y})"
                );
            }
        }
    }

    /// The terminal cursor's cell, only while focused, running and live (not scrolled back).
    #[tokio::test(flavor = "multi_thread")]
    async fn the_cursor_is_the_screens_while_focused_running_and_live() {
        let (shell, _dir) = shell(5, 100).await;
        shell.run.screen().process(b"hello world");
        let theme = theme();
        let term = term_rows(&shell.run, &theme, true, None, Rect::new(0, 0, 20, 5));
        assert_eq!(term.cursor, Some((11, 0)));
        assert_eq!(
            term_rows(&shell.run, &theme, false, None, Rect::new(0, 0, 20, 5)).cursor,
            None
        );
        for i in 0..20 {
            shell.run.screen().process(format!("\r\nline {i}").as_bytes());
        }
        shell.run.screen().screen_mut().set_scrollback(3);
        let scrolled = term_rows(&shell.run, &theme, true, None, Rect::new(0, 0, 20, 5));
        assert!(scrolled.back > 0, "scrolled back");
        assert_eq!(scrolled.cursor, None, "no cursor while scrolled back");
    }

    /// The mouse selection paints `editor.selection` over its cells.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_selection_paints_editor_selection() {
        let (shell, _dir) = shell(5, 100).await;
        shell.run.screen().process(b"abcde\r\nfghij");
        shell.run.set_selection(Selection {
            anchor: (0, 1),
            head: (0, 4),
        });
        let theme = theme();
        let term = term_rows(&shell.run, &theme, false, None, Rect::new(0, 0, 20, 5));
        let sel_bg = theme.neutral("editor.selection").bg;
        assert!(
            term.rows[0].iter().any(|r| r.style.bg == sel_bg && r.text == "bcd"),
            "the selected cells:\n{:?}",
            term.rows[0]
        );
    }

    /// The search bar draws its matches and the "n of m" count; focused, the cursor is its field's.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_search_bar_is_drawn() {
        let (shell, _dir) = shell(4, 0).await;
        shell.run.screen().process(b"pad\r\nfoo bar\r\nbar foo");
        let mut search = TermSearch::new(shell.run.id);
        search.field.text = "foo".into();
        search.field.cursor = 3;
        search.count = 2;
        search.index = Some(1);
        let hits = search::find_visible(shell.run.screen().screen(), "foo", false);
        assert_eq!(hits.len(), 2);
        search.current = Some(hits[1]);
        let theme = theme();
        let term = term_rows(&shell.run, &theme, true, Some(&search), Rect::new(0, 0, 60, 4));
        let top: String = term.rows[0].iter().map(|r| r.text.as_str()).collect();
        assert!(top.contains("2 of 2"), "{top:?}");
        assert!(term.cursor.is_some(), "focused: the field's cursor");
    }

    /// `term_rows` painted back paints the same cells and cursor as `jterm::draw`'s `render_shell`.
    #[tokio::test(flavor = "multi_thread")]
    async fn term_rows_paints_byte_identically_to_draw_screen() {
        let (shell, _dir) = shell(6, 0).await;
        shell.run.screen().process(b"pad\r\n");
        shell
            .run
            .screen()
            .process(b"\x1b[1;3;4;7;31;48;5;200mA\x1b[0m\x1b[2;38;2;1;2;3mB\x1b[0m\xe4\xb8\xadx\r\n");
        shell.run.screen().process(b"0123456789");
        shell.run.set_selection(Selection {
            anchor: (1, 0),
            head: (2, 5),
        });
        let mut search = TermSearch::new(shell.run.id);
        search.field.text = "x".into();
        search.field.cursor = 1;
        search.count = 1;
        search.index = Some(0);
        search.current = search::find_visible(shell.run.screen().screen(), "x", false)
            .first()
            .copied();
        let theme = theme();
        let (w, h) = (20, 6);
        let (old, old_cursor) = paint_old(&shell, &theme, true, Some(&search), w, h);
        let term = term_rows(&shell.run, &theme, true, Some(&search), Rect::new(0, 0, w, h));
        let (new, new_cursor) = paint_new(&term, theme.truecolor());
        assert_eq!(old_cursor, new_cursor, "cursor");
        assert_same(&old, &new, "term_rows vs draw_screen");
    }

    /// The same, in 256-colour mode, with an indexed 16–255 colour unselected (foreground and
    /// background) and an RGB colour: the truecolor test can't cover the 16–255 arm (there the
    /// screen keeps the index and the neutral model its RGB, so the cells differ in kind) nor the
    /// `!truecolor` RGB arm, which this one's cells exercise.
    #[tokio::test(flavor = "multi_thread")]
    async fn term_rows_matches_draw_screen_in_256_colour_mode() {
        let (shell, _dir) = shell(4, 0).await;
        shell
            .run
            .screen()
            .process(b"\x1b[38;5;200mA\x1b[0m \x1b[48;5;196mB\x1b[0m \x1b[38;2;1;2;3mC\x1b[0m \x1b[31mD\x1b[0m\r\n");
        let theme = JedTheme::dark_plus(false);
        let (w, h) = (20, 4);
        let (old, old_cursor) = paint_old(&shell, &theme, true, None, w, h);
        let term = term_rows(&shell.run, &theme, true, None, Rect::new(0, 0, w, h));
        let (new, new_cursor) = paint_new(&term, theme.truecolor());
        assert_eq!(old_cursor, new_cursor, "cursor");
        assert_same(&old, &new, "term_rows vs draw_screen in 256 colours");
    }
}
