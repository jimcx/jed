//! What the GUI frontend (jed-gui) calls beside `handle_event` / `mouse_on`: the event loop's
//! steps it can't borrow from `run` (waiting for background results and timers without holding
//! the `App`), the editor's layout, and the quit / redraw flags. The TUI's `run` uses the same
//! `handle_app_event` / `on_timer`; the opaque `Wake` and `Deadline` keep `AppEvent` and `Timer`
//! private.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use tokio::sync::mpsc;

use ratatui::layout::{Position, Rect};

use super::mouse::Drag;
use super::mouse_hit::{diff_cell, diff_point_in, hex_point_in, rel_cell, term_point, text_point_at};
use super::tab_drag::{DropArea, TabDrop, drop_in_areas};
use super::{App, AppEvent, Focus, Level, Timer};
use crate::buffer::file::Eol;
use crate::buffer::pos::{self, ByteIdx};
use crate::buffer::undo::EditKind;
use crate::diff_rows::{DiffRows, diff_rows};
use crate::edit::WordWrap;
use crate::editor_rows::{EditorRows, Overlay, editor_rows};
use crate::explorer_rows::{ExplorerRow, explorer_rows};
use crate::find::Field as FindField;
use crate::find_rows::{self, FindView, find_view};
use crate::hex_rows::{HexRows, Overlay as HexOverlay, hex_rows};
use crate::history;
use crate::history_rows::{CommitText, EntryText, HistoryCells, HistoryRow, SideHistory, placeholder};
use crate::layout::{CellRect, DiffHit, GroupId, HexHit, PanelTab, ScrollTarget, SidePanel, bar_and_rest, task_area};
use crate::mouse_target::{
    BarPoint, Button, DragPoint, EditorHit, FindPart, HexPart, MouseAction, MouseTarget, OverlayPart, PalettePart,
    PanelHit, PeekPart, PointerKind, ReviewPart, ScmPart, SearchPart, SideHit, Special, TextPoint, ViewPoint,
};
use crate::panel_rows::{PanelInput, PanelView, panel_view};
use crate::problems;
use crate::review_rows::{ReviewEnv, SideReview, side_review};
use crate::scm_rows::{self, ScmRow, scm_rows};
use crate::scrollbar::{Scroll, Scrollable};
use crate::scrollbar_rows::{BarPlace, BarView, GroupBarViews, GroupBars, MarksView};
use crate::search_rows::{self, SideSearch, field_text, result_rows};
use crate::selection::{Selection, Selections};
use crate::side_sections::split;
use crate::status_rows::{self, StatusView};
use crate::tab_bar::{TabBar, tab_bar};
use crate::tasks::TerminalScroll;
use crate::term_rows::{TermRows, term_rows};
use crate::tools_rows::{ToolRow, tool_rows};
use crate::view::TextScroll;
use jtui::scrollbar_draw::{Look, ScrollBarHit, take_column, take_row};
use jtui::split::Divider;

/// What woke the event loop: a background result or a timer that came due. Hand it to
/// `App::handle_wake`.
pub struct Wake(WakeKind);

enum WakeKind {
    Event(Box<AppEvent>),
    Timer(Timer),
}

/// A wait for the app's earliest pending deadline (`App::deadline`); it borrows nothing from the
/// app. Forever when none is pending. Must be created and polled with the tokio runtime entered.
pub struct Deadline(Pin<Box<dyn Future<Output = Timer>>>);

/// The receiving end of the background results, taken out of the `App` (`App::detach_events`) so
/// a task can wait on it while the app stays in its entity.
pub struct EventSource {
    rx: mpsc::UnboundedReceiver<AppEvent>,
}

impl EventSource {
    /// Waits for the next background result or `deadline`, whichever is first. `None` when every
    /// sender is gone (the app was dropped). Cancel-safe: dropping the future loses nothing, so
    /// the caller can start over with a fresh `Deadline` when input changed the app's timers.
    pub async fn wait(&mut self, deadline: &mut Deadline) -> Option<Wake> {
        tokio::select! {
            ev = self.rx.recv() => ev.map(|ev| Wake(WakeKind::Event(Box::new(ev)))),
            timer = &mut deadline.0 => Some(Wake(WakeKind::Timer(timer))),
        }
    }

    /// A result that is already queued, if any (to drain a burst into one frame).
    pub fn try_next(&mut self) -> Option<Wake> {
        self.rx.try_recv().ok().map(|ev| Wake(WakeKind::Event(Box::new(ev))))
    }
}

impl App {
    /// Starts the background work (watching, the first listing, language servers): once, from
    /// inside the entered runtime.
    pub fn begin(&mut self) {
        self.gui = true;
        self.start();
    }

    /// Checks every open file against disk now (what a file watcher's event does): for a test
    /// of a scratch app, which has no watcher.
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn check_files_now(&mut self) {
        self.check_open_files(|_| true);
    }

    /// Turns off the watchers (the files, the config): for a scratch app in a test.
    pub fn disable_file_watching(&mut self) {
        self.watch_files = false;
    }

    /// Turns the files' watcher on before `begin`, as a non-test start does: for a test (a
    /// scratch app has it off) that exercises file-change detection. Test builds leave it off
    /// because the macOS FSEvents watcher is pathologically expensive: `notify` rebuilds its
    /// stream on every `watch` and pegs `fseventsd`.
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn enable_file_watching(&mut self) {
        self.watch_files = true;
    }

    /// Takes the background results' receiver out of the app: after this `pump_app_events` finds
    /// nothing and the caller feeds `Wake`s from the source to `handle_wake`.
    pub fn detach_events(&mut self) -> EventSource {
        let (_, parked) = mpsc::unbounded_channel();
        EventSource {
            rx: std::mem::replace(&mut self.rx, parked),
        }
    }

    /// The wait for the earliest pending deadline (the fs-event batch, debounces, hover and
    /// completion rests, crash backups, …). Create it after each turn: the deadlines move.
    pub fn deadline(&self) -> Deadline {
        Deadline(Box::pin(self.next_timer()))
    }

    /// Takes in what woke the loop: a background result or a due timer.
    pub fn handle_wake(&mut self, wake: Wake) {
        match wake.0 {
            WakeKind::Event(ev) => self.handle_app_event(*ev),
            WakeKind::Timer(timer) => self.on_timer(timer),
        }
    }

    /// Takes in every background result already queued (when the receiver wasn't detached): what
    /// a test calls between steps. Returns how many.
    pub fn pump_app_events(&mut self) -> usize {
        let mut n = 0;
        while let Ok(ev) = self.rx.try_recv() {
            self.handle_app_event(ev);
            n += 1;
        }
        n
    }

    /// Runs the timers whose deadline has passed (the tokio runtime must be entered). Returns how
    /// many fired.
    pub fn fire_due_timers(&mut self) -> usize {
        let mut n = 0;
        // A handler can re-arm its timer; the bound keeps a handler that never settles from
        // spinning.
        while n < 64 {
            let mut wait = Box::pin(self.next_timer());
            let mut cx = Context::from_waker(Waker::noop());
            match wait.as_mut().poll(&mut cx) {
                Poll::Ready(timer) => self.on_timer(timer),
                Poll::Pending => break,
            }
            n += 1;
        }
        n
    }

    /// Runs `cmd` as a key bound to it would, with the steps after it (what the TUI's key handling
    /// does): the way a frontend starts a feature without a key (a menu, a test).
    pub fn run_command(&mut self, cmd: crate::command::Command) {
        self.needs_redraw = true;
        self.input_turn(|app| app.execute(cmd));
    }

    /// Whether something has asked for a redraw since the last turn (without clearing it).
    pub fn redraw_pending(&self) -> bool {
        self.needs_redraw
    }

    /// Whether something asked for a redraw since the last call (clears it, as a frame would).
    pub fn take_redraw(&mut self) -> bool {
        std::mem::take(&mut self.needs_redraw)
    }

    /// Makes the fs-change batch timer due now (tests of `fire_due_timers`).
    #[cfg(test)]
    pub fn test_arm_fs_timer_now(&mut self) {
        self.fs_deadline = Some(tokio::time::Instant::now() - std::time::Duration::from_millis(50));
    }

    /// Shows a frontend's warning (an editor font it had to replace) as a notification, logged.
    pub fn warn(&mut self, text: String) {
        self.notify(Level::Warning, text);
    }

    /// Asks for a redraw (the window resized, a frontend setting changed).
    pub fn request_redraw(&mut self) {
        self.needs_redraw = true;
    }

    /// Whether a command asked to quit: the frontend then calls `shutdown` and closes its window.
    pub fn should_quit(&self) -> bool {
        self.should_quit
    }

    /// Lays out group `group`'s active text tab in `cols` x `rows` cells (gutter included): what the
    /// TUI's `ui::editor` draws, from the same `editor_rows` model. Fits the view to the size
    /// (revealing the cursor as asked); only the focused group shows the cursor. `None` when the
    /// active tab is not a text editor. The layout carries the grid (and inline blame) the
    /// pointer resolves.
    pub fn group_layout(&mut self, group: GroupId, cols: usize, rows: usize) -> Option<GroupLayout> {
        let focused = self.editor_takes_input() && group == self.groups.active;
        let wrapping = self.word_wrap() == WordWrap::On;
        let whitespace = self.render_whitespace();
        let blame = self.blame.on;
        let tab = self.groups.get_mut(group)?.active_tab_mut()?;
        let buf = self.buffers.get_mut(tab.buffer)?;
        let overlay = Overlay::for_tab(focused, &self.find, true, tab.buffer, buf, whitespace, blame, wrapping);
        let editor = editor_rows(buf, &mut tab.view, &self.theme, &self.settings, overlay, cols, rows);
        let hit = GroupHits {
            group,
            grid: EditorGrid {
                gutter_cols: editor.gutter_cols,
                text_cols: editor.text_cols,
                rows,
            },
            blame_hash: editor.blame_hash.as_ref().map(|h| {
                (
                    CellRect::new((editor.gutter_cols + h.col) as u16, h.row as u16, h.cells as u16, 1),
                    h.id.clone(),
                )
            }),
            ..GroupHits::default()
        };
        Some(GroupLayout {
            group,
            content: GroupContent::Text,
            rows: GroupRows::Text(editor),
            hit,
        })
    }

    /// Where group `group`'s scroll bars and marks column go in `area` (its whole editor rect):
    /// the rows' area left for them, the bars' places and the marks column. The vertical bar takes
    /// the last column (every text, diff, hex and shell tab); a text or diff tab keeps the column
    /// left of it for its marks (always, so nothing reflows; not in single file mode), and the
    /// last row for the horizontal bar when the widest line drawn is wider than its text area or
    /// it is scrolled sideways (from the sizes the last layout wrote, as the TUI does). `None`
    /// when the group has no tab or shows one the GUI scrolls in pixels (a Markdown preview) or the
    /// splash. The rows are laid out in `content`.
    pub fn group_bar_geometry(&self, group: GroupId, area: Rect) -> Option<GroupBars> {
        let g = self.any_group(group)?;
        let single = self.mode.is_single();
        let wrapping = self.word_wrap() == WordWrap::On;
        let (marks, hbar) = if let Some(t) = g.active_tab() {
            let view = &t.view;
            (
                !single,
                !wrapping && view.scroll_width.wants_bar(view.width, view.left_col),
            )
        } else if let Some(d) = g.active_diff() {
            (!single, d.scroll_width.wants_bar(d.text_width, d.left_col))
        } else if g.active_hex().is_some() || g.active_shell().is_some() {
            (false, false)
        } else {
            return None;
        };
        let mut content = area;
        let mut bar = take_column(&mut content);
        let marks = if marks { take_column(&mut content) } else { None };
        let reserve = hbar && bar.is_some();
        let hrow = if reserve { take_row(&mut content) } else { None };
        if hrow.is_some()
            && let Some(b) = &mut bar
        {
            b.height = b.height.saturating_sub(1);
        }
        let is_diff = g.active_diff().is_some();
        let vertical = bar.map(|r| {
            // A diff tab's header takes the bar's first row.
            let track = if is_diff {
                Rect {
                    y: r.y + 1,
                    height: r.height.saturating_sub(1),
                    ..r
                }
            } else {
                r
            };
            BarPlace {
                target: ScrollTarget::Group(group),
                area: r,
                track,
            }
        });
        let horizontal = hrow.map(|row| BarPlace {
            target: ScrollTarget::Columns(group),
            // The corner cells beside the bars are the horizontal bar's too.
            area: Rect {
                x: area.x,
                width: area.width,
                ..row
            },
            track: row,
        });
        Some(GroupBars {
            content,
            hbar: reserve,
            vertical,
            marks,
            horizontal,
        })
    }

    /// The bars and marks column `bars` draws for group `group`, once its rows are laid out: the
    /// vertical bar's and horizontal bar's scroll, look and cells, and the marks column's. `text`
    /// is the text tab's (gutter columns, text columns) as `EditorRows` fitted it, so the
    /// horizontal bar's track starts after the gutter as the TUI's does. A sideways bar appearing
    /// or going (the last layout reserved a row or not) is `GroupBarViews::relayout`: the caller
    /// lays the rows out again with the other reserve, as the TUI's second draw does.
    pub fn group_bar_views(&mut self, group: GroupId, bars: &GroupBars, text: Option<(usize, usize)>) -> GroupBarViews {
        let dragged = self.scrollbar_dragged();
        let hover = self.ui.scrollbar_hover;
        let wrapping = self.word_wrap() == WordWrap::On;
        let (scroll, marks, hscroll, is_diff, is_shell, hwidth) = {
            let groups = if crate::group::is_terminal_group(group) {
                &mut self.terminals
            } else {
                &mut self.groups
            };
            let Some(g) = groups.get_mut(group) else {
                return GroupBarViews::default();
            };
            if let Some(t) = g.active_tab_mut() {
                let Some(buf) = self.buffers.get(t.buffer) else {
                    return GroupBarViews::default();
                };
                let scroll = TextScroll {
                    view: &mut t.view,
                    rope: &buf.rope,
                }
                .scroll();
                let marks = crate::scrollbar_rows::text_marks(buf, &mut t.view, wrapping);
                let hscroll = (!wrapping).then(|| Scroll::columns(&t.view.scroll_width, t.view.width, t.view.left_col));
                (scroll, Some(marks), hscroll, false, false, Some(t.view.width))
            } else if let Some(d) = g.active_diff_mut() {
                let scroll = d.scroll();
                let marks = crate::scrollbar_rows::diff_marks(d);
                let hscroll = Scroll::columns(&d.scroll_width, d.text_width, d.left_col);
                (scroll, Some(marks), Some(hscroll), true, false, None)
            } else if let Some(h) = g.active_hex_mut() {
                (h.scroll(), None, None, false, false, None)
            } else if let Some(s) = g.active_shell() {
                (TerminalScroll { run: &s.run }.scroll(), None, None, false, true, None)
            } else {
                return GroupBarViews::default();
            }
        };
        let theme = &self.theme;
        let editor = theme.neutral("editor");
        let base = if is_shell {
            editor.patch(theme.neutral("terminal.background"))
        } else {
            editor
        };
        let header = is_diff.then(|| theme.neutral("diffEditor.header"));
        let mut out = GroupBarViews::default();
        if let Some(place) = bars.vertical {
            let look = crate::scrollbar_rows::look(dragged, hover, place.target);
            let shown = Scroll {
                shown: scroll.shown || look == Look::Active,
                ..scroll
            };
            let hit = ScrollBarHit {
                track: place.track,
                thumb: shown.vthumb(place.track.height),
            };
            let rows = crate::scrollbar_rows::vertical_rows(place.area, place.track, scroll, look, base, header, theme);
            out.vertical = Some(BarView {
                target: place.target,
                area: place.area,
                track: place.track,
                base,
                hit,
                rows,
            });
        }
        if let (Some(area), Some(marks)) = (bars.marks, marks.as_ref()) {
            // The marks column keeps its full height (the horizontal bar's corner included); a
            // diff tab's header takes its first row, and its scroll already counts a content row
            // per drawn row.
            let track = if is_diff {
                Rect {
                    y: area.y + 1,
                    height: area.height.saturating_sub(1),
                    ..area
                }
            } else {
                area
            };
            let mscroll = if is_diff {
                scroll
            } else {
                Scroll {
                    height: scroll.height + usize::from(bars.hbar),
                    ..scroll
                }
            };
            let rows = crate::scrollbar_rows::mark_rows(area, track, mscroll, base, header, theme, marks);
            out.marks = Some(MarksView { area, base, rows });
        }
        if let Some(place) = bars.horizontal
            && let Some(hs) = hscroll
        {
            let look = crate::scrollbar_rows::look(dragged, hover, place.target);
            let track = if is_diff {
                place.track
            } else {
                // A text tab's sideways scroll covers its text columns, not the gutter.
                let (gutter, cols) = text.unwrap_or((0, hwidth.unwrap_or(0)));
                let gutter = (gutter as u16).min(place.track.width);
                let width = cols.min(usize::from(place.track.width.saturating_sub(gutter)));
                Rect {
                    x: place.track.x + gutter,
                    width: width as u16,
                    ..place.track
                }
            };
            let shown = Scroll {
                shown: hs.shown || look == Look::Active,
                ..hs
            };
            let hit = ScrollBarHit {
                track,
                thumb: shown.thumb(track.width),
            };
            let rows = crate::scrollbar_rows::horizontal_rows(place.area, track, hs, look, base, theme);
            out.horizontal = Some(BarView {
                target: place.target,
                area: place.area,
                track,
                base,
                hit,
                rows,
            });
        }
        // (Against the decision, not the row: an editor too short for it would ask every frame.)
        let wanted = hscroll.is_some_and(|s| s.shown);
        out.relayout = wanted != bars.hbar && bars.vertical.is_some();
        out
    }

    /// Lays group `group`'s active hex tab out in `cols` x `rows` cells: what the TUI's `ui::hex`
    /// paints, from the same `hex_rows`. Fits the tab to the size; the find widget's matches show
    /// on the active group's hex tab it searched, and only the focused group shows the caret
    /// cell. `None` when the active tab is not a hex view. The layout carries the text rect and
    /// inspector hit data the pointer resolves.
    pub fn group_hex(&mut self, group: GroupId, cols: u16, rows: u16) -> Option<GroupLayout> {
        let focused = self.editor_takes_input() && group == self.groups.active;
        let active = group == self.groups.active;
        let h = self.groups.get_mut(group)?.active_hex_mut()?;
        let find = (active && self.find.visible && self.find.hex.tab() == Some(h.id))
            .then(|| self.find.hex.query())
            .flatten();
        let overlay = HexOverlay::new(
            focused,
            find,
            self.hex_inspector,
            self.hex_byte_order,
            self.hex_group,
            &self.settings,
        );
        let hex = hex_rows(
            h,
            &self.theme,
            self.settings.hex_bytes_per_line,
            overlay,
            Rect::new(0, 0, cols, rows),
        );
        let hit = GroupHits {
            group,
            hex: Some((CellRect::from(hex.text), hex.hit.clone())),
            ..GroupHits::default()
        };
        Some(GroupLayout {
            group,
            content: GroupContent::Hex,
            rows: GroupRows::Hex(hex),
            hit,
        })
    }

    /// Lays group `group`'s active shell tab out in `cols` x `rows` cells: what the TUI's shell
    /// path paints, from the same `term_rows`. Fits the run to the size; only the focused group
    /// shows the terminal cursor, and the term search's bar shows over the run it stands on.
    /// `None` when the active tab is not a shell. A terminal-area group (`is_terminal_group`) is
    /// fetched from `self.terminals` and its focus is `Focus::Terminal`. The layout carries the
    /// screen's area the pointer resolves.
    pub fn group_shell(&mut self, group: GroupId, cols: u16, rows: u16) -> Option<GroupLayout> {
        let terminal = crate::group::is_terminal_group(group);
        let focused = if terminal {
            group == self.terminals.active
                && self.ui.focus == Focus::Terminal
                && self.prompt.is_none()
                && self.palette.is_none()
                && self.cheat_sheet.is_none()
                && self.keys.is_none()
        } else {
            self.editor_takes_input() && group == self.groups.active
        };
        let id = self.any_group(group)?.active_shell()?.run.id;
        self.fit_terminal(id, rows, cols);
        let search = self.term_search.as_ref().filter(|s| s.run == id);
        let shell = self.any_group(group)?.active_shell()?;
        let term = term_rows(&shell.run, &self.theme, focused, search, Rect::new(0, 0, cols, rows));
        let hit = GroupHits {
            group,
            shell: Some(CellRect::from(term.area)),
            ..GroupHits::default()
        };
        Some(GroupLayout {
            group,
            content: GroupContent::Shell,
            rows: GroupRows::Shell(term),
            hit,
        })
    }

    /// The bottom panel in `area` (its own cells: the frontend gives it the panel's region), from
    /// the same `panel_rows` model the TUI paints: the tab strip, the shown list or a task tab's
    /// terminal, and the hit data. Fits the list and the task run as `ui::panel` / `ui::task` do.
    /// `None` while the panel is hidden.
    pub fn panel_view(&mut self, area: Rect) -> Option<PanelView> {
        if !self.ui.panel_visible {
            return None;
        }
        let tab = self.ui.panel_tab;
        let focused = self.ui.focus == Focus::Panel && self.prompt.is_none() && self.palette.is_none();
        let term_focused = focused && self.cheat_sheet.is_none();
        let files = problems::files(&self.lsp.diagnostics, &self.buffers);
        let dragged = self.scrollbar_dragged();
        let hover = self.ui.scrollbar_hover;
        let input = PanelInput {
            tab,
            theme: &self.theme,
            focused,
            term_focused,
            files: &files,
            locations: self.locations.as_mut(),
            problems: &mut self.problems.list,
            tasks: &mut self.tasks,
            term_search: self.term_search.as_ref(),
            root: self.workspace.root.as_path(),
            tab_width: self.settings.tab_width,
            dragged,
            hover,
        };
        Some(panel_view(input, area))
    }

    /// What the pointer at panel-local cell (`x`, `y`) of `view` is over: a tab, a task tab's
    /// `×`, the list's row, the task terminal's cell, the scroll bar, or the border (its top row).
    pub fn panel_target(&mut self, view: &PanelView, x: i32, y: i32) -> MouseTarget {
        let (px, py) = cell_u16(x, y);
        let at = Position { x: px, y: py };
        if y == 0 {
            return MouseTarget::PanelBorder;
        }
        if let Some((_, id)) = view.closes.iter().find(|(r, _)| r.contains(at)) {
            return MouseTarget::PanelTabClose(*id);
        }
        if let Some((_, tab)) = view.tabs.iter().find(|(r, _)| r.contains(at)) {
            return MouseTarget::PanelTab(*tab);
        }
        if let Some((target, bar)) = &view.scrollbar
            && bar.track.contains(at)
        {
            let along = py.saturating_sub(bar.track.y);
            return MouseTarget::ScrollBar(BarPoint {
                target: *target,
                along,
                len: bar.track.height,
                thumb: bar.thumb.map(|t| t.contains(along)),
            });
        }
        let row = view
            .list
            .as_ref()
            .filter(|h| h.list.contains(at))
            .and_then(|h| h.rows.get((py.saturating_sub(h.list.y)) as usize).cloned());
        let term = match (self.ui.panel_tab, &view.term) {
            (PanelTab::Task(_), Some(_)) => Some(term_point(task_area(view.area), px, py)),
            _ => None,
        };
        MouseTarget::Panel(PanelHit { row, term })
    }

    /// The status bar in `cols` columns (one row), from the same `status_rows` model the TUI
    /// paints: its segments, the base colour and each clickable item's cells.
    pub fn status_view(&self, cols: u16) -> StatusView {
        status_rows::status_view(self, Rect::new(0, 0, cols, 1))
    }

    /// What the pointer at bar-local cell (`x`, `y`) of `view` is over: the problem counts, the
    /// indentation item, the language, the environment, else the bar itself, else nothing. Like
    /// the TUI's `handle_mouse`, a prompt swallows the mouse.
    pub fn status_target(&self, view: &StatusView, x: i32, y: i32) -> MouseTarget {
        if self.prompt.is_some() || x < 0 || y < 0 {
            return MouseTarget::Nothing;
        }
        let (px, py) = cell_u16(x, y);
        let at = Position { x: px, y: py };
        if !view.area.contains(at) {
            return MouseTarget::Nothing;
        }
        if view.problems.is_some_and(|r| r.contains(at)) {
            return MouseTarget::StatusProblems;
        }
        if view.indentation.is_some_and(|r| r.contains(at)) {
            return MouseTarget::StatusIndentation;
        }
        if view.language.is_some_and(|r| r.contains(at)) {
            return MouseTarget::StatusLanguage;
        }
        if view.environment.is_some_and(|r| r.contains(at)) {
            return MouseTarget::StatusEnvironment;
        }
        MouseTarget::Status
    }

    /// The mouse pointer's shape over `target`, the frontend-neutral form a GUI maps to its own
    /// cursor. A drag in progress keeps its shape wherever the pointer goes (as the TUI's
    /// `pointer_at` does); otherwise text is the I-beam, a border its resize arrow, anything
    /// clickable a hand and a terminal screen its program's own shape (OSC 22). The TUI resolves
    /// the same shapes from its `HitMap`, but has no hand over clickable items.
    pub fn pointer_for(&self, target: &MouseTarget) -> crate::terminal::Pointer {
        use crate::terminal::Pointer;
        let divider = |d: &Divider| match d.dir {
            crate::layout::SplitDir::Right => Pointer::ColResize,
            crate::layout::SplitDir::Down => Pointer::RowResize,
        };
        match &self.drag {
            Some(Drag::SideBorder) => return Pointer::ColResize,
            Some(
                Drag::PanelBorder
                | Drag::TerminalBorder
                | Drag::HistoryDivider
                | Drag::FileHistoryDivider
                | Drag::ReviewDivider(_),
            ) => return Pointer::RowResize,
            Some(Drag::Divider(d)) => return divider(d),
            Some(
                Drag::Text { .. }
                | Drag::AddedText { .. }
                | Drag::Column
                | Drag::Diff(_)
                | Drag::Markdown(_)
                | Drag::Hex(_)
                | Drag::Field(_),
            ) => return Pointer::Text,
            // A press reported to a terminal's program keeps the shape the program asked for,
            // wherever the pointer goes (the TUI's `Drag::Report` arm).
            Some(Drag::Report { run, .. }) => {
                return self
                    .terminal_run_by_id(*run)
                    .and_then(|r| r.pointer())
                    .map_or(Pointer::Default, Pointer::Named);
            }
            _ => {}
        }
        match target {
            MouseTarget::SideBorder => Pointer::ColResize,
            MouseTarget::PanelBorder
            | MouseTarget::TerminalBorder
            | MouseTarget::HistoryDivider
            | MouseTarget::FileHistoryDivider => Pointer::RowResize,
            MouseTarget::Divider(d) => divider(d),
            MouseTarget::Editor(hit) => match &hit.view {
                ViewPoint::Text(Some(p)) if p.in_text => Pointer::Text,
                ViewPoint::Diff(p) => {
                    if p.button.is_some() || p.revert.is_some() || p.apply.is_some() {
                        Pointer::Named("pointer")
                    } else if p.cell.is_some() {
                        Pointer::Text
                    } else {
                        Pointer::Default
                    }
                }
                ViewPoint::Hex(p) => match p.part {
                    HexPart::Follow(_) | HexPart::Toggle => Pointer::Named("pointer"),
                    _ if p.cell.is_some() => Pointer::Text,
                    _ => Pointer::Default,
                },
                ViewPoint::Markdown(Some(_)) => Pointer::Text,
                // A shell screen is its program's: the shape it asked for (OSC 22) while it runs
                // on the live screen, else the terminal's own.
                ViewPoint::Terminal(_) => self
                    .any_group(hit.group)
                    .and_then(|g| g.active_shell())
                    .map_or(Pointer::Default, |s| Self::terminal_pointer(&s.run)),
                _ => Pointer::Default,
            },
            MouseTarget::SidePanel(hit) => pointer_side(hit),
            MouseTarget::Banner(_, Some(_))
            | MouseTarget::Icon(_)
            | MouseTarget::ExplorerRow(_)
            | MouseTarget::FileHistoryHeader
            | MouseTarget::FileHistoryRow(_)
            | MouseTarget::HistoryHeader
            | MouseTarget::HistoryRow(_)
            | MouseTarget::Tab(..)
            | MouseTarget::TabClose(..)
            | MouseTarget::TabArrow(..)
            | MouseTarget::NewTab(_)
            | MouseTarget::ScrollBar(_)
            | MouseTarget::PanelTab(_)
            | MouseTarget::PanelTabClose(_)
            | MouseTarget::StatusProblems
            | MouseTarget::StatusIndentation
            | MouseTarget::StatusLanguage
            | MouseTarget::StatusEnvironment
            | MouseTarget::TitleButton(_) => Pointer::Named("pointer"),
            MouseTarget::Panel(hit) => {
                if hit.row.is_some() {
                    Pointer::Named("pointer")
                } else if hit.term.is_some() {
                    // The panel's task screen, as a shell tab's: its program's shape.
                    match self.ui.panel_tab {
                        PanelTab::Task(id) => self.tasks.get(id).map_or(Pointer::Default, Self::terminal_pointer),
                        _ => Pointer::Default,
                    }
                } else {
                    Pointer::Default
                }
            }
            MouseTarget::Find { part, .. } => match part {
                FindPart::Input(..) => Pointer::Text,
                _ => Pointer::Named("pointer"),
            },
            MouseTarget::Palette(PalettePart::Input(_)) => Pointer::Text,
            MouseTarget::Palette(PalettePart::Row(_)) => Pointer::Named("pointer"),
            MouseTarget::Hover { link: true }
            | MouseTarget::Completion { row: Some(_) }
            | MouseTarget::CodeActions { row: Some(_) }
            | MouseTarget::ContextMenu { item: Some(_) }
            | MouseTarget::QuickDiff(PeekPart::Stage | PeekPart::Close)
            | MouseTarget::CheatSheet(OverlayPart::Bar(_) | OverlayPart::Row(_))
            | MouseTarget::Keys(OverlayPart::Bar(_) | OverlayPart::Row(_)) => Pointer::Named("pointer"),
            MouseTarget::QuickDiff(PeekPart::Body) => Pointer::Text,
            _ => Pointer::Default,
        }
    }

    /// A pointer event over the status bar: a prompt or an overlay takes it (as over every other
    /// GUI surface); else `target` goes through `mouse_on` with the usual post-input steps.
    pub fn status_mouse(&mut self, target: MouseTarget, action: MouseAction) {
        if self.mouse_taken() {
            return;
        }
        if !action.is_move() {
            self.needs_redraw = true;
        }
        self.note_input();
        self.input_turn(|app| app.mouse_on(target, action));
    }

    /// Whether a drag that started in the panel (its border, a scroll bar, a task terminal) is in
    /// progress: the frontend then sends the pointer's moves and release to `panel_mouse`.
    pub fn panel_dragging(&self) -> bool {
        matches!(
            self.drag,
            Some(
                Drag::PanelBorder
                    | Drag::ScrollBar {
                        target: ScrollTarget::Panel(_),
                        ..
                    }
                    | Drag::Terminal { .. }
                    | Drag::Report { .. }
            )
        )
    }

    /// A pointer event over the panel. `target` is what is under the pointer, `at` where it is
    /// (the window row a drag of the border would resize to, the scroll bar track a thumb drag is
    /// on). A drag in progress takes its moves and release; everything else goes to `mouse_on`.
    pub fn panel_mouse(&mut self, target: MouseTarget, at: PanelPoint, action: MouseAction) {
        if self.mouse_taken() {
            return;
        }
        if !action.is_move() {
            self.needs_redraw = true;
        }
        self.note_input();
        self.input_turn(|app| {
            let point = match app.drag {
                Some(Drag::PanelBorder) => DragPoint::PanelBorder {
                    row: at.row,
                    terminal_top: Some(at.bottom),
                },
                Some(Drag::ScrollBar {
                    target: ScrollTarget::Panel(_),
                    ..
                }) => DragPoint::ScrollBar {
                    along: at.bar_along,
                    len: at.bar_len,
                },
                Some(Drag::Terminal { .. } | Drag::Report { .. }) => {
                    DragPoint::Terminal(term_point(task_area(at.area), at.x, at.y))
                }
                _ => DragPoint::None,
            };
            match action.kind {
                PointerKind::Move {
                    button: Some(Button::Left),
                } if app.panel_dragging() => app.drag_move(&target, point, action),
                PointerKind::Up(Button::Left) if app.panel_dragging() => app.drag_end(&target, point, action),
                _ => app.mouse_on(target, action),
            }
        });
    }

    /// What group `group`'s active Markdown preview shows: its blocks for the frontend to
    /// typeset, its scroll in pixels and selection. Takes the scroll-to-source request (`follow`)
    /// the tab holds. `None` when the active tab is not a preview.
    pub fn group_markdown(&mut self, group: GroupId) -> Option<MarkdownView> {
        let m = self.groups.get_mut(group)?.active_markdown_mut()?;
        Some(MarkdownView {
            tab: m.id,
            revision: m.revision,
            blocks: m.blocks.clone(),
            scroll: m.scroll_px,
            follow: m.gui_follow.take(),
            selection: m.rich,
        })
    }

    /// Group `group`'s preview's scroll in pixels.
    pub fn markdown_scroll(&self, group: GroupId) -> Option<f32> {
        self.groups.get(group)?.active_markdown().map(|m| m.scroll_px)
    }

    /// The frontend scrolled group `group`'s preview to `px` (clamped by it to its document).
    pub fn markdown_set_scroll(&mut self, group: GroupId, px: f32) {
        if let Some(m) = self.groups.get_mut(group).and_then(|g| g.active_markdown_mut())
            && m.scroll_px != px
        {
            m.scroll_px = px;
            self.needs_redraw = true;
        }
    }

    /// The wheel scrolled group `group`'s preview by `px` (positive: down): it stops following
    /// the source until the source scrolls again.
    pub fn markdown_scroll_by(&mut self, group: GroupId, px: f32) {
        if let Some(m) = self.groups.get_mut(group).and_then(|g| g.active_markdown_mut()) {
            m.following = false;
            m.gui_follow = None;
            m.scroll_px = (m.scroll_px + px).max(0.);
            self.needs_redraw = true;
        }
    }

    /// A press in group `group`'s preview at text offset `at` (into the rendered text, `None`:
    /// not over text): focuses the group and starts a selection there (`extend`: from the
    /// current one's anchor); a press on no text drops the selection.
    pub fn markdown_press(&mut self, group: GroupId, at: Option<usize>, extend: bool) {
        self.focus_group(group);
        if let Some(m) = self.groups.get_mut(group).and_then(|g| g.active_markdown_mut()) {
            m.rich = match (at, m.rich) {
                (Some(at), Some((anchor, _))) if extend => Some((anchor, at)),
                (Some(at), _) => Some((at, at)),
                (None, _) => None,
            };
        }
        self.needs_redraw = true;
    }

    /// The pointer moved to text offset `at` with the selection started: its head follows.
    pub fn markdown_extend(&mut self, group: GroupId, at: usize) {
        if let Some(m) = self.groups.get_mut(group).and_then(|g| g.active_markdown_mut())
            && let Some((_, head)) = &mut m.rich
            && *head != at
        {
            *head = at;
            self.needs_redraw = true;
        }
    }

    /// Lays group `group`'s active diff tab out in `cols` x `rows` cells: what the TUI's
    /// `ui::diff` paints, from the same `diff_rows`. Fits the tab to the size; the find
    /// widget's matches show on the active group's diff it searched, inline blame on a review
    /// diff, and only the focused group shows the caret cell. `None` when the active tab is not
    /// a diff. The layout carries the diff's buttons, columns and blame hash the pointer resolves.
    pub fn group_diff(&mut self, group: GroupId, cols: u16, rows: u16) -> Option<GroupLayout> {
        let focused = self.editor_takes_input() && group == self.groups.active;
        let active = group == self.groups.active;
        let tab_width = self.settings.tab_width;
        let now = self.review.clock.unwrap_or_else(crate::forge::time::now);
        let d = self.groups.get_mut(group)?.active_diff_mut()?;
        // The find widget's matches, over the active group's diff (the one it searched).
        let find = (active && self.find.visible && self.find.diff.is_current(d.id, d.doc_key()))
            .then(|| self.find.diff.matcher())
            .flatten();
        // Inline blame on a review diff: from the file's buffer (opened with the tab).
        let blame = (self.blame.on && d.pair.is_review())
            .then(|| self.buffers.find_path(&d.path).and_then(|b| self.buffers.get(b)))
            .flatten();
        let diff = diff_rows(
            d,
            &self.theme,
            tab_width,
            focused,
            find,
            now,
            blame,
            Rect::new(0, 0, cols, rows),
        );
        let hit = GroupHits {
            group,
            diff: Some(diff.hit.clone()),
            blame_hash: diff
                .hit
                .blame_hash
                .as_ref()
                .map(|(r, id)| (CellRect::from(*r), id.clone())),
            ..GroupHits::default()
        };
        Some(GroupLayout {
            group,
            content: GroupContent::Diff,
            rows: GroupRows::Diff(diff),
            hit,
        })
    }

    /// A forge-free review for jed-gui's tests: one file `a.txt` against `base` (the merge base, a
    /// commit of the open repository) with an open thread on its first right line, and that
    /// file's review diff tab open.
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn demo_review_diff(&mut self, base: &str) {
        use crate::forge::Side;
        use crate::review::Content;
        use crate::review_anchor::Placement;
        crate::review_rows::demo_review(&mut self.review, 1, 1, 0);
        if let Content::Loaded(r) = &mut self.review.content {
            r.merge_base = Some(base.into());
            r.files[0].path = "a.txt".into();
            let t = &mut r.threads[0];
            t.thread.anchor.path = "a.txt".into();
            t.thread.anchor.commit = base.into();
            t.place = Placement::Placed {
                side: Side::Right,
                lines: 0..1,
            };
        }
        self.review.generation += 1;
        self.review_open_file("a.txt");
    }

    /// Two diagnostics on the active buffer's path (an error and a warning), so the status bar's
    /// problem counts show, for jed-gui's tests.
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn demo_diagnostics(&mut self) {
        use crate::buffer::pos::{LspPos, PosEncoding};
        use crate::diagnostics::{Diagnostic, Severity};
        use crate::lsp::ServerId;
        use crate::lsp::diagnostics::{Item, Published};
        let Some(path) = self.active_buffer().map(|b| b.path.clone()) else {
            return;
        };
        let item = |severity| Item {
            start: LspPos { line: 0, character: 0 },
            end: LspPos { line: 0, character: 1 },
            diag: std::sync::Arc::new(Diagnostic {
                severity,
                message: "demo".into(),
                source: None,
                code: None,
                raw: serde_json::Value::Null,
            }),
        };
        self.lsp.diagnostics.publish(
            ServerId::SPELL,
            PosEncoding::Utf8,
            Published {
                path,
                version: None,
                items: vec![item(Severity::Error), item(Severity::Warning)],
            },
        );
    }

    /// A shell tab in the active editor group, for jed-gui's tests (the command opens one in the
    /// terminal area).
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn demo_shell(&mut self) {
        self.new_shell_in_editor();
    }

    /// A task run shown in the bottom panel, for jed-gui's tests: a deterministic command that
    /// ends, its tab focused.
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn demo_task(&mut self) -> crate::tasks::RunId {
        use std::collections::BTreeMap;
        let template = crate::tasks::Template {
            name: "demo".into(),
            task: crate::tasks::Task {
                command: "printf 'hello'; exit 0".into(),
                cwd: None,
                env: BTreeMap::new(),
            },
            source: crate::tasks::Source::User,
        };
        let id = self.start_task(&template).expect("the demo task starts");
        self.focus_panel(PanelTab::Task(id));
        id
    }

    /// Whether the keymap binds `key` in the current context (what `handle_event` would run): the
    /// frontend asks before it leaves a character-making key, macOS's Option, to the input method.
    pub fn binds(&self, key: &crossterm::event::KeyEvent) -> bool {
        self.keymap.lookup(key, self.context()).is_some()
    }

    /// The editor has the keyboard: it is focused and no prompt, palette or overlay is open.
    fn editor_takes_input(&self) -> bool {
        self.ui.focus == Focus::Editor
            && self.prompt.is_none()
            && self.palette.is_none()
            && self.cheat_sheet.is_none()
            && self.keys.is_none()
    }

    /// The place in the active text tab's text under the cell (`x`, `y`) of `grid`; `clamp` pulls
    /// a cell outside the text area to its edge (a drag), else a cell above or below it gives
    /// `None` and one left of the text means its first column.
    fn grid_point(&mut self, group: GroupId, grid: EditorGrid, x: i32, y: i32, clamp: bool) -> Option<TextPoint> {
        let text = Rect {
            x: grid.gutter_cols.min(u16::MAX as usize) as u16,
            y: 0,
            width: grid.text_cols.min(u16::MAX as usize) as u16,
            height: grid.rows.min(u16::MAX as usize) as u16,
        };
        let (x, y) = (
            x.clamp(0, i32::from(u16::MAX)) as u16,
            y.clamp(0, i32::from(u16::MAX)) as u16,
        );
        let tab = self.groups.get_mut(group)?.active_tab_mut()?;
        let buf = self.buffers.get(tab.buffer)?;
        let tab_width = self.settings.for_buffer(buf).tab_width;
        text_point_at(&buf.rope, &mut tab.view, text, x, y, clamp, tab_width)
    }

    fn group_editor_target(&mut self, g: &GroupFrame, hit: Option<&GroupHits>, x: i32, y: i32) -> MouseTarget {
        let group = g.id;
        let (diff, hex, blame) = match hit {
            Some(h) => (h.diff.as_ref(), h.hex.as_ref(), h.blame_hash.as_ref()),
            None => (None, None, None),
        };
        if self.prompt.is_some() {
            return MouseTarget::Nothing;
        }
        // An inline blame's hash opens its commit.
        let special = match blame {
            Some((r, id))
                if x >= 0
                    && y >= 0
                    && r.contains((
                        x.clamp(0, i32::from(u16::MAX)) as u16,
                        y.clamp(0, i32::from(u16::MAX)) as u16,
                    )) =>
            {
                Special::BlameHash(id.clone())
            }
            _ => Special::None,
        };
        if let Some(h) = diff
            && self.any_group(group).is_some_and(|g| g.active_diff().is_some())
        {
            let (x, y) = (
                x.clamp(0, i32::from(u16::MAX)) as u16,
                y.clamp(0, i32::from(u16::MAX)) as u16,
            );
            return MouseTarget::Editor(EditorHit {
                group,
                view: diff_point_in(h, x, y),
                special,
            });
        }
        if let Some((text, panel)) = hex
            && self.any_group(group).is_some_and(|g| g.active_hex().is_some())
        {
            let (x, y) = (
                x.clamp(0, i32::from(u16::MAX)) as u16,
                y.clamp(0, i32::from(u16::MAX)) as u16,
            );
            return MouseTarget::Editor(EditorHit {
                group,
                view: hex_point_in(panel.as_ref(), Rect::from(*text), x, y),
                special,
            });
        }
        if self.any_group(group).is_some_and(|g| g.active_shell().is_some()) {
            let (x, y) = (
                x.clamp(0, i32::from(u16::MAX)) as u16,
                y.clamp(0, i32::from(u16::MAX)) as u16,
            );
            // `x`, `y` are editor-local (`workspace_target_under` subtracts the editor's origin),
            // so the screen's own (zero-origin) area is the one `group_shell` laid out.
            let area = hit
                .and_then(|h| h.shell)
                .map(Rect::from)
                .or_else(|| g.shell.as_ref().map(|t| t.area))
                .unwrap_or_else(|| Rect::new(0, 0, g.editor.width, g.editor.height));
            return MouseTarget::Editor(EditorHit {
                group,
                view: ViewPoint::Terminal(term_point(area, x, y)),
                special,
            });
        }
        if self.any_group(group).is_none_or(|g| g.active_tab().is_none()) {
            return MouseTarget::Nothing;
        }
        let grid = hit.map_or_else(|| g.default_grid(), |h| h.grid);
        MouseTarget::Editor(EditorHit {
            group,
            view: ViewPoint::Text(self.grid_point(group, grid, x, y, false)),
            special,
        })
    }

    /// The byte under cell (`x`, `y`) of `grid`, clamped into the text area (an input method's
    /// "character at this point").
    pub fn editor_byte_at(&mut self, grid: EditorGrid, x: i32, y: i32) -> Option<ByteIdx> {
        self.grid_point(self.groups.active, grid, x, y, true).map(|p| p.at)
    }

    /// The cell (column in the text area, row) of `at` in the active text tab when it is on
    /// screen and the text isn't wrapping (an input method's popup goes there); `None` otherwise.
    pub fn editor_cell_of(&mut self, at: ByteIdx, rows: usize, text_cols: usize) -> Option<(usize, usize)> {
        let tab = self.groups.active_group_mut().active_tab_mut()?;
        let buf = self.buffers.get(tab.buffer)?;
        let view = &tab.view;
        if view.wrapping {
            return None;
        }
        let tab_width = self.settings.for_buffer(buf).tab_width;
        let line = pos::line_of(&buf.rope, at);
        let row = line.checked_sub(view.top_line()).filter(|r| *r < rows)?;
        let col = pos::display_col(&buf.rope, at, tab_width)
            .0
            .checked_sub(view.left_col)?;
        (col < text_cols.max(1)).then_some((col, row))
    }

    /// How many cells wide bytes `start..end` are in the active text tab (tabs expanded, wide
    /// characters 2); 0 when they span lines or there is no text tab.
    pub fn editor_cells_between(&mut self, start: ByteIdx, end: ByteIdx) -> usize {
        let Some(tab) = self.groups.active_group_mut().active_tab_mut() else {
            return 0;
        };
        let Some(buf) = self.buffers.get(tab.buffer) else {
            return 0;
        };
        let rope = &buf.rope;
        if pos::line_of(rope, start) != pos::line_of(rope, end) {
            return 0;
        }
        let tab_width = self.settings.for_buffer(buf).tab_width;
        let (a, b) = (
            pos::display_col(rope, start, tab_width),
            pos::display_col(rope, end, tab_width),
        );
        b.0.saturating_sub(a.0)
    }

    /// The primary selection's (anchor, head) in the active text tab, when the editor takes
    /// typing (what an input method reports as the selection).
    pub fn ime_selection(&self) -> Option<(ByteIdx, ByteIdx)> {
        if !self.editor_takes_input() {
            return None;
        }
        let tab = self.groups.active_group().active_tab()?;
        let sel = tab.view.selections.primary();
        Some((sel.anchor, sel.head))
    }

    /// Whether typed text goes into the active text tab (focused, writable, nothing open over it).
    pub fn ime_ready(&mut self) -> bool {
        self.editor_takes_input() && self.groups.active_group().active_tab().is_some() && self.active_writable()
    }

    /// An input method replaces `range` (default: the primary selection) of the active text tab
    /// with `text`, as one edit through `Buffer::edit`, and selects `select` (UTF-16 offsets into
    /// `text`; default: a cursor after it). Several selections collapse to the primary. Returns
    /// the range the text now occupies, or `None` when the editor doesn't take text.
    pub fn ime_replace(
        &mut self,
        range: Option<(ByteIdx, ByteIdx)>,
        text: &str,
        select: Option<(usize, usize)>,
    ) -> Option<(ByteIdx, ByteIdx)> {
        let mut placed = None;
        self.needs_redraw = true;
        self.note_input();
        self.input_turn(|app| placed = app.ime_replace_in(range, text, select));
        placed
    }

    fn ime_replace_in(
        &mut self,
        range: Option<(ByteIdx, ByteIdx)>,
        text: &str,
        select: Option<(usize, usize)>,
    ) -> Option<(ByteIdx, ByteIdx)> {
        if !self.ime_ready() {
            return None;
        }
        let (buf, view) = self.active_mut()?;
        let len = buf.rope.len();
        let (start, end) = match range {
            Some((a, b)) => (a.0.min(b.0).min(len), a.0.max(b.0).min(len)),
            None => (view.selections.primary().start().0, view.selections.primary().end().0),
        };
        let (start, end) = (
            ByteIdx(buf.rope.floor_char_boundary(start)),
            ByteIdx(buf.rope.floor_char_boundary(end)),
        );
        let original = text;
        let crlf = buf.eol == Eol::Crlf && text.contains('\n');
        let to_crlf = |t: &str| t.replace("\r\n", "\n").replace('\n', "\r\n");
        let text = if crlf { to_crlf(text) } else { text.to_string() };
        // The method's offsets are into the text it sent; the line break conversion above
        // lengthens what comes before them.
        let converted = |units: usize| {
            let at = pos::utf16_to_byte_in(original, units);
            if crlf { to_crlf(&original[..at]).len() } else { at }
        };
        let (anchor, head) = match select {
            Some((a, b)) => (start.0 + converted(a), start.0 + converted(b)),
            None => (start.0 + text.len(), start.0 + text.len()),
        };
        let before = view.selections.clone();
        let mut changes = crate::buffer::change::ChangeSet::with_capacity(1, text.len());
        changes.push(start, end, &text);
        let after = Selections::single(Selection::new(ByteIdx(anchor), ByteIdx(head)));
        view.auto_closed.follow(buf.revision(), &changes);
        buf.edit(changes, before, after.clone(), EditKind::Insert);
        view.auto_closed.edited(buf.revision(), &after);
        view.selections = after;
        view.reveal_cursor = true;
        self.needs_redraw = true;
        Some((start, ByteIdx(start.0 + text.len())))
    }

    /// An input method commits `text` with nothing marked: typed like keys (so completion, pairs
    /// and the focused field, prompt or palette see it as typing).
    pub fn ime_type(&mut self, text: &str) {
        use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
        for c in text.chars() {
            let code = if c == '\n' { KeyCode::Enter } else { KeyCode::Char(c) };
            self.handle_event(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
        }
    }
}

/// One group's content as a frontend laid it out: the rows it paints, and the hit data its pointer
/// resolves (`group_layout` / `group_diff` / `group_hex` / `group_shell`). The frontend keeps the
/// rows and hands the small `GroupHits` back for hit testing (`GroupLayouts`).
#[derive(Debug, Clone)]
pub struct GroupLayout {
    pub group: GroupId,
    pub content: GroupContent,
    pub rows: GroupRows,
    pub hit: GroupHits,
}

impl GroupLayout {
    /// The rows of a text tab, when that is what was laid out.
    pub fn text_rows(&self) -> Option<&EditorRows> {
        match &self.rows {
            GroupRows::Text(r) => Some(r),
            _ => None,
        }
    }

    /// The rows of a diff tab, when that is what was laid out.
    pub fn diff_rows(&self) -> Option<&DiffRows> {
        match &self.rows {
            GroupRows::Diff(r) => Some(r),
            _ => None,
        }
    }

    /// The rows of a hex tab, when that is what was laid out.
    pub fn hex_rows(&self) -> Option<&HexRows> {
        match &self.rows {
            GroupRows::Hex(r) => Some(r),
            _ => None,
        }
    }

    /// The rows of a shell tab, when that is what was laid out.
    pub fn shell_rows(&self) -> Option<&TermRows> {
        match &self.rows {
            GroupRows::Shell(r) => Some(r),
            _ => None,
        }
    }
}

/// The rows a laid-out group paints: what its active tab is.
#[derive(Debug, Clone, Default)]
pub enum GroupRows {
    /// Nothing to paint (a Markdown preview typesets its own, the splash has `splash_items`).
    #[default]
    None,
    Text(EditorRows),
    Diff(DiffRows),
    Hex(HexRows),
    Shell(TermRows),
}

/// What a laid-out group's pointer resolves: small, and no rows (those stay with the frontend).
#[derive(Debug, Clone, Default)]
pub struct GroupHits {
    /// The group, so `GroupLayouts::get` finds its hit data.
    pub group: GroupId,
    /// A text tab's grid (gutter and text columns, rows), as `group_layout` fitted it.
    pub grid: EditorGrid,
    /// The bars and marks column, once the frontend attached `group_bar_views`' result.
    pub bars: Option<GroupBarViews>,
    /// A text or review diff tab's inline blame hash cells (editor-local) and commit id.
    pub blame_hash: Option<(CellRect, String)>,
    /// A diff tab's buttons and columns.
    pub diff: Option<DiffHit>,
    /// A hex tab's byte rows' rect and inspector hit data (editor cells).
    pub hex: Option<(CellRect, Option<HexHit>)>,
    /// A shell tab's screen area (editor-local, zero origin).
    pub shell: Option<CellRect>,
}

/// Every group's hit data, as the frontend hands it back after laying the rows out
/// (`workspace_target` / `workspace_drag_point` / `fill_popups` resolve against it).
#[derive(Debug, Clone, Default)]
pub struct GroupLayouts(Vec<GroupHits>);

impl GroupLayouts {
    /// Adds a group's hit data (its rows stay with the frontend).
    pub fn push(&mut self, hit: GroupHits) {
        self.0.push(hit);
    }

    /// The hit data of group `group`.
    pub fn get(&self, group: GroupId) -> Option<&GroupHits> {
        self.0.iter().find(|h| h.group == group)
    }
}

/// One group as the GUI draws it, in cells of the window: its tab bar and editor area.
#[derive(Debug, Clone)]
pub struct GroupFrame {
    pub id: GroupId,
    pub bar: CellRect,
    pub editor: CellRect,
    /// The tab bar's paint operations and hit data.
    pub tab_bar: TabBar,
    /// The focused group.
    pub active: bool,
    /// What the editor area shows.
    pub content: GroupContent,
    /// The zone a dragged tab would drop on in this editor.
    pub shade: Option<CellRect>,
    /// The changed-on-disk banner over the editor (its row is the editor's old first row; the
    /// `editor` rect is already below it), as the TUI shows it.
    pub banner: Option<crate::disk::BannerView>,
    /// A terminal-area group's shell rows, as `terminal_frame` laid them out. An editor group's
    /// shell rows come from `group_shell` instead (the frontend keeps them); never set by a
    /// frontend here.
    pub shell: Option<TermRows>,
    /// A terminal-area group's bars and marks column, as `terminal_frame` laid them out (editor
    /// groups' bars are in the frontend's `GroupLayouts`).
    pub bars: Option<GroupBarViews>,
}

impl GroupFrame {
    /// The group's grid before its rows were laid out: the whole editor area is text (what a
    /// pointer in a frontend that never laid the group out resolves).
    pub fn default_grid(&self) -> EditorGrid {
        EditorGrid {
            gutter_cols: 0,
            text_cols: usize::from(self.editor.width),
            rows: usize::from(self.editor.height),
        }
    }
}

/// A Markdown preview as the frontend typesets it (`App::group_markdown`).
#[derive(Debug, Clone)]
pub struct MarkdownView {
    /// `MarkdownTab::id` and the source revision rendered: a layout is good while both stand.
    pub tab: u64,
    pub revision: u64,
    pub blocks: std::sync::Arc<crate::markdown::Blocks>,
    /// The scroll in pixels.
    pub scroll: f32,
    /// A source line to scroll to (the source scrolled).
    pub follow: Option<usize>,
    /// The selection, (anchor, head) byte offsets into `blocks.plain_text()`.
    pub selection: Option<(usize, usize)>,
}

/// What a group's editor area shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupContent {
    /// No tabs: the splash.
    Splash,
    /// A text editor (`group_layout` gives its rows).
    Text,
    /// A diff tab (`group_diff` gives its rows).
    Diff,
    /// A hex tab (`group_hex` gives its rows).
    Hex,
    /// A Markdown preview (`group_markdown` gives its blocks; the frontend typesets them).
    Markdown,
    /// A shell tab (`group_shell` gives its rows).
    Shell,
}

/// Every group and divider of the editor area in cells (`App::workspace_frame`).
#[derive(Debug, Clone, Default)]
pub struct WorkspaceFrame {
    pub groups: Vec<GroupFrame>,
    pub dividers: Vec<Divider>,
    /// The editor popups over the groups (`App::fill_popups`, once the groups are laid out).
    pub popups: super::gui_popups::EditorPopups,
    /// The find widget over the active group's editor (whose `editor` rect starts under it while
    /// the view is at its top).
    pub find: Option<FindView>,
    /// The workspace's size in cells.
    pub size: (u16, u16),
}

impl WorkspaceFrame {
    /// The group frame of `id`.
    pub fn group(&self, id: GroupId) -> Option<&GroupFrame> {
        self.groups.iter().find(|g| g.id == id)
    }
}

/// Every group and divider of the terminal area in cells (`App::terminal_frame`). The area's top
/// row is its border (drawn by the frontend, not here); the groups fill the rest.
#[derive(Debug, Clone, Default)]
pub struct TerminalFrame {
    pub groups: Vec<GroupFrame>,
    pub dividers: Vec<Divider>,
    /// The strip the hidden terminal area would take (in the same cells, when the area is
    /// hidden): the drop target a dragged shell shades.
    pub strip: Option<CellRect>,
    /// The area's size in cells (border row included).
    pub size: (u16, u16),
}

impl App {
    /// Lays the editor area of `cols` x `rows` cells out: the split tree's groups, each as its
    /// tab bar (laid out and fitted, revealing the active tab) and editor area, and the dividers.
    /// The terminal frontend's `ui::render` does the same with its regions.
    pub fn workspace_frame(&mut self, cols: u16, rows: u16) -> WorkspaceFrame {
        let (cells, dividers) = self.groups.tree.layout(Rect::new(0, 0, cols, rows));
        let metrics = self.tab_metrics();
        let ids = (self.groups.len() >= 2).then(|| self.groups.ids());
        let mut groups = Vec::new();
        let mut find = None;
        for (id, rect) in cells {
            let (bar, mut editor) = bar_and_rest(rect, metrics, self.settings.tabs_at_bottom);
            let active = id == self.groups.active;
            // The changed-on-disk banner takes the editor's first row (leaving it one).
            let mut banner = None;
            if let Some(g) = self.groups.get(id)
                && let Some(buf) = crate::disk::banner_buffer(g.tabs.get(g.active), &self.buffers)
                && buf.disk_conflict.is_some()
                && editor.height >= 2
            {
                let row = Rect { height: 1, ..editor };
                banner = Some(crate::disk::banner_view(row, &buf.name(), buf.has_edits()));
                editor.y += 1;
                editor.height -= 1;
            }
            if active && self.groups.get(id).is_some_and(|g| g.active_diff().is_some()) {
                // Over a diff tab the widget covers its top rows (no pad, as in the TUI).
                find = find_view(self, editor);
            } else if active
                && self
                    .groups
                    .get(id)
                    .is_some_and(|g| g.active_tab().is_some() || g.active_hex().is_some())
            {
                // The widget over the editor's top rows: the text starts under it.
                find = find_view(self, editor);
                let pad = find_rows::pad(self, editor).min(editor.height.saturating_sub(1));
                editor.y += pad;
                editor.height -= pad;
            }
            let (drop, lifted) = (self.tab_drop_in(id), self.tab_lifted_in(id));
            let number = ids
                .as_ref()
                .and_then(|ids| ids.iter().position(|&g| g == id))
                .map(|i| (i + 1).to_string());
            let shade = self.tab_drop_shade(id, editor);
            let Some(group) = self.groups.get_mut(id) else {
                continue;
            };
            let tab_bar = tab_bar(bar, group, &self.buffers, active, drop, number, &metrics, lifted);
            groups.push(GroupFrame {
                id,
                bar: bar.into(),
                editor: editor.into(),
                tab_bar,
                active,
                content: if group.tabs.is_empty() {
                    GroupContent::Splash
                } else if group.active_tab().is_some() {
                    GroupContent::Text
                } else if group.active_diff().is_some() {
                    GroupContent::Diff
                } else if group.active_hex().is_some() {
                    GroupContent::Hex
                } else if group.active_markdown().is_some() {
                    GroupContent::Markdown
                } else {
                    GroupContent::Shell
                },
                shade: shade.map(Into::into),
                banner,
                shell: None,
                bars: None,
            });
        }
        WorkspaceFrame {
            groups,
            dividers,
            popups: Default::default(),
            find,
            size: (cols, rows),
        }
    }

    /// Lays the terminal area of `cols` x `rows` cells out: its groups (each a tab bar labelled
    /// with its `tabs::TERMINAL_KEYS` letter and a shell grid, from the same `group_shell`), the
    /// dividers (marked `terminal`), and the strip the hidden area would take. The area's top row
    /// is its border (the TUI's `borders`); the groups fill the rest. The terminal frontend's
    /// `ui::render` does the same with its regions.
    pub fn terminal_frame(&mut self, cols: u16, rows: u16) -> TerminalFrame {
        let rest = Rect::new(0, 1, cols, rows.saturating_sub(1));
        let (cells, dividers) = self.terminals.tree.layout(rest);
        let metrics = self.tab_metrics();
        let ids = (self.terminals.len() >= 2).then(|| self.terminals.ids());
        let mut groups = Vec::new();
        for (id, rect) in cells {
            let (bar, editor) = bar_and_rest(rect, metrics, self.settings.tabs_at_bottom);
            let active = id == self.terminals.active;
            let (drop, lifted) = (self.tab_drop_in(id), self.tab_lifted_in(id));
            let number = ids
                .as_ref()
                .and_then(|ids| ids.iter().position(|&g| g == id))
                .and_then(|i| crate::tab_bar::TERMINAL_KEYS.get(i).map(|c| c.to_string()));
            let shade = self.tab_drop_shade(id, editor);
            let (tab_bar, content) = {
                let Some(group) = self.terminals.get_mut(id) else {
                    continue;
                };
                let content = if group.active_shell().is_some() {
                    GroupContent::Shell
                } else {
                    GroupContent::Splash
                };
                let tab_bar = tab_bar(bar, group, &self.buffers, active, drop, number, &metrics, lifted);
                (tab_bar, content)
            };
            // A shell keeps its last column for the scroll bar; its screen is laid out left of it.
            let bars = (content == GroupContent::Shell)
                .then(|| self.group_bar_geometry(id, editor))
                .flatten();
            let shell_area = bars.as_ref().map_or(editor, |b| b.content);
            let shell = if content == GroupContent::Shell {
                self.group_shell(id, shell_area.width, shell_area.height)
                    .and_then(|l| match l.rows {
                        GroupRows::Shell(rows) => Some(rows),
                        _ => None,
                    })
            } else {
                None
            };
            let views = bars.as_ref().map(|b| self.group_bar_views(id, b, None));
            groups.push(GroupFrame {
                id,
                bar: bar.into(),
                editor: editor.into(),
                tab_bar,
                active,
                content,
                shade: shade.map(Into::into),
                banner: None,
                shell,
                bars: views,
            });
        }
        TerminalFrame {
            groups,
            dividers: dividers
                .into_iter()
                .map(|mut d| {
                    d.terminal = true;
                    d
                })
                .collect(),
            strip: self.terminal_strip(cols, rows).map(Into::into),
            size: (cols, rows),
        }
    }

    /// The strip the hidden terminal area would take in `cols` x `rows` cells of the editor's
    /// column: the area's own cells (0-based, its top left at 0,0), its height the clamped
    /// `terminal_height` and its width the whole column. `None` while the area is shown or when
    /// there is no room for it. The GUI's column has no activity bar or side panel, so the strip
    /// spans the full width.
    pub fn terminal_strip(&self, cols: u16, rows: u16) -> Option<Rect> {
        if self.ui.terminal_visible {
            return None;
        }
        let h = self.terminal_area_height(rows);
        (h > 0).then_some(Rect::new(0, 0, cols, h))
    }

    /// The hidden terminal area's strip to shade while a shell tab's drag targets it: the same
    /// rect `terminal_strip` computes, `None` unless a shell dragged over the strip would dock
    /// there. The frontend paints it (the TUI's `drawn_terminal_strip_shade` reads its hit map
    /// instead, since its strip sits in the screen's coordinates).
    pub fn terminal_strip_shade(&self, cols: u16, rows: u16) -> Option<Rect> {
        match &self.drag {
            Some(Drag::Tab(d)) if d.target == Some(TabDrop::TerminalStrip) => self.terminal_strip(cols, rows),
            _ => None,
        }
    }

    /// The height `layout::compute_with` would give the terminal area in a `rows`-tall column
    /// (its own cells, above the status bar): `terminal_height` clamped so the editor keeps
    /// `MIN_EDITOR_HEIGHT` rows and the area its `MIN_TERMINAL_HEIGHT`.
    fn terminal_area_height(&self, rows: u16) -> u16 {
        let max = rows.saturating_sub(crate::layout::MIN_EDITOR_HEIGHT);
        self.ui
            .terminal_height
            .min(max)
            .max(crate::layout::MIN_TERMINAL_HEIGHT.min(max))
    }

    /// The height the terminal area would take in a `rows`-tall column, whether shown or hidden
    /// (the frontend places its bottom band and the hidden area's strip with it).
    pub fn terminal_rows(&self, rows: u16) -> u16 {
        self.terminal_area_height(rows)
    }

    /// The terminal area's and the bottom panel's heights in `rows` window cells, clamped as the
    /// TUI's `layout::compute_with` would for a column of those rows (above the status bar): the
    /// area is carved off the column's bottom first, then the panel, and the editor keeps
    /// `MIN_EDITOR_HEIGHT`.
    pub fn column_heights(&self, rows: u16) -> (u16, u16) {
        let terminal = if self.ui.terminal_visible {
            self.terminal_area_height(rows)
        } else {
            0
        };
        let body = rows.saturating_sub(terminal);
        let panel = if self.ui.panel_visible {
            let max = body.saturating_sub(crate::layout::MIN_EDITOR_HEIGHT);
            let h = self
                .ui
                .panel_height
                .min(max)
                .max(crate::layout::MIN_PANEL_HEIGHT.min(max));
            (h > 0).then_some(h)
        } else {
            None
        }
        .unwrap_or(0);
        (terminal, panel)
    }

    /// What the pointer is over at terminal-area cell (`x`, `y`) of `frame`: the border (its top
    /// row), a divider, a group's tab, `×`, scroll arrow, `+` or bar, or a shell's screen.
    /// Nothing left of or above the area (a release there is forwarded while dragging).
    pub fn terminal_target(&mut self, frame: &TerminalFrame, x: i32, y: i32) -> MouseTarget {
        if self.prompt.is_some() || x < 0 || y < 0 {
            return MouseTarget::Nothing;
        }
        let (px, py) = cell_u16(x, y);
        let at = Position { x: px, y: py };
        if y == 0 {
            return MouseTarget::TerminalBorder;
        }
        if let Some(d) = frame.dividers.iter().find(|d| d.rect.contains(at)) {
            return MouseTarget::Divider(d.clone());
        }
        for g in &frame.groups {
            if g.bar.contains((px, py)) {
                let hit = &g.tab_bar.hit;
                if let Some(t) = hit.tabs.iter().find(|t| (t.close_x0..t.close_x1).contains(&px)) {
                    return MouseTarget::TabClose(g.id, t.index);
                }
                if let Some(t) = hit.tabs.iter().find(|t| (t.x0..t.x1).contains(&px)) {
                    return MouseTarget::Tab(g.id, t.index);
                }
                if let Some(a) = &hit.arrows {
                    if a.back.contains(&px) {
                        return MouseTarget::TabArrow(g.id, false);
                    }
                    if a.forward.contains(&px) {
                        return MouseTarget::TabArrow(g.id, true);
                    }
                }
                if hit.new_tab.as_ref().is_some_and(|r| r.contains(&px)) {
                    return MouseTarget::NewTab(g.id);
                }
                return MouseTarget::TabBar(g.id);
            }
            if let Some(b) = &g.bars {
                if let Some(v) = b.vertical.as_ref().filter(|v| v.hit.track.contains(at)) {
                    return bar_target(v.target, v.hit, px, py);
                }
                if b.marks.as_ref().is_some_and(|m| m.area.contains(at)) {
                    return MouseTarget::Nothing;
                }
            }
            if g.editor.contains((px, py)) {
                let (ex, ey) = (x - i32::from(g.editor.x), y - i32::from(g.editor.y));
                return self.group_editor_target(g, None, ex, ey);
            }
        }
        MouseTarget::Nothing
    }

    /// What the pointer is over at window cell (`x`, `y`) of `frame`, from the hit data the
    /// frontend laid out (`layouts`): a divider, a group's tab, its `×`, scroll arrow, `+` or
    /// bar, or its editor's text. `field_at` is the byte offset the frontend measured under the
    /// pointer in the find input it is over (`None` elsewhere). Nothing left of or above the
    /// window (a release there is forwarded while dragging).
    pub fn workspace_target(
        &mut self,
        frame: &WorkspaceFrame,
        layouts: &GroupLayouts,
        field_at: Option<usize>,
        x: i32,
        y: i32,
    ) -> MouseTarget {
        let under = self.workspace_target_under(frame, layouts, x, y);
        // The find widget takes presses on it (below the popups); other events go on to what is
        // under it.
        let Some(find) = frame.find.as_ref().filter(|_| self.find.visible && x >= 0 && y >= 0) else {
            return under;
        };
        let (px, py) = cell_u16(x, y);
        let at = Position { x: px, y: py };
        if !find.rect.contains(at) || under.is_popup() {
            return under;
        }
        let part = if let Some(i) = find.toggles.iter().position(|t| t.rect.contains(at)) {
            FindPart::Toggle(i)
        } else if find.query.contains(at) {
            FindPart::Input(FindField::Find, field_at.unwrap_or(0))
        } else if find.replace.is_some_and(|r| r.contains(at)) {
            FindPart::Input(FindField::Replace, field_at.unwrap_or(0))
        } else {
            FindPart::Row(match find.replace {
                Some(r) if py == r.y => FindField::Replace,
                _ => FindField::Find,
            })
        };
        MouseTarget::Find {
            part,
            under: Box::new(under),
        }
    }

    /// The input of the find widget a drag in progress extends the selection of.
    pub fn find_dragging(&self) -> Option<FindField> {
        match self.drag {
            Some(Drag::Field(super::mouse::FieldTarget::Find(f))) => Some(f),
            _ => None,
        }
    }

    fn workspace_target_under(
        &mut self,
        frame: &WorkspaceFrame,
        layouts: &GroupLayouts,
        x: i32,
        y: i32,
    ) -> MouseTarget {
        if self.prompt.is_some() || x < 0 || y < 0 {
            return MouseTarget::Nothing;
        }
        let (px, py) = cell_u16(x, y);
        let at = Position { x: px, y: py };
        if let Some(popup) = self.popup_target(frame, px, py) {
            return popup;
        }
        if let Some(d) = frame.dividers.iter().find(|d| d.rect.contains(at)) {
            return MouseTarget::Divider(d.clone());
        }
        for g in &frame.groups {
            if g.bar.contains((px, py)) {
                let hit = &g.tab_bar.hit;
                if let Some(t) = hit.tabs.iter().find(|t| (t.close_x0..t.close_x1).contains(&px)) {
                    return MouseTarget::TabClose(g.id, t.index);
                }
                if let Some(t) = hit.tabs.iter().find(|t| (t.x0..t.x1).contains(&px)) {
                    return MouseTarget::Tab(g.id, t.index);
                }
                if let Some(a) = &hit.arrows {
                    if a.back.contains(&px) {
                        return MouseTarget::TabArrow(g.id, false);
                    }
                    if a.forward.contains(&px) {
                        return MouseTarget::TabArrow(g.id, true);
                    }
                }
                if hit.new_tab.as_ref().is_some_and(|r| r.contains(&px)) {
                    return MouseTarget::NewTab(g.id);
                }
                return MouseTarget::TabBar(g.id);
            }
            if let Some(b) = g.banner.as_ref().filter(|b| b.hit.row.contains(at)) {
                let action = b.hit.actions.iter().find(|(r, _)| r.contains(at)).map(|(_, a)| *a);
                return MouseTarget::Banner(g.id, action);
            }
            // The bars are inside the editor rect: they take the pointer first.
            if let Some(b) = layouts.get(g.id).and_then(|h| h.bars.as_ref()) {
                if let Some(v) = b.vertical.as_ref().filter(|v| v.hit.track.contains(at)) {
                    return bar_target(v.target, v.hit, px, py);
                }
                if let Some(v) = b.horizontal.as_ref().filter(|v| v.hit.track.contains(at)) {
                    return bar_target(v.target, v.hit, px, py);
                }
                // The rest of a bar (a diff's header cell) and the marks column are no one's
                // cells: the TUI's editor hit stops left of them and above the sideways row.
                if b.vertical.as_ref().is_some_and(|v| v.area.contains(at))
                    || b.horizontal.as_ref().is_some_and(|v| v.area.contains(at))
                    || b.marks.as_ref().is_some_and(|m| m.area.contains(at))
                {
                    return MouseTarget::Nothing;
                }
            }
            if g.editor.contains((px, py)) {
                let (ex, ey) = (x - i32::from(g.editor.x), y - i32::from(g.editor.y));
                let mut target = self.group_editor_target(g, layouts.get(g.id), ex, ey);
                if let (MouseTarget::Editor(hit), Some(group)) = (&mut target, self.bulb_at(frame, px, py)) {
                    hit.special = Special::Bulb(group);
                }
                return target;
            }
        }
        MouseTarget::Nothing
    }

    /// What the drag in progress needs from the pointer at window cell (`x`, `y`): `frame` is the
    /// editor area's (its cells) with the hit data the frontend laid out (`layouts`), `terminal`
    /// the terminal area's below it (its top `terminal_y` rows down, its cells; `None` while it
    /// is hidden or not drawn). `field_at` is the byte offset the frontend measured under the
    /// pointer in a find input a drag extends.
    #[allow(clippy::too_many_arguments)]
    pub fn workspace_drag_point(
        &mut self,
        frame: &WorkspaceFrame,
        layouts: &GroupLayouts,
        field_at: Option<usize>,
        terminal: Option<&TerminalFrame>,
        terminal_y: u16,
        x: i32,
        y: i32,
    ) -> DragPoint {
        let (px, py) = cell_u16(x, y);
        match self.drag.clone() {
            // A divider's ratio: the terminal area's cells are `terminal_y` rows below the editor's.
            Some(Drag::Divider(d)) if d.terminal => DragPoint::Divider(d.ratio_at(px, py.saturating_sub(terminal_y))),
            Some(Drag::Divider(d)) => DragPoint::Divider(d.ratio_at(px, py)),
            // The terminal area's bottom is the GUI's column bottom: the status bar's row.
            Some(Drag::TerminalBorder) => DragPoint::TerminalBorder {
                row: py,
                bottom: self.status_row(),
            },
            // Off the window's left or top edge a tab is over nothing (clamping would put it
            // on the first group's bar or an editor's left band).
            Some(Drag::Tab(_)) if x < 0 || y < 0 => DragPoint::Tab(None),
            Some(Drag::Tab(d)) => {
                let shell = self
                    .any_group(d.from)
                    .is_some_and(|g| matches!(g.tabs.get(d.index), Some(crate::group::Tab::Shell(_))));
                // The strip the hidden terminal area would take: a shell dropped there shows the
                // area and lands in it.
                if shell
                    && !self.ui.terminal_visible
                    && py >= terminal_y
                    && terminal
                        .and_then(|t| t.strip)
                        .is_some_and(|r| r.contains((px, py - terminal_y)))
                {
                    return DragPoint::Tab(Some(TabDrop::TerminalStrip));
                }
                DragPoint::Tab(drop_in_areas(
                    drop_areas(frame, terminal, terminal_y),
                    d.from,
                    shell,
                    px,
                    py,
                ))
            }
            // A bar's thumb: where along its track the pointer is (a terminal group's rows are
            // `terminal_y` down the window).
            Some(Drag::ScrollBar { target, .. }) => {
                let column = matches!(target, ScrollTarget::Columns(_));
                let editor = frame.groups.iter().find_map(|g| {
                    let v = layouts.get(g.id)?.bars.as_ref()?.bar(target)?;
                    Some((v.hit, 0))
                });
                let find = |groups: &[GroupFrame], dy: i32| {
                    groups.iter().find_map(|g| {
                        let v = g.bars.as_ref()?.bar(target)?;
                        Some((v.hit, dy))
                    })
                };
                let terminal = terminal.and_then(|t| find(&t.groups, i32::from(terminal_y)));
                match editor.or(terminal) {
                    Some((hit, _)) if column => DragPoint::ScrollBar {
                        along: i32::from(px) - i32::from(hit.track.x),
                        len: hit.track.width,
                    },
                    Some((hit, dy)) => DragPoint::ScrollBar {
                        along: i32::from(py) - dy - i32::from(hit.track.y),
                        len: hit.track.height,
                    },
                    None => DragPoint::None,
                }
            }
            Some(Drag::Field(super::mouse::FieldTarget::Find(_))) => DragPoint::Field(field_at.unwrap_or(0)),
            Some(Drag::Diff(id)) => match frame
                .group(id)
                .and_then(|g| layouts.get(g.id).and_then(|h| h.diff.as_ref()).map(|h| (g, h)))
            {
                Some((g, h)) => {
                    let (ex, ey) = (x - i32::from(g.editor.x), y - i32::from(g.editor.y));
                    let (ex, ey) = (
                        ex.clamp(0, i32::from(u16::MAX)) as u16,
                        ey.clamp(0, i32::from(u16::MAX)) as u16,
                    );
                    DragPoint::Diff(diff_cell(h, ex, ey))
                }
                None => DragPoint::None,
            },
            Some(Drag::Hex(id)) => match frame
                .group(id)
                .and_then(|g| layouts.get(g.id).and_then(|h| h.hex.as_ref()).map(|h| (g, h)))
            {
                Some((g, (text, _))) => {
                    let (ex, ey) = (x - i32::from(g.editor.x), y - i32::from(g.editor.y));
                    let (ex, ey) = (
                        ex.clamp(0, i32::from(u16::MAX)) as u16,
                        ey.clamp(0, i32::from(u16::MAX)) as u16,
                    );
                    DragPoint::Hex(rel_cell(Rect::from(*text), ex, ey))
                }
                None => DragPoint::None,
            },
            Some(Drag::Text { .. } | Drag::AddedText { .. } | Drag::Column) => {
                let Some(g) = frame.group(self.groups.active) else {
                    return DragPoint::None;
                };
                let (ex, ey) = (x - i32::from(g.editor.x), y - i32::from(g.editor.y));
                let grid = layouts.get(g.id).map_or_else(|| g.default_grid(), |h| h.grid);
                DragPoint::Text(self.grid_point(g.id, grid, ex, ey, true))
            }
            Some(Drag::Terminal { run, .. } | Drag::Report { run }) => {
                // The group (an editor's or the terminal area's) whose shell is this run.
                let hit = frame
                    .groups
                    .iter()
                    .find_map(|g| shell_editor(self, g, layouts.get(g.id), run, 0))
                    .or_else(|| {
                        terminal.and_then(|t| {
                            t.groups
                                .iter()
                                .find_map(|g| shell_editor(self, g, None, run, terminal_y))
                        })
                    });
                let Some((ed, dy)) = hit else {
                    return DragPoint::None;
                };
                let (ex, ey) = (x - i32::from(ed.x), y - i32::from(ed.y) - i32::from(dy));
                let (ex, ey) = (
                    ex.clamp(0, i32::from(u16::MAX)) as u16,
                    ey.clamp(0, i32::from(u16::MAX)) as u16,
                );
                // `ex`, `ey` are editor-local, so the area is a zero-origin rect of its size.
                DragPoint::Terminal(term_point(Rect::new(0, 0, ed.width, ed.height), ex, ey))
            }
            _ => DragPoint::None,
        }
    }

    /// A pointer event at window cell (`x`, `y`) of `frame` (it may lie outside while dragging):
    /// a drag in progress takes its moves and release (`drag_move` / `drag_end`), everything
    /// else goes to `mouse_on` over what is under the pointer. `layouts` is the hit data the
    /// frontend laid out (see `workspace_target`); `field_at` is the byte offset it measured in
    /// a find input. The cell anchors the terminal frontend's menus; a pixel frontend places its
    /// own. A press on a group's editor that shows no text (the splash, another kind of tab)
    /// focuses the group.
    pub fn workspace_mouse(
        &mut self,
        frame: &WorkspaceFrame,
        layouts: &GroupLayouts,
        field_at: Option<usize>,
        x: i32,
        y: i32,
        action: MouseAction,
    ) {
        self.workspace_mouse_with(frame, layouts, field_at, None, 0, x, y, action)
    }

    /// `workspace_mouse`, with the terminal area's frame (`terminal`, its top `terminal_y` rows
    /// below the editor's) so a pointer over it resolves its groups and a drag in flight may drop
    /// on either area.
    #[allow(clippy::too_many_arguments)]
    pub fn workspace_mouse_with(
        &mut self,
        frame: &WorkspaceFrame,
        layouts: &GroupLayouts,
        field_at: Option<usize>,
        terminal: Option<&TerminalFrame>,
        terminal_y: u16,
        x: i32,
        y: i32,
        action: MouseAction,
    ) {
        // A prompt or an overlay swallows the mouse (the prompt's own buttons and field have
        // `dialog_press`, the overlays' elements `overlay_pointer`).
        if self.mouse_taken() {
            return;
        }
        if !action.is_move() {
            self.needs_redraw = true;
        }
        self.note_input();
        self.input_turn(|app| {
            app.workspace_mouse_in_with(frame, layouts, field_at, terminal, terminal_y, x, y, action)
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn workspace_mouse_in_with(
        &mut self,
        frame: &WorkspaceFrame,
        layouts: &GroupLayouts,
        field_at: Option<usize>,
        terminal: Option<&TerminalFrame>,
        terminal_y: u16,
        x: i32,
        y: i32,
        action: MouseAction,
    ) {
        let dragging = self.drag.is_some();
        let target = if let Some(t) =
            terminal.filter(|t| y >= i32::from(terminal_y) && y < i32::from(terminal_y) + i32::from(t.size.1))
        {
            self.terminal_target(t, x, y - i32::from(terminal_y))
        } else {
            self.workspace_target(frame, layouts, field_at, x, y)
        };
        match action.kind {
            PointerKind::Move {
                button: Some(Button::Left),
            } if dragging => {
                let point = self.workspace_drag_point(frame, layouts, field_at, terminal, terminal_y, x, y);
                self.drag_move(&target, point, action);
            }
            PointerKind::Up(Button::Left) if dragging => {
                let point = self.workspace_drag_point(frame, layouts, field_at, terminal, terminal_y, x, y);
                self.drag_end(&target, point, action);
            }
            _ => {
                if matches!(target, MouseTarget::Nothing)
                    && action.kind == PointerKind::Down(Button::Left)
                    && self.prompt.is_none()
                {
                    let (px, py) = cell_u16(x, y);
                    let g = frame.groups.iter().find(|g| g.editor.contains((px, py))).or_else(|| {
                        terminal.and_then(|t| {
                            let ey = py.checked_sub(terminal_y)?;
                            t.groups.iter().find(|g| g.editor.contains((px, ey)))
                        })
                    });
                    if let Some(g) = g {
                        self.focus_group(g.id);
                    }
                }
                // The frame cell anchors the terminal frontend's menus (the GUI places its own
                // at the pixel); the action carries none.
                self.mouse_on_with(target, action, false, Some(cell_u16(x, y)));
            }
        }
    }
}

/// The editor and terminal-area groups a tab drag may drop in, the terminal area's cells shifted
/// down `terminal_y` rows into the editor's coordinate system (`can_dock` still filters the
/// terminal groups by `drop_in_areas`).
fn drop_areas<'a>(
    frame: &'a WorkspaceFrame,
    terminal: Option<&'a TerminalFrame>,
    terminal_y: u16,
) -> impl Iterator<Item = DropArea<'a>> + Clone {
    let editor = frame.groups.iter().map(|g| DropArea {
        id: g.id,
        bar: g.bar.into(),
        tabs: &g.tab_bar.hit.tabs,
        editor: g.editor.into(),
    });
    let area = terminal.into_iter().flat_map(move |t| {
        t.groups.iter().map(move |g| DropArea {
            id: g.id,
            bar: Rect {
                y: g.bar.y + terminal_y,
                ..g.bar.into()
            },
            tabs: &g.tab_bar.hit.tabs,
            editor: Rect {
                y: g.editor.y + terminal_y,
                ..g.editor.into()
            },
        })
    });
    editor.chain(area)
}

/// `frame`'s screen rect (the cells left of its scroll bar; and its row offset into the editor's
/// cells) when its group's active shell is `run`; `None` otherwise. `hit` is the editor group's
/// laid-out hit data (`None` for a terminal-area group, which carries its rows in `frame`).
fn shell_editor(
    app: &App,
    frame: &GroupFrame,
    hit: Option<&GroupHits>,
    run: crate::tasks::RunId,
    dy: u16,
) -> Option<(Rect, u16)> {
    let group = app.any_group(frame.id)?;
    group.active_shell().filter(|s| s.run.id == run)?;
    // The screen's own cells (the scroll bar's column is not a terminal column).
    let area = hit
        .and_then(|h| h.shell)
        .map(Rect::from)
        .or_else(|| frame.shell.as_ref().map(|t| t.area))
        .map_or_else(
            || Rect::from(frame.editor),
            |r| Rect {
                x: frame.editor.x + r.x,
                y: frame.editor.y + r.y,
                width: r.width,
                height: r.height,
            },
        );
    Some((area, dy))
}

/// One activity bar icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivityItem {
    pub panel: SidePanel,
    /// The icon's glyph (the terminal's).
    pub glyph: &'static str,
    /// Its view is the one shown.
    pub active: bool,
    /// Its view is available (not in single file mode); a click on a disabled icon does nothing.
    pub enabled: bool,
}

/// The Explorer as the side panel draws it, fitted to the rows the frontend has room for.
#[derive(Debug, Clone)]
pub struct SideExplorer {
    /// The workspace's name, upper-cased (the section header).
    pub header: String,
    /// The visible rows (`scroll..`), each with its absolute index.
    pub rows: Vec<ExplorerRow>,
    pub count: usize,
    pub scroll: usize,
    /// The side panel has the keyboard (the selection shows in its active colour).
    pub focused: bool,
    /// The rows the tree got of the body (the history sections below take the rest).
    pub tree_rows: usize,
    /// The File History section, when it shows (the body has room).
    pub file_history: Option<SideHistory>,
    /// The Git History section.
    pub history: Option<SideHistory>,
}

/// The Source Control view as the side panel draws it.
#[derive(Debug, Clone)]
pub struct SideScm {
    /// The branch line (`Status::label`); `None` without a repository.
    pub branch: Option<String>,
    /// Shown instead of the list: no repository, still reading, or no changes.
    pub note: Option<&'static str>,
    /// The rows the list got of the body (the COMMITS pane takes the rest).
    pub list_rows: usize,
    /// The visible rows (`scroll..`).
    pub rows: Vec<ScmRow>,
    pub count: usize,
    pub scroll: usize,
    /// The side panel has the keyboard (the selection shows in its active colour).
    pub focused: bool,
    /// The COMMITS pane under the list.
    pub history: Option<SideHistory>,
}

/// The Tools view as the side panel draws it.
#[derive(Debug, Clone)]
pub struct SideTools {
    /// The visible rows (`scroll..`).
    pub rows: Vec<ToolRow>,
    pub count: usize,
    pub scroll: usize,
    /// The side panel has the keyboard (the selection shows in its active colour).
    pub focused: bool,
}

/// A side list's scroll bar thumb, in the frontend's units along the track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SideBar {
    pub start: u16,
    pub len: u16,
    /// The thumb is being dragged.
    pub dragged: bool,
    /// The pointer is over it.
    pub hot: bool,
}

/// Where a side panel pointer event lands beyond its target: the panel's width a border drag
/// would set, and the numbers a history divider drag needs (rows of the body, as `split` counts).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SidePoint {
    /// The pointer's column from the panel's left edge, plus one.
    pub width: u16,
    /// Body rows from the pointer's row to the panel's bottom.
    pub to_bottom: u16,
    /// The body's rows.
    pub body: u16,
    /// A text field drag's offset in the field's text (byte).
    pub field: usize,
    /// A scroll bar drag's pointer along the track and the track's length (the frontend's
    /// units: [`App::side_bar`] and [`App::side_bar_point`] are asked in the same ones).
    pub bar_along: i32,
    pub bar_len: u16,
}

impl SidePoint {
    /// Only the width (what a border drag reads).
    pub fn width(width: u16) -> SidePoint {
        SidePoint {
            width,
            ..SidePoint::default()
        }
    }
}

/// Where a bottom panel pointer event lands beyond its target: the window row a border drag would
/// resize to, and the panel-local cell and scroll bar track a terminal / thumb drag reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PanelPoint {
    /// The pointer's window row (the panel's top row is its origin in cells).
    pub row: u16,
    /// The window's rows (the panel's bottom edge, a border drag's `terminal_top`).
    pub bottom: u16,
    /// The pointer's panel-local cell (a task terminal's drag counts from the panel's area).
    pub x: u16,
    pub y: u16,
    /// The panel's area in its own cells.
    pub area: Rect,
    /// A scroll bar drag's pointer along the track and the track's length.
    pub bar_along: i32,
    pub bar_len: u16,
}

impl App {
    /// The activity bar's icons, in order.
    pub fn activity_items(&self) -> Vec<ActivityItem> {
        SidePanel::ALL
            .into_iter()
            .map(|panel| ActivityItem {
                panel,
                glyph: crate::ui::activity_icon(panel),
                active: self.ui.side_visible && self.ui.side_panel == panel,
                enabled: self.mode.allows_view(panel),
            })
            .collect()
    }

    /// Fits the Explorer to a body of `body` rows (the tree and the history sections under it, as
    /// `side_sections::split` divides them) and gives what it shows: the GUI's `ui::side`.
    pub fn side_explorer(&mut self, body: usize) -> SideExplorer {
        let (tree_rows, heights) = split(body.min(usize::from(u16::MAX)) as u16, &self.side_sections());
        let tree_rows = usize::from(tree_rows);
        self.explorer.fit(tree_rows);
        let drop = self.explorer_drop_target();
        let scroll = self.explorer.scroll;
        let panel_focus = self.side_panel_focused();
        let file_history = (heights[0] > 0).then(|| self.side_file_history(usize::from(heights[0]), panel_focus));
        let history = (heights[1] > 0).then(|| self.side_git_history(false, usize::from(heights[1]), panel_focus));
        SideExplorer {
            header: self.workspace.name().to_uppercase(),
            rows: explorer_rows(
                &self.explorer,
                self.git.status.as_ref(),
                self.inline_rename.as_ref(),
                drop.as_deref(),
                scroll,
                self.explorer.height,
            ),
            count: self.explorer.row_count(),
            scroll,
            focused: panel_focus,
            tree_rows,
            file_history,
            history,
        }
    }

    /// The File History section in `height` rows (its divider and header included).
    fn side_file_history(&mut self, height: usize, panel_focus: bool) -> SideHistory {
        let view = &mut self.file_history_view;
        let mut out = SideHistory {
            title: "FILE HISTORY",
            collapsed: view.collapsed(),
            focused: panel_focus && view.focused(),
            height,
            top: 0,
            len: view.entries.len(),
            rows: Vec::new(),
            note: None,
        };
        if out.collapsed || height <= 2 {
            return out;
        }
        view.fit(height - 2);
        out.top = view.scroll();
        if view.entries.is_empty() {
            out.note = Some(placeholder(view.loading, view.error.as_deref()));
            return out;
        }
        let now = history::now_ms();
        let selected = view.selected_row();
        out.rows = view
            .entries
            .iter()
            .enumerate()
            .skip(out.top)
            .take(height - 2)
            .map(|(index, e)| HistoryRow {
                index,
                selected: selected == Some(index),
                cells: HistoryCells::Entry(EntryText::new(e, now)),
            })
            .collect();
        out
    }

    /// The Git History section (or, with `branch`, Source Control's COMMITS pane) in `height` rows.
    fn side_git_history(&mut self, branch: bool, height: usize, panel_focus: bool) -> SideHistory {
        let view = if branch {
            &mut self.branch_history
        } else {
            &mut self.git_history
        };
        let mut out = SideHistory {
            title: if branch { "COMMITS" } else { "GIT HISTORY" },
            collapsed: view.collapsed(),
            focused: panel_focus && view.focused(),
            height,
            top: 0,
            len: view.row_count(),
            rows: Vec::new(),
            note: None,
        };
        if out.collapsed || height <= 2 {
            return out;
        }
        view.fit(height - 2);
        out.top = view.scroll();
        out.len = view.row_count();
        let commits = view.rows().len();
        if commits == 0 {
            out.note = Some(placeholder(view.loading, view.error.as_deref()));
            return out;
        }
        let now = history::now_ms();
        let selected = view.selected_row();
        out.rows = (out.top..view.row_count().min(out.top + height - 2))
            .map(|index| HistoryRow {
                index,
                selected: selected == Some(index),
                cells: match view.commits.get(index) {
                    Some(c) => HistoryCells::Commit(CommitText::new(c, now)),
                    None => HistoryCells::Reading,
                },
            })
            .collect();
        out
    }

    /// Fits the Source Control view to a body of `body` rows (the list, then the COMMITS pane)
    /// and gives what it shows: the GUI's `ui::scm`.
    pub fn side_scm(&mut self, body: usize) -> SideScm {
        let panel_focus = self.side_panel_focused();
        let Some(status) = self.git.status.as_ref() else {
            return SideScm {
                branch: None,
                note: Some(if self.git.running() {
                    scm_rows::READING
                } else {
                    scm_rows::NO_REPO
                }),
                list_rows: body,
                rows: Vec::new(),
                count: 0,
                scroll: 0,
                focused: panel_focus,
                history: None,
            };
        };
        let branch = status.label();
        let (list_rows, heights) = split(body.min(usize::from(u16::MAX)) as u16, &self.scm_sections());
        let list_rows = usize::from(list_rows);
        let mut out = SideScm {
            branch: Some(branch),
            note: None,
            list_rows,
            rows: Vec::new(),
            count: 0,
            scroll: 0,
            focused: panel_focus,
            history: None,
        };
        if status.entries.is_empty() {
            out.note = Some(scm_rows::NO_CHANGES);
        } else {
            let view = &mut self.scm;
            let rows = view.rows(status);
            view.fit(&rows, list_rows);
            let top = view.scroll(&rows);
            let selected = view.selected_row(&rows);
            out.rows = scm_rows(view, &rows, selected, top, list_rows);
            out.count = rows.len();
            out.scroll = top;
        }
        if heights[0] > 0 {
            out.history = Some(self.side_git_history(true, usize::from(heights[0]), panel_focus));
        }
        out
    }

    /// Fits the Search view to a body of `rows` rows (the header: inputs, messages, summary; the
    /// results under it) and gives what it shows: the GUI's `ui::search`. `cols` is the panel's
    /// width in cells (a result line is cut to it).
    pub fn side_search(&mut self, rows: usize, cols: u16) -> SideSearch {
        let panel_focus = self.side_panel_focused();
        let view = &self.search_view;
        let results = self.search.as_ref().filter(|_| view.error.is_none());
        let pending = view.deadline().is_some();
        let (summary, warning) = search_rows::status_lines(results, pending);
        let error = view.error.as_ref().map(|e| e.to_string());
        let header = SideSearch::header_rows(
            view.replacing,
            view.details,
            error.is_some(),
            summary.is_some(),
            warning.is_some(),
        );
        let list_rows = rows.saturating_sub(header);
        let mut out = SideSearch {
            replacing: view.replacing,
            details: view.details,
            toggles: [
                view.options.case_sensitive,
                view.options.whole_word,
                view.options.regex,
                view.include_ignored,
            ],
            details_lit: view.details || view.hidden_filter(),
            query: field_text(&view.query),
            replace: field_text(&view.replace),
            include: field_text(&view.include),
            exclude: field_text(&view.exclude),
            input: view.input,
            focused: panel_focus,
            list_focused: view.list_focused,
            error,
            summary,
            warning,
            list_rows,
            count: 0,
            scroll: 0,
            rows: Vec::new(),
        };
        let (Some(results), true) = (self.search.as_ref().filter(|_| out.error.is_none()), list_rows > 0) else {
            return out;
        };
        let view = &mut self.search_view;
        view.fit(results, list_rows);
        let top = view.scroll(results);
        let with = view.replacement(results);
        let preview = with.as_ref().zip(results.matcher.as_ref()).map(|(w, m)| (m, w));
        let text_cols = usize::from(cols).saturating_sub(usize::from(search_rows::LINE_INDENT) + 5);
        out.count = crate::grouped::row_count(&results.files);
        out.scroll = top;
        out.rows = result_rows(
            results,
            top,
            list_rows,
            view.selected_row(results),
            view.hover.as_ref(),
            text_cols,
            preview,
        );
        out
    }

    /// The Search results row under the pointer (its buttons show).
    pub fn search_hovered(&self) -> Option<&crate::grouped::RowKey> {
        self.search_view.hover.as_ref()
    }

    /// Fits the Tools view to a body of `rows` rows and gives what it shows: the GUI's
    /// `ui::tools`. Notes the error counts drawn.
    pub fn side_tools(&mut self, rows: usize) -> SideTools {
        let panel_focus = self.side_panel_focused();
        let errors = self.logs.error_counts();
        let all = self.tools_rows();
        self.tools_view.errors_drawn = errors;
        let view = &mut self.tools_view;
        view.fit(&all, rows);
        let top = view.scroll(&all);
        let selected = view.selected_row(&all);
        SideTools {
            rows: tool_rows(&all, top, rows, selected),
            count: all.len(),
            scroll: top,
            focused: panel_focus,
        }
    }

    /// The thumb of `target`'s scroll bar on a track `track` units long (the frontend's own unit;
    /// the thumb is in the same ones), `None` while there is nothing to scroll or it is hidden.
    pub fn side_bar(&mut self, target: ScrollTarget, track: u16) -> Option<SideBar> {
        let k = Self::resolution(target);
        let scroll = self.target_scroll(target)?;
        let thumb = scroll.thumb(track.checked_mul(k)?)?;
        Some(SideBar {
            start: thumb.start / k,
            len: (thumb.len / k).max(1),
            dragged: self.scrollbar_dragged() == Some(target),
            hot: self.ui.scrollbar_hover == Some(target),
        })
    }

    /// The pointer `along` a `len`-unit track of `target`'s bar, as `MouseTarget::ScrollBar`
    /// takes it.
    pub fn side_bar_point(
        &mut self,
        target: ScrollTarget,
        along: u16,
        len: u16,
    ) -> Option<crate::mouse_target::BarPoint> {
        let k = Self::resolution(target);
        let scroll = self.target_scroll(target)?;
        let thumb = scroll.thumb(len.checked_mul(k)?);
        Some(crate::mouse_target::BarPoint {
            target,
            along,
            len,
            thumb: thumb.map(|t| t.contains(along.saturating_mul(k))),
        })
    }

    /// The open context menu as rows with their key hints.
    pub fn context_menu_view(&self) -> Option<crate::context_menu::MenuView> {
        self.context_menu
            .as_ref()
            .map(|m| crate::context_menu::menu_view(m, &self.keymap))
    }

    /// The open prompt laid out over a window of `cols` x `rows` cells.
    pub fn dialog_view(&self, cols: u16, rows: u16) -> Option<crate::dialog_rows::DialogView> {
        let prompt = self.prompt.as_ref()?;
        Some(crate::dialog_rows::dialog_view(
            self,
            prompt,
            Rect::new(0, 0, cols, rows),
        ))
    }

    /// A press on a prompt's button: its key goes through the same path as typing it.
    pub fn dialog_press(&mut self, key: crossterm::event::KeyCode) {
        use crossterm::event::{Event, KeyEvent, KeyModifiers};
        if self.prompt.is_some() {
            self.handle_event(Event::Key(KeyEvent::new(key, KeyModifiers::NONE)));
        }
    }

    /// A press in a name prompt's field at byte offset `at` (`count` presses in a row, as
    /// `TextField::click`).
    pub fn dialog_field_press(&mut self, at: usize, count: u8, shift: bool) {
        if let Some(super::Prompt::Input(input)) = &mut self.prompt {
            input.field.click(at, count, shift);
            self.needs_redraw = true;
        }
    }

    /// The side panel has the keyboard (its selection shows in the active colour).
    fn side_panel_focused(&self) -> bool {
        self.ui.focus == Focus::SidePanel && self.prompt.is_none() && self.palette.is_none()
    }

    /// The Code Review panel in a body of `rows` rows and `cols` cells: the GUI's `ui::review`.
    pub fn side_review(&mut self, rows: usize, cols: u16) -> SideReview {
        let focused = self.side_panel_focused();
        let forge_name = self.review.review().map(|r| r.kind.display_name());
        let pending_on = self.pending_review_id().and(forge_name);
        let local_head = self.git.status.as_ref().and_then(|s| s.head_id.clone());
        let env = ReviewEnv {
            focused,
            local_head: local_head.as_deref(),
            pending_on,
            forge_name,
            drafts_on_forge: self.settings.review_drafts_on_forge,
        };
        side_review(&mut self.review, env, rows, usize::from(cols))
    }

    /// Whether a drag that started in the side panel (its border, an Explorer row) is in
    /// progress: the frontend then sends the pointer's moves and release to `side_mouse`.
    pub fn side_dragging(&self) -> bool {
        matches!(
            self.drag,
            Some(
                Drag::SideBorder
                    | Drag::Explorer(_)
                    | Drag::HistoryDivider
                    | Drag::FileHistoryDivider
                    | Drag::ReviewDivider(_)
                    | Drag::Field(super::mouse::FieldTarget::Search(_))
            ) | Some(Drag::ScrollBar {
                target: ScrollTarget::Side(_) | ScrollTarget::History | ScrollTarget::FileHistory,
                ..
            })
        )
    }

    /// A pointer event over what the side panel or the activity bar shows. `target` is what is
    /// under the pointer, `at` where it is (the width a drag of the panel's border would set, the
    /// rows a history divider drag needs). A drag in progress takes its moves and release;
    /// everything else goes to `mouse_on`.
    pub fn side_mouse(&mut self, target: MouseTarget, at: SidePoint, action: MouseAction) {
        if self.mouse_taken() {
            return;
        }
        if !action.is_move() {
            self.needs_redraw = true;
        }
        self.note_input();
        self.input_turn(|app| {
            let point = match app.drag {
                Some(Drag::SideBorder) => DragPoint::SideWidth(at.width),
                Some(Drag::HistoryDivider | Drag::FileHistoryDivider) => DragPoint::SideSection {
                    to_bottom: at.to_bottom,
                    body: at.body,
                },
                Some(Drag::ReviewDivider(_)) => DragPoint::ReviewSection {
                    to_bottom: at.to_bottom,
                    body: at.body,
                },
                Some(Drag::ScrollBar { .. }) => DragPoint::ScrollBar {
                    along: at.bar_along,
                    len: at.bar_len,
                },
                Some(Drag::Explorer(_)) => DragPoint::Target(Box::new(target.clone())),
                Some(Drag::Field(_)) => DragPoint::Field(at.field),
                _ => DragPoint::None,
            };
            match action.kind {
                PointerKind::Move {
                    button: Some(Button::Left),
                } if app.side_dragging() => app.drag_move(&target, point, action),
                PointerKind::Up(Button::Left) if app.side_dragging() => app.drag_end(&target, point, action),
                _ => app.mouse_on(target, action),
            }
        });
    }
}

/// The pointer over a side panel view's part: text inputs are the I-beam, rows and buttons a
/// hand, dividers their resize arrow, blank space the default.
fn pointer_side(hit: &SideHit) -> crate::terminal::Pointer {
    use crate::terminal::Pointer;
    match hit {
        SideHit::Search(Some(p)) => match &p.part {
            SearchPart::Input(..) => Pointer::Text,
            SearchPart::Elsewhere if p.list_row.is_some() => Pointer::Named("pointer"),
            SearchPart::Elsewhere => Pointer::Default,
            _ => Pointer::Named("pointer"),
        },
        SideHit::Scm(Some(p)) => match p.part {
            ScmPart::Elsewhere if p.row.is_some() => Pointer::Named("pointer"),
            ScmPart::Elsewhere => Pointer::Default,
            _ => Pointer::Named("pointer"),
        },
        SideHit::Review(Some(part)) => match part {
            ReviewPart::Divider(_) => Pointer::RowResize,
            ReviewPart::ConvList(None) | ReviewPart::PendingList(None) | ReviewPart::Elsewhere => Pointer::Default,
            _ => Pointer::Named("pointer"),
        },
        SideHit::Tools(Some(Some(_))) => Pointer::Named("pointer"),
        _ => Pointer::Default,
    }
}

/// Cell coordinates as `u16`s (negative to 0).
fn cell_u16(x: i32, y: i32) -> (u16, u16) {
    (
        x.clamp(0, i32::from(u16::MAX)) as u16,
        y.clamp(0, i32::from(u16::MAX)) as u16,
    )
}

/// The pointer at cell (`x`, `y`) on a bar's `hit`: the bar's target, where along its track the
/// pointer is, and whether it is on the thumb.
fn bar_target(target: ScrollTarget, hit: ScrollBarHit, x: u16, y: u16) -> MouseTarget {
    MouseTarget::ScrollBar(crate::scrollbar_rows::bar_point(target, hit, x, y))
}

/// The editor's grid in cells, as the frontend laid it out: the gutter's and the text area's
/// width and the rows (the area's top left is cell 0, 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EditorGrid {
    pub gutter_cols: usize,
    pub text_cols: usize,
    pub rows: usize,
}
