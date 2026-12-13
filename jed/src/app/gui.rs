//! What the GUI frontend (jed-gui) calls beside `handle_event` / `mouse_on`: the event loop's
//! steps it can't borrow from `run` (waiting for background results and timers without holding
//! the `App`), the editor's layout, and the quit / redraw flags. The TUI's `run` uses the same
//! `handle_app_event` / `on_timer`; the opaque `Wake` and `Deadline` keep `AppEvent` and `Timer`
//! private.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use tokio::sync::mpsc;

use ratatui::layout::Rect;

use super::mouse::{Drag, ListSurface};
use super::mouse_hit::{diff_cell, diff_point_in, hex_point_in, rel_cell, term_point_below, text_point_at};
use super::tab_drag::TabDrop;
use super::{App, AppEvent, Focus, Level, Timer};

/// A frontend request about windows (jed-gui), recorded by a command and taken once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowRequest {
    /// "Window: New Window": pick a folder and open it in a new window.
    New,
    /// `Quit`: close every window in turn, each asking about its unsaved files.
    Quit,
    /// Open Recent's pick: focus the window on this workspace, or open one.
    Open(std::path::PathBuf),
}

/// The workspace roots of jed-gui's open windows, kept up to date by its window registry and
/// shared with every `App` (Open Recent marks the workspaces that have a window).
pub type WindowRoots = std::sync::Arc<std::sync::Mutex<Vec<std::path::PathBuf>>>;
use crate::buffer::file::Eol;
use crate::buffer::pos::{self, ByteIdx};
use crate::buffer::undo::EditKind;
use crate::diff_rows::{DiffRows, diff_rows};
use crate::edit::WordWrap;
use crate::editor_rows::{EditorRows, Overlay, editor_rows};
use crate::explorer_rows::{ExplorerRow, explorer_rows};
use crate::find_rows::{FindView, find_view};
use crate::hex_rows::{HexRows, Overlay as HexOverlay, hex_rows};
use crate::history;
use crate::history_rows::{CommitText, EntryText, HistoryCells, HistoryRow, SideHistory, placeholder};
use crate::layout::{
    BarHit, CellPos, CellRect, DiffHit, GroupId, HexHit, PanelTab, ScrollTarget, SidePanel, task_area,
};
use crate::mouse_target::{
    BarPoint, Button, DragPoint, EditorHit, FindPart, HexPart, MouseAction, MouseTarget, PalettePart, PanelHit,
    PeekPart, PointerKind, ReviewPart, SearchPart, SideHit, Special, TextPoint, ViewPoint,
};
use crate::panel_rows::{PanelInput, PanelView, panel_view};
use crate::problems;
use crate::review_rows::{ReviewEnv, SideReview, side_review};
use crate::scm_rows::{self, ScmRow, scm_rows};
use crate::scrollbar::{Scroll, Scrollable};
use crate::scrollbar_rows::{BarPlace, BarView, GroupBarViews, GroupBars, MarksView, PxThumb};
use crate::search_rows::{self, SideSearch, field_text, result_rows};
use crate::selection::{Selection, Selections};
use crate::side_sections::{Section, split};
use crate::status_rows::{self, StatusView};

use crate::tasks::TerminalScroll;
use crate::term_rows::{TermRows, term_rows};
use crate::tools_rows::{ToolRow, tool_rows};
use crate::view::TextScroll;
use jtui::scrollbar_draw::{Look, take_column, take_row};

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

    /// Opens `path` (a file under this workspace) in the active group as a command-line / IPC
    /// request does, with the cursor at `goto` (line, column; 1-based) if given, and focuses the
    /// editor: how jed-gui shows a file in an existing window.
    pub fn open_path(&mut self, path: std::path::PathBuf, goto: Option<(usize, usize)>) {
        let (line, col) = goto.unzip();
        self.ipc_open(path, line, col);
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

    /// Waits (blocking, up to 30 s) until `start`'s file watcher is in place, handling the events
    /// that come meanwhile: for a test that changes files right after starting.
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn wait_for_watcher(&mut self) {
        use std::time::{Duration, Instant};
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.watcher_starting && Instant::now() < deadline {
            match self.rx.try_recv() {
                Ok(msg) => self.handle_app_event(msg),
                Err(_) => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        assert!(!self.watcher_starting, "the file watcher didn't start in 30 s");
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

    /// Closes this window's workspace: asks about unsaved files (or waits for saves), then
    /// `should_quit` is set and the frontend closes the window. Cancelling the prompt, a failed
    /// save or an abandoned Save As leaves it open: `closing` is then false.
    pub fn close_window(&mut self) {
        self.needs_redraw = true;
        self.input_turn(|app| app.request_quit());
    }

    /// Whether a close is under way: the save prompt is up, saves are pending, or the app is
    /// quitting. False once the user cancels (or a save fails / Save As is abandoned): the Quit
    /// walk's signal to stop.
    pub fn closing(&self) -> bool {
        self.should_quit
            || self.after_save == Some(super::AfterSave::Quit)
            || matches!(self.prompt, Some(super::prompt::Prompt::SaveAllBeforeQuit { .. }))
    }

    /// Gives the app the list of open windows' roots (jed-gui; see [`WindowRoots`]).
    pub fn set_window_roots(&mut self, roots: WindowRoots) {
        self.recent.window_roots = Some(roots);
    }

    /// What the frontend is asked to do about windows, once (`NewWindow`, `Quit`, `Open`).
    pub fn take_window_request(&mut self) -> Option<WindowRequest> {
        self.window_request.take()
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

    /// The tab bar model of `group` (an editor or terminal-area group): its tabs in order, the
    /// active one, the group's label and the drag state, for a frontend that lays the bar out
    /// itself. `None` for an unknown group.
    pub fn tab_bar_model(&self, group: GroupId) -> Option<crate::tab_bar::TabBarModel> {
        let terminal = crate::group::is_terminal_group(group);
        let groups = if terminal { &self.terminals } else { &self.groups };
        let g = groups.get(group)?;
        let active_group = if terminal {
            group == self.terminals.active
        } else {
            group == self.groups.active
        };
        let number = if terminal {
            if self.terminals.len() >= 2 {
                self.terminals
                    .ids()
                    .iter()
                    .position(|&id| id == group)
                    .and_then(|i| crate::tab_bar::TERMINAL_KEYS.get(i))
                    .map(|c| c.to_string())
            } else {
                None
            }
        } else if self.groups.len() >= 2 {
            self.groups
                .ids()
                .iter()
                .position(|&id| id == group)
                .map(|i| (i + 1).to_string())
        } else {
            None
        };
        Some(crate::tab_bar::model(
            g,
            &self.buffers,
            active_group,
            self.tab_drop_in(group),
            number,
            self.tab_lifted_in(group),
        ))
    }

    /// The split tree of the editor or the terminal area, read-only, for a frontend laying it
    /// out in its own units.
    pub fn tree_view(&self, terminal: bool) -> crate::layout::NodeView {
        if terminal {
            self.terminals.tree.view()
        } else {
            self.groups.tree.view()
        }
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
        let mut overlay = Overlay::for_tab(focused, &self.find, true, tab.buffer, buf, whitespace, blame, wrapping);
        let (outlines, buffer) = (&self.breadcrumbs, tab.buffer);
        let sticky = |b: &crate::buffer::Buffer, top: usize, max: usize| outlines.sticky_lines(buffer, b, top, max);
        if self.settings.sticky_scroll {
            overlay.sticky = Some(&sticky);
        }
        tab.view.track_target();
        let mut editor = editor_rows(buf, &mut tab.view, &self.theme, &self.settings, overlay, cols, rows);
        // A scroll animation lays the rows out away from the model's target: back to it.
        tab.view.restore_target();
        editor.scroll_key ^= tab.buffer.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let hit = GroupHits {
            group,
            grid: EditorGrid {
                gutter_cols: editor.gutter_cols,
                text_cols: editor.text_cols,
                rows: rows + usize::from(editor.top_frac > 0.0),
            },
            top_frac: editor.top_frac,
            sticky: editor.sticky.iter().map(|r| r.line).collect(),
            blame_hash: editor.blame_hash.as_ref().map(|h| {
                (
                    CellRect::new((editor.gutter_cols + h.col) as u16, h.row as u16, h.cells as u16, 1),
                    h.id.clone(),
                )
            }),
            ..GroupHits::default()
        };
        Some(GroupLayout {
            rows: GroupRows::Text(editor),
            hit,
        })
    }

    /// Lays group `group`'s text tab out (the next `group_content` / `group_layout` calls) at
    /// absolute row `rows` (`None`: at its target) while a frontend animates a scroll; the model
    /// stays at the target (`View::draw_at`).
    pub fn draw_scroll_at(&mut self, group: GroupId, rows: Option<f64>) {
        if let Some(tab) = self.groups.get_mut(group).and_then(|g| g.active_tab_mut()) {
            tab.view.draw_at(rows);
        }
    }

    /// Where group `group`'s scroll bars and marks column go in `area` (its whole editor rect):
    /// the rows' area left for them, the bars' places and the marks column. The vertical bar takes
    /// the last column (every text, diff, hex and shell tab); a text or diff tab keeps the column
    /// left of it for its marks (always, so nothing reflows; not in single file mode), and the
    /// last row for the horizontal bar when the widest line drawn is wider than its text area or
    /// it is scrolled sideways (from the sizes the last layout wrote, as the TUI does). `None`
    /// when the group has no tab or shows one the GUI scrolls in pixels (a Markdown preview) or the
    /// splash. The rows are laid out in `content`.
    pub(crate) fn group_bar_geometry(&self, group: GroupId, area: Rect) -> Option<GroupBars> {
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
        let (scroll, marks, hscroll, is_diff, is_shell, hwidth, frac) = {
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
                (
                    scroll,
                    Some(marks),
                    hscroll,
                    false,
                    false,
                    Some(t.view.width),
                    t.view.top_frac(),
                )
            } else if let Some(d) = g.active_diff_mut() {
                let scroll = d.scroll();
                let marks = crate::scrollbar_rows::diff_marks(d);
                let hscroll = Scroll::columns(&d.scroll_width, d.text_width, d.left_col);
                (scroll, Some(marks), Some(hscroll), true, false, None, d.top_frac)
            } else if let Some(h) = g.active_hex_mut() {
                (h.scroll(), None, None, false, false, None, h.top_frac)
            } else if let Some(s) = g.active_shell() {
                (
                    TerminalScroll { run: &s.run }.scroll(),
                    None,
                    None,
                    false,
                    true,
                    None,
                    s.run.scroll_frac(),
                )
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
            let hit = BarHit {
                track: place.track.into(),
                thumb: shown.vthumb(place.track.height),
            };
            // The GUI's text bar draws its thumb itself, in pixels: the cells are the track only.
            let px = self.bar_in_pixels(place.target).then_some(PxThumb {
                scroll: shown,
                frac,
                look,
            });
            let rows = match px {
                Some(_) => crate::scrollbar_rows::vertical_rows(
                    place.area,
                    place.track,
                    Scroll { shown: false, ..scroll },
                    Look::Normal,
                    base,
                    header,
                    theme,
                ),
                None => {
                    crate::scrollbar_rows::vertical_rows(place.area, place.track, scroll, look, base, header, theme)
                }
            };
            out.vertical = Some(BarView {
                px,
                target: place.target,
                area: place.area.into(),
                track: place.track.into(),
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
            out.marks = Some(MarksView {
                area: area.into(),
                base,
                rows,
            });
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
            let hit = BarHit {
                track: track.into(),
                thumb: shown.thumb(track.width),
            };
            let rows = crate::scrollbar_rows::horizontal_rows(place.area, track, hs, look, base, theme);
            out.horizontal = Some(BarView {
                px: None,
                target: place.target,
                area: place.area.into(),
                track: track.into(),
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
        // A partly scrolled tab's partly shown bottom row is hit too.
        let text = CellRect {
            height: hex.text.height + u16::from(hex.top_frac > 0.0),
            ..hex.text
        };
        let hit = GroupHits {
            group,
            hex: Some((text, hex.hit.clone())),
            top_frac: hex.top_frac,
            ..GroupHits::default()
        };
        Some(GroupLayout {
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
            shell: Some(term.area),
            top_frac: term.top_frac,
            ..GroupHits::default()
        };
        Some(GroupLayout {
            rows: GroupRows::Shell(term),
            hit,
        })
    }

    /// The bottom panel in `area` (its own cells: the frontend gives it the panel's region), from
    /// the same `panel_rows` model the TUI paints: the tab strip, the shown list or a task tab's
    /// terminal, and the hit data. Fits the list and the task run as `ui::panel` / `ui::task` do.
    /// `None` while the panel is hidden.
    pub fn panel_view(&mut self, area: CellRect) -> Option<PanelView> {
        if !self.ui.panel_visible {
            return None;
        }
        let tab = self.ui.panel_tab;
        let focused = self.ui.focus == Focus::Panel && self.prompt.is_none() && self.palette.is_none();
        let term_focused = focused && self.cheat_sheet.is_none();
        let frac = self.list_frac(ListSurface::Panel);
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
            frac,
        };
        Some(panel_view(input, area.into()))
    }

    /// What the pointer at panel-local cell (`x`, `y`) of `view` is over: a tab, a task tab's
    /// `×`, the list's row, the task terminal's cell, the scroll bar, or the border (its top row).
    pub fn panel_target(&mut self, view: &PanelView, x: i32, y: i32) -> MouseTarget {
        let (px, py) = cell_u16(x, y);
        let at = CellPos { x: px, y: py };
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
        // A partly scrolled list also shows the part of one more row below its area.
        let more = |h: &crate::layout::ListHit| {
            let below = CellRect {
                y: h.list.y + h.list.height,
                height: 1,
                ..h.list
            };
            view.list_shift.is_some() && below.contains(at)
        };
        let row = view
            .list
            .as_ref()
            .filter(|h| h.list.contains(at) || more(h))
            .and_then(|h| h.rows.get((py.saturating_sub(h.list.y)) as usize).cloned());
        let term = match (self.ui.panel_tab, &view.term) {
            (PanelTab::Task(_), Some(t)) => {
                Some(term_point_below(task_area(view.area.into()), px, py, t.top_frac > 0.0))
            }
            _ => None,
        };
        MouseTarget::Panel(PanelHit { row, term })
    }

    /// The status bar in `cols` columns (one row), from the same `status_rows` model the TUI
    /// paints: its segments, the base colour and each clickable item's cells.
    pub fn status_view(&self, cols: u16) -> StatusView {
        status_rows::status_view(self, Rect::new(0, 0, cols, 1))
    }

    /// The activity bar's active-item marker colour: the status bar's background
    /// (`status_rows::activity_marker`, the TUI's too).
    pub fn activity_marker(&self) -> Option<jtui::style::Rgb> {
        status_rows::activity_marker(self)
    }

    /// What the pointer at bar-local cell (`x`, `y`) of `view` is over: the problem counts, the
    /// indentation item, the language, the environment, else the bar itself, else nothing. Like
    /// the TUI's `handle_mouse`, a prompt swallows the mouse.
    pub fn status_target(&self, view: &StatusView, x: i32, y: i32) -> MouseTarget {
        if self.prompt.is_some() || x < 0 || y < 0 {
            return MouseTarget::Nothing;
        }
        let (px, py) = cell_u16(x, y);
        let at = CellPos { x: px, y: py };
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
    /// `pointer_at` does); otherwise text is the I-beam, a border its resize arrow, a terminal
    /// screen its program's own shape (OSC 22) and everything else, clickable items too, the
    /// normal arrow (never a hand). The TUI resolves the same shapes from its `HitMap`.
    pub fn pointer_for(&self, target: &MouseTarget) -> crate::terminal::Pointer {
        use crate::terminal::Pointer;
        let divider = |dir: crate::layout::SplitDir| match dir {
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
            Some(Drag::Divider(id)) => return divider(id.dir),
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
            MouseTarget::Divider(id) => divider(id.dir),
            MouseTarget::Editor(hit) => match &hit.view {
                ViewPoint::Text(Some(p)) if p.in_text => Pointer::Text,
                ViewPoint::Diff(p) => {
                    let button = p.button.is_some() || p.revert.is_some() || p.apply.is_some();
                    if !button && p.cell.is_some() {
                        Pointer::Text
                    } else {
                        Pointer::Default
                    }
                }
                ViewPoint::Hex(p) => match p.part {
                    HexPart::Follow(_) | HexPart::Toggle => Pointer::Default,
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
            MouseTarget::Panel(hit) => {
                if hit.row.is_none() && hit.term.is_some() {
                    // The panel's task screen, as a shell tab's: its program's shape.
                    match self.ui.panel_tab {
                        PanelTab::Task(id) => self.tasks.get(id).map_or(Pointer::Default, Self::terminal_pointer),
                        _ => Pointer::Default,
                    }
                } else {
                    Pointer::Default
                }
            }
            MouseTarget::Find {
                part: FindPart::Input(..),
                ..
            } => Pointer::Text,
            MouseTarget::Palette(PalettePart::Input(_)) => Pointer::Text,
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
                    let below = app
                        .shown_task()
                        .and_then(|id| app.tasks.get(id))
                        .is_some_and(|r| r.scroll_frac() > 0.0);
                    DragPoint::Terminal(term_point_below(task_area(at.area.into()), at.x, at.y, below))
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

    /// What group `group`'s active image tab shows, for the frontend to paint, after telling the
    /// tab its view is `viewport` device pixels (scale is device pixels per image pixel, so the
    /// status bar's `Fit (37%)` is what the window draws). `None` when the active tab is not an
    /// image.
    pub fn group_image(&mut self, group: GroupId, viewport: (u32, u32), cell: (u32, u32)) -> Option<ImageView> {
        let t = self.groups.get_mut(group)?.active_image_mut()?;
        t.set_viewport(viewport.0, viewport.1);
        t.set_cell(cell.0, cell.1);
        Some(ImageView {
            tab: t.id,
            state: t.state.clone(),
            frame: t.frame.clone(),
            scale: t.scale(),
            pan: t.pan,
            status: t.status(),
        })
    }

    /// The frontend zooms group `group`'s picture by `factor` around the pointer, `at` pixels
    /// from the view's centre (device pixels).
    pub fn image_zoom_at(&mut self, group: GroupId, factor: f32, at: (f32, f32)) {
        if let Some(t) = self.groups.get_mut(group).and_then(|g| g.active_image_mut()) {
            t.zoom_at(factor, at);
            self.needs_redraw = true;
        }
    }

    /// The frontend moves group `group`'s picture by `dx`, `dy` device pixels (the picture
    /// follows the pointer: positive moves it right / down).
    pub fn image_pan_by(&mut self, group: GroupId, dx: f32, dy: f32) {
        if let Some(t) = self.groups.get_mut(group).and_then(|g| g.active_image_mut()) {
            t.pan_by(-dx, -dy);
            self.needs_redraw = true;
        }
    }

    /// A press in group `group`'s picture focuses the group.
    pub fn image_press(&mut self, group: GroupId) {
        self.focus_group(group);
        self.needs_redraw = true;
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
            top_frac: diff.top_frac,
            blame_hash: diff.hit.blame_hash.as_ref().cloned(),
            ..GroupHits::default()
        };
        Some(GroupLayout {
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
        self.demo_many_diagnostics(2);
    }

    /// `n` demo warnings (the first an error) on the active file, one per line, for a long
    /// Problems list.
    pub fn demo_many_diagnostics(&mut self, n: usize) {
        use crate::buffer::pos::{LspPos, PosEncoding};
        use crate::diagnostics::{Diagnostic, Severity};
        use crate::lsp::ServerId;
        use crate::lsp::diagnostics::{Item, Published};
        let Some(path) = self.active_buffer().map(|b| b.path.clone()) else {
            return;
        };
        let item = |severity, line| Item {
            start: LspPos { line, character: 0 },
            end: LspPos { line, character: 1 },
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
                items: (0..n)
                    .map(|i| item(if i == 0 { Severity::Error } else { Severity::Warning }, i as u32))
                    .collect(),
            },
        );
        // The open buffer lists them (as a server's publish places them).
        if let Some(buf) = self
            .group()
            .active_tab()
            .map(|t| t.buffer)
            .and_then(|id| self.buffers.get_mut(id))
        {
            self.lsp.load_diagnostics(buf);
        }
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

    /// What the pointer is over at content-area cell (`col`, `row`) of group `group`, with the
    /// hit data `group_content` laid out: a scroll bar's track (the rest of a bar and the marks
    /// column are no one's), the inline blame hash, a diff's buttons and columns, a hex tab's
    /// inspector, a shell's screen, or the text. Cells are local to the group's content area
    /// (the frontend found the group and the cell inside its content rect).
    pub fn group_content_target(&mut self, group: GroupId, hit: Option<&GroupHits>, col: i32, row: i32) -> MouseTarget {
        if self.prompt.is_some() {
            return MouseTarget::Nothing;
        }
        let Some(hit) = hit else {
            return MouseTarget::Nothing;
        };
        let cell = |n: i32| n.clamp(0, i32::from(u16::MAX)) as u16;
        if let Some(bars) = &hit.bars {
            let (x, y) = (cell(col), cell(row));
            let both = [bars.vertical.as_ref(), bars.horizontal.as_ref()];
            if let Some(v) = both.iter().flatten().find(|v| v.on_track(x, y)) {
                return bar_target(v, x, y);
            }
            // The rest of a bar (a diff's header cell, the corner) and the marks column.
            if both.iter().flatten().any(|v| v.in_area(x, y)) || bars.marks.as_ref().is_some_and(|m| m.at(x, y)) {
                return MouseTarget::Nothing;
            }
        }
        // A line sticky scroll pinned over the text's top rows (left of the bars, checked above).
        if row >= 0
            && let Some(&line) = hit.sticky.get(row as usize)
            && col >= 0
            && col < i32::from(hit.grid.gutter_cols as u16 + hit.grid.text_cols as u16)
            && self.any_group(group).is_some_and(|g| g.active_tab().is_some())
        {
            return MouseTarget::StickyLine(group, line);
        }
        // An inline blame's hash opens its commit.
        let special = match &hit.blame_hash {
            Some((r, id)) if col >= 0 && row >= 0 && r.contains(CellPos::new(cell(col), cell(row))) => {
                Special::BlameHash(id.clone())
            }
            _ => Special::None,
        };
        if let Some(h) = &hit.diff
            && self.any_group(group).is_some_and(|g| g.active_diff().is_some())
        {
            return MouseTarget::Editor(EditorHit {
                group,
                view: diff_point_in(h, cell(col), cell(row)),
                special,
            });
        }
        if let Some((text, panel)) = &hit.hex
            && self.any_group(group).is_some_and(|g| g.active_hex().is_some())
        {
            return MouseTarget::Editor(EditorHit {
                group,
                view: hex_point_in(panel.as_ref(), Rect::from(*text), cell(col), cell(row)),
                special,
            });
        }
        if self.any_group(group).is_some_and(|g| g.active_shell().is_some()) {
            let Some(area) = hit.shell else {
                return MouseTarget::Nothing;
            };
            return MouseTarget::Editor(EditorHit {
                group,
                view: ViewPoint::Terminal(term_point_below(
                    Rect::from(area),
                    cell(col),
                    cell(row),
                    hit.top_frac > 0.0,
                )),
                special,
            });
        }
        if self.any_group(group).is_none_or(|g| g.active_tab().is_none()) {
            return MouseTarget::Nothing;
        }
        MouseTarget::Editor(EditorHit {
            group,
            view: ViewPoint::Text(self.grid_point(group, hit.grid, col, row, false)),
            special,
        })
    }

    /// What a drag in progress needs from content-area cell (`col`, `row`) of `group`, with the
    /// hit data `group_content` laid out: a scroll bar's pointer along its track, the text
    /// position, a diff or hex cell, or a shell's screen point. `DragPoint::None` for a drag that isn't over content or a gone subject.
    pub fn content_drag_point(&mut self, group: GroupId, hit: Option<&GroupHits>, col: i32, row: i32) -> DragPoint {
        let cell = |n: i32| n.clamp(0, i32::from(u16::MAX)) as u16;
        match self.drag.clone() {
            // A thumb drag: the pointer along the bar's track (before or past it included).
            Some(Drag::ScrollBar { target, .. }) => {
                let Some(bar) = hit.and_then(|h| h.bars.as_ref()).and_then(|b| b.bar(target)) else {
                    return DragPoint::None;
                };
                let track = bar.hit.track;
                match target {
                    ScrollTarget::Columns(_) => DragPoint::ScrollBar {
                        along: col - i32::from(track.x),
                        len: track.width,
                    },
                    _ => DragPoint::ScrollBar {
                        along: row - i32::from(track.y),
                        len: track.height,
                    },
                }
            }
            Some(Drag::Text { .. } | Drag::AddedText { .. } | Drag::Column) => {
                let Some(hit) = hit else {
                    return DragPoint::None;
                };
                DragPoint::Text(self.grid_point(group, hit.grid, col, row, true))
            }
            Some(Drag::Diff(_)) => hit
                .and_then(|h| h.diff.as_ref())
                .map_or(DragPoint::None, |h| DragPoint::Diff(diff_cell(h, cell(col), cell(row)))),
            Some(Drag::Hex(_)) => hit.and_then(|h| h.hex.as_ref()).map_or(DragPoint::None, |(text, _)| {
                DragPoint::Hex(rel_cell(Rect::from(*text), cell(col), cell(row)))
            }),
            Some(Drag::Terminal { run, .. } | Drag::Report { run }) => {
                if self
                    .any_group(group)
                    .and_then(|g| g.active_shell())
                    .is_none_or(|s| s.run.id != run)
                {
                    return DragPoint::None;
                }
                let Some(area) = hit.and_then(|h| h.shell) else {
                    return DragPoint::None;
                };
                let below = hit.is_some_and(|h| h.top_frac > 0.0);
                DragPoint::Terminal(term_point_below(Rect::from(area), cell(col), cell(row), below))
            }
            _ => DragPoint::None,
        }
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

/// An image tab as the frontend paints it (`App::group_image`).
#[derive(Debug, Clone)]
pub struct ImageView {
    /// `ImageTab::id`: with the frame's `Arc` pointer, the key of the painted copy.
    pub tab: u64,
    pub state: crate::image_tab::State,
    pub frame: Option<std::sync::Arc<image::RgbaImage>>,
    /// Device pixels per image pixel.
    pub scale: f32,
    /// The image point at the view's centre, relative to the picture's centre, in image pixels.
    pub pan: (f32, f32),
    /// The status text for a state with no picture ("Loading…", "image too large (W × H)", ...).
    pub status: String,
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
    /// An image tab (`active_image` gives its model; the frontend paints the frame).
    Image,
    /// A shell tab (`group_shell` gives its rows).
    Shell,
}

/// What a laid-out group's pointer resolves: small, and no rows (those stay with the frontend).
#[derive(Debug, Clone, Default)]
pub struct GroupHits {
    /// The group, so `GroupLayouts::get` finds its hit data.
    pub group: GroupId,
    /// A text tab's grid (gutter and text columns, rows), as `group_layout` fitted it.
    pub grid: EditorGrid,
    /// How far the text is scrolled up, as a fraction of a row (`View::top_frac`, a diff's, hex
    /// tab's or shell's own): the pixel frontend shifts the rows' hit tests by it (`grid.rows`
    /// counts the partial row; a diff's header and a hex tab's inspector stay put).
    pub top_frac: f32,
    /// The lines sticky scroll pinned over the text's top rows (one row each, whole rows from
    /// the editor's top, not shifted by `top_frac`).
    pub sticky: Vec<usize>,
    /// The bars and marks column (`group_bar_views`' result, as `group_content` laid them out).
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

/// Every group's hit data, as the frontend hands it back after laying the rows out (to
/// `group_content_target`, `content_drag_point` and `fill_popups`).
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

/// One group's content as the frontend measured it, laid out by `App::group_content`: the banner
/// (its first row), the find widget, the bars and marks column, and the rows. The cell rects are
/// in the content area's cells (origin 0,0). `find` is laid out from the content's top (before the
/// pad), while `layout`'s hit data and `bars` are in `editor`'s cells (below the banner and pad).
#[derive(Debug, Clone)]
pub struct GroupContentFrame {
    pub group: GroupId,
    pub content: GroupContent,
    /// The group's editor area in cells: the content the frontend measured, less the banner and
    /// the find widget's pad (the rows are inside `content_area`).
    pub editor: CellRect,
    /// The area the rows were laid out in: `editor` minus the bars.
    pub content_area: CellRect,
    pub banner: Option<crate::disk::BannerView>,
    /// The breadcrumbs row (below the banner), placed in the content's cells.
    pub breadcrumbs: Option<BreadcrumbsRow>,
    pub find: Option<FindView>,
    pub layout: Option<GroupLayout>,
}

/// A group's breadcrumbs row as `group_content` laid it out: the crumbs placed in cells
/// (`breadcrumbs::layout`) and where the symbol crumbs are (cells of the content area).
#[derive(Debug, Clone)]
pub struct BreadcrumbsRow {
    pub row: CellRect,
    pub view: crate::breadcrumbs::View,
    pub hit: crate::layout::BreadcrumbsHit,
}

/// One group `fill_popups` builds popups for: its id and what it shows. The anchors are mapped
/// in the rows' grid, from the hit data in the `GroupLayouts` the frontend also hands it, so the
/// cells are local to the group's editor area (the frontend places them in pixels).
#[derive(Debug, Clone)]
pub struct PopupArea {
    pub group: GroupId,
    pub content: GroupContent,
}

impl App {
    /// What group `group` shows in its content area.
    pub fn group_content_kind(&self, group: GroupId) -> Option<GroupContent> {
        if crate::group::is_terminal_group(group) {
            let g = self.terminals.get(group)?;
            return Some(if g.active_shell().is_some() {
                GroupContent::Shell
            } else {
                GroupContent::Splash
            });
        }
        let g = self.groups.get(group)?;
        Some(if g.tabs.is_empty() {
            GroupContent::Splash
        } else if g.active_tab().is_some() {
            GroupContent::Text
        } else if g.active_diff().is_some() {
            GroupContent::Diff
        } else if g.active_hex().is_some() {
            GroupContent::Hex
        } else if g.active_markdown().is_some() {
            GroupContent::Markdown
        } else if g.active_image().is_some() {
            GroupContent::Image
        } else {
            GroupContent::Shell
        })
    }

    /// The open find widget's content (its inputs, toggles, count and message); the frontend
    /// sizes and places it and tells `group_content` how many rows it covers.
    pub fn find_view(&self) -> Option<FindView> {
        find_view(self)
    }

    /// Lays group `group`'s content out in `cols` x `rows` cells (local origin): its
    /// changed-on-disk banner (the first row), the find widget and the rows it covers
    /// (`find_pad` editor rows, from the frontend, while `find_rows::pads_editor`), the scroll bars and marks column, and the
    /// rows. What the frontend measured is `editor`; the rows are in `content_area`. `None` for a
    /// Markdown preview or the splash: the frontend typesets or paints those itself.
    pub fn group_content(&mut self, group: GroupId, cols: u16, rows: u16, find_pad: u16) -> Option<GroupContentFrame> {
        let content = self.group_content_kind(group)?;
        if matches!(content, GroupContent::Splash | GroupContent::Markdown) {
            return None;
        }
        let mut editor = Rect::new(0, 0, cols, rows);
        // The changed-on-disk banner takes the editor's first row (leaving it one).
        let mut banner = None;
        if !crate::group::is_terminal_group(group)
            && let Some(g) = self.groups.get(group)
            && let Some(buf) = crate::disk::banner_buffer(g.tabs.get(g.active), &self.buffers)
            && buf.disk_conflict.is_some()
            && editor.height >= 2
        {
            let row = Rect { height: 1, ..editor };
            banner = Some(crate::disk::banner_view(row, &buf.name(), buf.has_edits()));
            editor.y += 1;
            editor.height -= 1;
        }
        // The breadcrumbs row (the setting, a text tab) takes the next row (leaving one).
        let mut breadcrumbs = None;
        if self.breadcrumbs_shown(group) && editor.height >= 2 {
            let row: CellRect = Rect { height: 1, ..editor }.into();
            let view = crate::breadcrumbs::layout(self.group_crumbs(group), cols);
            let hit = view.hit(row);
            breadcrumbs = Some(BreadcrumbsRow { row, view, hit });
            editor.y += 1;
            editor.height -= 1;
        }
        // The find widget over the active editor group: over a diff's top rows (no pad), or
        // above the text, which starts under it.
        let active = !crate::group::is_terminal_group(group) && group == self.groups.active;
        let mut find = None;
        if active {
            let g = self.groups.get(group)?;
            if g.active_diff().is_some() {
                find = find_view(self);
            } else if g.active_tab().is_some() || g.active_hex().is_some() {
                find = find_view(self);
                // Only while scrolled to the top (as the TUI's `find_rows::pad`): scrolled down,
                // the widget floats over the text.
                let pad = if crate::find_rows::pads_editor(self) {
                    find_pad.min(editor.height.saturating_sub(1))
                } else {
                    0
                };
                editor.y += pad;
                editor.height -= pad;
            }
        }
        // The bars and marks column take their cells first; the rows get what is left. A pass
        // whose rows show the sideways bar wanted / gone lays them out again with the other
        // reserve, as the TUI's second draw does.
        let mut bars = self.group_bar_geometry(group, editor);
        let mut pass = 0;
        let layout = loop {
            let area = bars.as_ref().map_or(editor, |b| b.content);
            let mut laid = match content {
                GroupContent::Text => self.group_layout(group, usize::from(area.width), usize::from(area.height)),
                GroupContent::Diff => self.group_diff(group, area.width, area.height),
                GroupContent::Hex => self.group_hex(group, area.width, area.height),
                GroupContent::Shell => self.group_shell(group, area.width, area.height),
                GroupContent::Splash | GroupContent::Markdown | GroupContent::Image => None,
            };
            let text = laid
                .as_ref()
                .and_then(|l| l.text_rows())
                .map(|r| (r.gutter_cols, r.text_cols));
            let views = bars.as_ref().map(|b| self.group_bar_views(group, b, text));
            let relayout = views.as_ref().is_some_and(|v| v.relayout);
            if let Some(l) = &mut laid {
                // The bars live in the hit data alone (the frame paints from there too).
                l.hit.bars = views;
            }
            if pass == 0 && relayout {
                pass += 1;
                bars = self.group_bar_geometry(group, editor);
                continue;
            }
            break laid;
        };
        let content_area = bars.as_ref().map_or(editor, |b| b.content);
        Some(GroupContentFrame {
            group,
            content,
            editor: editor.into(),
            content_area: content_area.into(),
            banner,
            breadcrumbs,
            find,
            layout,
        })
    }

    /// The strip the hidden terminal area would take in `cols` x `rows` cells of the editor's
    /// column: the area's own cells (0-based, its top left at 0,0), its height the clamped
    /// `terminal_height` and its width the whole column. `None` while the area is shown or when
    /// there is no room for it. The GUI's column has no activity bar or side panel, so the strip
    /// spans the full width.
    pub fn terminal_strip(&self, cols: u16, rows: u16) -> Option<CellRect> {
        if self.ui.terminal_visible {
            return None;
        }
        let h = self.terminal_area_height(rows);
        (h > 0).then_some(CellRect::new(0, 0, cols, h))
    }

    /// The hidden terminal area's strip to shade while a shell tab's drag targets it: the same
    /// rect `terminal_strip` computes, `None` unless a shell dragged over the strip would dock
    /// there. The frontend paints it (the TUI's `drawn_terminal_strip_shade` reads its hit map
    /// instead, since its strip sits in the screen's coordinates).
    pub fn terminal_strip_shade(&self, cols: u16, rows: u16) -> Option<CellRect> {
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

    /// The drag in progress, for a frontend resolving its point in its own units.
    pub fn dragging(&self) -> Option<&Drag> {
        self.drag.as_ref()
    }

    /// The input of the find widget a drag in progress extends the selection of.
    pub fn find_dragging(&self) -> Option<crate::find::Field> {
        match self.drag {
            Some(Drag::Field(super::mouse::FieldTarget::Find(f))) => Some(f),
            _ => None,
        }
    }

    /// Handles a pointer event over the workspace. The frontend resolved `target` (what the
    /// pointer is over) and, while a drag is in progress, `point` (where the pointer puts what it
    /// drags). `fallback`: the group a left press on nothing focuses (a frontend's own layout
    /// knows it). The pointer carries no cell; a pixel frontend places its own menus.
    pub fn workspace_mouse(
        &mut self,
        target: MouseTarget,
        point: DragPoint,
        action: MouseAction,
        fallback: Option<GroupId>,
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
            let dragging = app.drag.is_some();
            match action.kind {
                PointerKind::Move {
                    button: Some(Button::Left),
                } if dragging => app.drag_move(&target, point, action),
                PointerKind::Up(Button::Left) if dragging => app.drag_end(&target, point, action),
                _ => {
                    if matches!(target, MouseTarget::Nothing)
                        && action.kind == PointerKind::Down(Button::Left)
                        && app.prompt.is_none()
                        && let Some(g) = fallback
                    {
                        app.focus_group(g);
                    }
                    app.mouse_on_with(target, action, false, None);
                }
            }
        });
    }

    /// The group (an editor's or the terminal area's) whose active shell is run `run`.
    pub fn shell_group(&self, run: crate::tasks::RunId) -> Option<GroupId> {
        let found = |ids: Vec<GroupId>, groups: &crate::group::Groups| {
            ids.into_iter().find(|&id| {
                groups
                    .get(id)
                    .and_then(|g| g.active_shell())
                    .is_some_and(|s| s.run.id == run)
            })
        };
        found(self.groups.ids(), &self.groups).or_else(|| found(self.terminals.ids(), &self.terminals))
    }

    /// The tab a drag in flight started on, when it is a tab drag: its group and whether the tab
    /// is a shell (a frontend resolves the pixel target itself; `can_dock` filters the terminal
    /// area for the other tabs).
    pub fn tab_drag_info(&self) -> Option<(GroupId, bool)> {
        let Some(Drag::Tab(d)) = &self.drag else {
            return None;
        };
        let shell = self
            .any_group(d.from)
            .is_some_and(|g| matches!(g.tabs.get(d.index), Some(crate::group::Tab::Shell(_))));
        Some((d.from, shell))
    }

    /// The zone a dragged tab would drop on in `group`'s content: `None` when no drag targets
    /// it, `Some(None)` for the whole (a move into the group), `Some(Some(side))` for the half
    /// the split would take.
    pub fn tab_drop_zone(&self, group: GroupId) -> Option<Option<crate::layout::DropSide>> {
        match &self.drag {
            Some(Drag::Tab(d)) => match d.target {
                Some(TabDrop::Editor { group: g, side }) if g == group => Some(side),
                _ => None,
            },
            _ => None,
        }
    }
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
    /// The fraction of a row the first one is scrolled up (a pixel wheel, `App::list_frac`): the
    /// frontend draws the rows that far up, and `rows` has one more.
    pub frac: f32,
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
    /// The fraction of a row the first is scrolled up (a pixel wheel); `rows` has one more.
    pub frac: f32,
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
    /// The fraction of a row the first is scrolled up (a pixel wheel); `rows` has one more.
    pub frac: f32,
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
    /// The pointer's offset from the panel's left edge in pixels: the panel width a border drag
    /// sets (`App.ui.side_gui_width`; the TUI's cell width comes from its own hit map).
    pub width_px: u16,
    /// Body rows from the pointer's row to the panel's bottom.
    pub to_bottom: u16,
    /// The same counted from the row boundary nearest the pointer (a history divider drag: the
    /// divider is a line on a boundary, so the section's top follows it).
    pub to_bottom_near: u16,
    /// The body's rows.
    pub body: u16,
    /// A text field drag's offset in the field's text (byte).
    pub field: usize,
    /// A scroll bar drag's pointer along the track and the track's length (the frontend's
    /// units: [`App::side_bar`] and [`App::side_bar_point`] are asked in the same ones).
    pub bar_along: i32,
    pub bar_len: u16,
}

/// `side_sections::split` for the GUI, which gives a section's divider row no height: a collapsed
/// section is just its header (1 row), and the row it frees goes to the tree (the list above).
fn gui_split(body: usize, sections: &[Section]) -> (u16, Vec<u16>) {
    let (mut tree, mut heights) = split(body.min(usize::from(u16::MAX)) as u16, sections);
    for (h, s) in heights.iter_mut().zip(sections) {
        if s.collapsed && *h >= 2 {
            *h -= 1;
            tree += 1;
        }
    }
    (tree, heights)
}

/// A history divider drag's `to_bottom` (the GUI's rows) in `split`'s rows, which `drag_side_section`
/// counts in: each collapsed section from the dragged one down is a row taller there.
fn split_rows(to_bottom: u16, body: u16, sections: &[Section], dragged: usize) -> u16 {
    let (_, heights) = split(body, sections);
    let collapsed = heights
        .iter()
        .zip(sections)
        .skip(dragged)
        .filter(|(h, s)| **h > 0 && s.collapsed)
        .count();
    to_bottom + collapsed as u16
}

impl SidePoint {
    /// Only the width in pixels (what a border drag reads).
    pub fn width_px(px: u16) -> SidePoint {
        SidePoint {
            width_px: px,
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
    pub area: CellRect,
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
        let (tree_rows, heights) = gui_split(body, &self.side_sections());
        let tree_rows = usize::from(tree_rows);
        self.explorer.fit(tree_rows);
        let drop = self.explorer_drop_target();
        let scroll = self.explorer.scroll;
        // A pixel wheel's partly scrolled first row: one more row below it.
        let frac = self.list_frac(ListSurface::Side);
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
                self.explorer.height + usize::from(frac > 0.0),
            ),
            frac,
            count: self.explorer.row_count(),
            scroll,
            focused: panel_focus,
            tree_rows,
            file_history,
            history,
        }
    }

    /// The File History section in `height` rows (its header included; see `SideHistory`).
    fn side_file_history(&mut self, height: usize, panel_focus: bool) -> SideHistory {
        let frac = self.list_frac(ListSurface::FileHistory);
        let view = &mut self.file_history_view;
        let mut out = SideHistory {
            title: "FILE HISTORY",
            collapsed: view.collapsed(),
            focused: panel_focus && view.focused(),
            height,
            top: 0,
            len: view.entries.len(),
            frac: 0.0,
            rows: Vec::new(),
            note: None,
        };
        if out.collapsed || height <= 1 {
            return out;
        }
        view.fit(height - 1);
        out.top = view.scroll();
        if view.entries.is_empty() {
            out.note = Some(placeholder(view.loading, view.error.as_deref()));
            return out;
        }
        let now = history::now_ms();
        let selected = view.selected_row();
        let frac = if frac > 0.0 && view.entries.len() > height - 1 {
            frac
        } else {
            0.0
        };
        out.frac = frac;
        out.rows = view
            .entries
            .iter()
            .enumerate()
            .skip(out.top)
            .take(height - 1 + usize::from(frac > 0.0))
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
        let frac = self.list_frac(ListSurface::History);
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
            frac: 0.0,
            rows: Vec::new(),
            note: None,
        };
        if out.collapsed || height <= 1 {
            return out;
        }
        view.fit(height - 1);
        out.top = view.scroll();
        out.len = view.row_count();
        let commits = view.rows().len();
        if commits == 0 {
            out.note = Some(placeholder(view.loading, view.error.as_deref()));
            return out;
        }
        let now = history::now_ms();
        let selected = view.selected_row();
        let frac = if frac > 0.0 && view.row_count() > height - 1 {
            frac
        } else {
            0.0
        };
        out.frac = frac;
        out.rows = (out.top..view.row_count().min(out.top + height - 1 + usize::from(frac > 0.0)))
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
        let frac = self.list_frac(ListSurface::Side);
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
                frac: 0.0,
                focused: panel_focus,
                history: None,
            };
        };
        let branch = status.label();
        let (list_rows, heights) = gui_split(body, &self.scm_sections());
        let list_rows = usize::from(list_rows);
        let mut out = SideScm {
            branch: Some(branch),
            note: None,
            list_rows,
            rows: Vec::new(),
            count: 0,
            scroll: 0,
            frac: 0.0,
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
            let frac = if frac > 0.0 && rows.len() > list_rows {
                frac
            } else {
                0.0
            };
            out.rows = scm_rows(view, &rows, selected, top, list_rows + usize::from(frac > 0.0));
            out.count = rows.len();
            out.scroll = top;
            out.frac = frac;
        }
        if heights[0] > 0 {
            out.history = Some(self.side_git_history(true, usize::from(heights[0]), panel_focus));
        }
        out
    }

    /// Fits the Search view to a body of `rows` rows (the header: inputs, messages, summary; the
    /// results under it) and gives what it shows: the GUI's `ui::search`. The result lines are
    /// whole: the GUI clips them in its UI font.
    pub fn side_search(&mut self, rows: usize) -> SideSearch {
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
            frac: 0.0,
            rows: Vec::new(),
        };
        let frac = self.list_frac(ListSurface::Side);
        let (Some(results), true) = (self.search.as_ref().filter(|_| out.error.is_none()), list_rows > 0) else {
            return out;
        };
        let view = &mut self.search_view;
        view.fit(results, list_rows);
        let top = view.scroll(results);
        let with = view.replacement(results);
        let preview = with.as_ref().zip(results.matcher.as_ref()).map(|(w, m)| (m, w));
        out.count = crate::grouped::row_count(&results.files);
        out.scroll = top;
        out.frac = if frac > 0.0 && out.count > list_rows { frac } else { 0.0 };
        out.rows = result_rows(
            results,
            top,
            list_rows + usize::from(out.frac > 0.0),
            view.selected_row(results),
            view.hover.as_ref(),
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
        let frac = self.list_frac(ListSurface::Side);
        let view = &mut self.tools_view;
        view.fit(&all, rows);
        let top = view.scroll(&all);
        let selected = view.selected_row(&all);
        let frac = if frac > 0.0 && all.len() > rows { frac } else { 0.0 };
        SideTools {
            rows: tool_rows(&all, top, rows + usize::from(frac > 0.0), selected),
            count: all.len(),
            scroll: top,
            frac,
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

    /// The open prompt's content (its lines, buttons and input); the frontend sizes and centres
    /// the box.
    pub fn dialog_view(&self) -> Option<crate::dialog_rows::DialogView> {
        let prompt = self.prompt.as_ref()?;
        Some(crate::dialog_rows::dialog_view(self, prompt))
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

    /// The Code Review panel in a body of `rows` rows: the GUI's `ui::review`. The text lines are
    /// whole (the GUI truncates them in its UI font); `button_rows` is how many rows the GUI's
    /// pixel flow of the submit buttons (`BUTTONS`) takes at its width, kept under PENDING's
    /// header.
    pub fn side_review(&mut self, rows: usize, button_rows: usize) -> SideReview {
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
        side_review(&mut self.review, env, rows, button_rows)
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
                Some(Drag::SideBorder) => DragPoint::SideWidthPx(at.width_px),
                Some(Drag::HistoryDivider | Drag::FileHistoryDivider) => {
                    let (sections, dragged) = match app.drag {
                        Some(Drag::FileHistoryDivider) => (app.side_sections().to_vec(), 0),
                        _ if app.ui.side_panel == SidePanel::SourceControl => (app.scm_sections().to_vec(), 0),
                        _ => (app.side_sections().to_vec(), 1),
                    };
                    DragPoint::SideSection {
                        to_bottom: split_rows(at.to_bottom_near, at.body, &sections, dragged),
                        body: at.body,
                    }
                }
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

/// The pointer over a side panel view's part: text inputs are the I-beam, dividers their resize
/// arrow, everything else (rows and buttons too) the normal arrow.
fn pointer_side(hit: &SideHit) -> crate::terminal::Pointer {
    use crate::terminal::Pointer;
    match hit {
        SideHit::Search(Some(p)) if matches!(p.part, SearchPart::Input(..)) => Pointer::Text,
        SideHit::Review(Some(ReviewPart::Divider(_))) => Pointer::RowResize,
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

/// The pointer at cell (`x`, `y`) on `bar`: the bar's target, where along its track the pointer
/// is, and whether it is on the thumb (`group_content_target`'s bar step).
fn bar_target(bar: &BarView, x: u16, y: u16) -> MouseTarget {
    MouseTarget::ScrollBar(crate::scrollbar_rows::bar_point(bar.target, bar.hit.into(), x, y))
}

/// The editor's grid in cells, as the frontend laid it out: the gutter's and the text area's
/// width and the rows (the area's top left is cell 0, 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EditorGrid {
    pub gutter_cols: usize,
    pub text_cols: usize,
    pub rows: usize,
}
