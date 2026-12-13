//! Mouse: clicks, double/triple clicks, drags, wheel.

use std::collections::HashMap;
use std::time::Instant;

use crossterm::event::MouseEvent;
use ratatui::layout::Rect;
use ropey::Rope;
use vt100::MouseProtocolMode;

use super::tab_drag::TabDrag;
use super::{App, Focus};
#[cfg(test)]
use crate::buffer::pos::DisplayCol;
use crate::buffer::pos::{self, ByteIdx};
use crate::column::{self, Cell};
use crate::command::Command;
use crate::field::TextField;
use crate::find::Field;
use crate::group::{Tab, is_terminal_group};
use crate::layout::{
    DividerId, GroupId, MIN_PANEL_HEIGHT, MIN_SIDE_WIDTH, MIN_TERMINAL_HEIGHT, MergeButton, PanelTab, ScrollTarget,
    SidePanel,
};
use crate::mouse_target::{
    Button, DragPoint, MouseAction, MouseTarget, OverlayPart, PointerKind, ReviewPart, SIDE_STEP, SideHit, Special,
    TermPoint, TextPoint, ViewPoint, WHEEL_LINES,
};
use crate::search_view::Input;
use crate::selection::{Selection, Selections};
use crate::tasks::{Run, RunId, mouse, select};
use crate::terminal::Pointer;
use crate::view::View;

/// A scroll surface the wheel's fraction belongs to: one entry per surface (`WheelFrac`). The
/// popups map their own targets (they take the wheel before `scroll_by` does).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum ScrollKey {
    Group(GroupId),
    Side,
    History,
    FileHistory,
    Panel,
    Palette,
    Keys,
    CheatSheet,
    Completion,
    CodeActions,
    Hover,
    TabBar(GroupId),
    /// A shell or task program's wheel: the lines not yet a whole notch (`terminal_mouse`).
    Terminal(RunId),
}

impl ScrollKey {
    /// The surface `target` scrolls; `None` for a target the wheel doesn't scroll.
    pub(super) fn of(target: &MouseTarget) -> Option<Self> {
        use MouseTarget as T;
        Some(match target {
            T::Editor(e) => Self::Group(e.group),
            T::StickyLine(g, _) => Self::Group(*g),
            T::ScrollBar(bar) => match bar.target {
                ScrollTarget::Group(g) | ScrollTarget::Columns(g) => Self::Group(g),
                ScrollTarget::Side(_) => Self::Side,
                ScrollTarget::Panel(_) => Self::Panel,
                ScrollTarget::History => Self::History,
                ScrollTarget::FileHistory => Self::FileHistory,
                ScrollTarget::CheatSheet => Self::CheatSheet,
                ScrollTarget::Keys => Self::Keys,
            },
            T::ExplorerRow(_) | T::SidePanel(_) => Self::Side,
            T::HistoryRow(_) | T::HistoryHeader => Self::History,
            T::FileHistoryRow(_) | T::FileHistoryHeader => Self::FileHistory,
            T::Tab(g, _) | T::TabClose(g, _) | T::TabArrow(g, _) | T::NewTab(g) | T::TabBar(g) => Self::TabBar(*g),
            T::Panel(_) | T::PanelTab(_) | T::PanelTabClose(_) | T::PanelBorder => Self::Panel,
            _ => return None,
        })
    }
}

/// A wheel's leftover fraction of a line per scroll surface (`App::wheel_frac`): a frontend
/// hands over its own fractional lines, the core adds them up and applies the whole rows and
/// columns, so a trackpad's small deltas add up. The terminal UI's wheel and the surfaces with
/// no sub-row offset use it (tab bars, a terminal program's notches, a hex tab with the
/// inspector below); a pixel frontend's views and lists keep their own (`scroll_frac_surface`,
/// `list_fracs`).
#[derive(Debug, Default)]
pub(super) struct WheelFrac {
    left: HashMap<ScrollKey, [f32; 2]>,
}

impl WheelFrac {
    /// Adds `dx` columns and `dy` rows to `key`'s fraction and takes the whole ones: `(columns,
    /// rows)`, negative up / left.
    pub(super) fn take(&mut self, key: ScrollKey, dx: f32, dy: f32) -> (isize, isize) {
        let f = self.left.entry(key).or_default();
        f[0] += dx;
        f[1] += dy;
        let cols = f[0].trunc();
        let rows = f[1].trunc();
        f[0] -= cols;
        f[1] -= rows;
        (cols as isize, rows as isize)
    }
}

/// A list a pixel frontend scrolls by fractions of a row (`App::list_frac`): the surfaces whose
/// row models keep a whole `top` and whose sub-row offset the core keeps here instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListSurface {
    /// The side panel's list (Explorer tree, Search results, Source Control, Tools).
    Side,
    History,
    FileHistory,
    /// The bottom panel's Problems or Locations list.
    Panel,
    Palette,
    CheatSheet,
    Keys,
    Completion,
}

impl ListSurface {
    fn key(self) -> ScrollKey {
        match self {
            Self::Side => ScrollKey::Side,
            Self::History => ScrollKey::History,
            Self::FileHistory => ScrollKey::FileHistory,
            Self::Panel => ScrollKey::Panel,
            Self::Palette => ScrollKey::Palette,
            Self::CheatSheet => ScrollKey::CheatSheet,
            Self::Keys => ScrollKey::Keys,
            Self::Completion => ScrollKey::Completion,
        }
    }
}

/// Each list's sub-row offset after a pixel wheel, with the top row it was stored at: it counts
/// only while the list's top is still that row (any command, key move, reveal or filter that
/// moved it drops the offset) and the list isn't at its last page.
#[derive(Debug, Default)]
pub(super) struct ListFracs {
    at: HashMap<ScrollKey, (f32, usize, Option<ScrollTarget>)>,
}

impl ListFracs {
    /// Drops every offset (a key or command: the lists snap back to whole rows).
    pub(super) fn clear(&mut self) {
        self.at.clear();
    }

    /// The offset of `key`'s list whose top is `top` of at most `max_top`, and which is the list
    /// `shown` (the side panel or bottom tab a shared surface currently shows).
    /// A stale entry (the top moved, another list is shown, or the last page) is dropped, so it
    /// can't come back to life if the top later returns to that row.
    fn get(&mut self, key: ScrollKey, shown: Option<ScrollTarget>, top: usize, max_top: usize) -> f32 {
        match self.at.get(&key) {
            Some(&(frac, at, ctx)) if at == top && top < max_top && ctx == shown => frac,
            Some(_) => {
                self.at.remove(&key);
                0.0
            }
            None => 0.0,
        }
    }
}

/// The (anchor, head) of a word-wise drag in an editor: the anchor word `anchor` stays selected
/// and the far end is the end (forwards) or start (backwards) of the word under `at`.
fn round_word_drag(rope: &Rope, anchor: (ByteIdx, ByteIdx), at: ByteIdx) -> (ByteIdx, ByteIdx) {
    if at < anchor.0 {
        (anchor.1, pos::word_range(rope, at).0)
    } else if at >= anchor.1 {
        (anchor.0, pos::word_range(rope, at).1.max(anchor.1))
    } else {
        anchor
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Drag {
    SideBorder,
    /// Resizing the bottom panel by its top border.
    PanelBorder,
    TerminalBorder,
    /// Resizing a split.
    Divider(DividerId),
    /// Extending a selection; the anchor range is kept for word/line drags.
    Text {
        anchor: (ByteIdx, ByteIdx),
        /// Set by a double-click: the pointer rounds out to whole words (`round_word_drag`).
        word: bool,
    },
    /// Alt+drag: extending the newest selection (the one Alt+Click added) from `anchor`.
    AddedText {
        anchor: ByteIdx,
    },
    /// Shift+Alt+drag: a box selection (its corners live in `view.column`).
    Column,
    /// A scroll bar's thumb, held by its cell `grab` (`app/scrollbar.rs`).
    ScrollBar {
        target: ScrollTarget,
        grab: u16,
    },
    /// An Explorer row being dragged onto a folder (`app/explorer_drag.rs`).
    Explorer(super::explorer_drag::ExplorerDrag),
    /// The Explorer view's Git History divider (its row sets the section's height).
    HistoryDivider,
    /// The "File History" section's divider.
    FileHistoryDivider,
    /// A Code Review panel section's divider (CONVERSATIONS or PENDING).
    ReviewDivider(crate::review::Pane),
    /// Selecting bytes in a group's hex tab (`app/hex.rs`).
    Hex(crate::layout::GroupId),
    /// Selecting text in a group's Markdown preview (`app/markdown.rs`).
    Markdown(crate::layout::GroupId),
    /// Selecting text in a group's diff tab (`app/diff_view.rs`).
    Diff(crate::layout::GroupId),
    /// Selecting text on a terminal screen (`tasks::select`): the run, the anchor cell
    /// (scroll-independent) and the area the screen is drawn in.
    Terminal {
        run: RunId,
        /// The seeded path run of a double-click (`word`), else the pressed cell twice.
        anchor: (select::Cell, select::Cell),
        /// A drag from a double-click rounds its head out to the run under the pointer.
        word: bool,
    },
    /// The touch layout's finger on a tab bar, a text / diff / hex / shell view or an Explorer
    /// row, not yet a tap, swipe or hold (`app/touch.rs`).
    Press {
        target: MouseTarget,
        gesture: jtui::touch::Press,
        /// When it becomes a hold (`Timer::TouchHold`).
        deadline: Instant,
        /// The press itself, replayed through the ordinary handling by a tap or a hold on a view
        /// or row.
        event: MouseAction,
    },
    /// A press reported to a terminal's program (`terminal_mouse`): its moves, other buttons and
    /// the release go to that program until the release, wherever the pointer goes (clamped into
    /// the screen's cells), so the program never misses the release (`drag_report`).
    Report {
        run: RunId,
    },
    /// Selecting text in one of the one-line inputs (`app/find.rs`, `app/workspace_search.rs`,
    /// `app/palette.rs`).
    Field(FieldTarget),
    /// Dragging a tab along a tab bar, or onto another group or editor (`app/tab_drag.rs`).
    Tab(TabDrag),
}

/// The terminal-screen cell a `TermPoint` names, as the mouse event `tasks::mouse::encode` takes
/// (the terminal protocol's own crossterm kind, built here at that boundary).
fn cell_event(tp: &TermPoint, a: &MouseAction) -> MouseEvent {
    MouseEvent {
        kind: a.kind.into(),
        column: tp.col,
        row: tp.row.min(tp.height.saturating_sub(1)),
        modifiers: a.modifiers,
    }
}

/// The area a `TermPoint`'s cells are counted in, with its corner at 0, 0.
fn tp_area(tp: &TermPoint) -> Rect {
    Rect::new(0, 0, tp.width, tp.height)
}

/// The screen cell under `tp` (`select::screen_cell`) and its selection cell. The partly shown
/// row below a partly scrolled-back screen (`tp.row == tp.height`) is the next newer line: its
/// selection cell is one line down and it has no screen cell (`None`) in the viewport.
fn tp_cells(s: &vt100::Screen, tp: &TermPoint) -> (Option<(u16, u16)>, select::Cell) {
    let below = tp.row >= tp.height && s.scrollback() > 0;
    let (row, col) = select::screen_cell(s, tp_area(tp), tp.col, tp.row);
    let (line, col) = select::cell_at(row, col, s.scrollback());
    if below {
        (None, (line + 1, col))
    } else {
        (Some((row, col)), (line, col))
    }
}

/// Which text field a `Drag::Field` extends the selection of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldTarget {
    Find(Field),
    Search(Input),
    Palette,
}

/// The height of a bottom area whose top border is dragged to `row`, above `bottom`.
fn border_height(row: u16, bottom: u16, min: u16) -> u16 {
    bottom.saturating_sub(row).clamp(min, bottom.max(min))
}

impl App {
    /// The status bar's row: the screen's last (0 before the first draw).
    pub(super) fn status_row(&self) -> u16 {
        self.screen.1.saturating_sub(1)
    }

    /// `m` with its cell clamped to the last frame's screen. A terminal can report the pointer
    /// past the window's edge (in its padding, or dragged outside it): there it still means the
    /// edge's cell, so a press just past the right edge lands on the scroll bars in the last
    /// column.
    pub(super) fn clamp_to_screen(&self, mut m: MouseEvent) -> MouseEvent {
        let (right, bottom) = self.screen;
        if right > 0 && bottom > 0 {
            m.column = m.column.min(right - 1);
            m.row = m.row.min(bottom - 1);
        }
        m
    }

    /// A terminal mouse event: the `HitMap` resolved to what the pointer is over (`mouse_hit.rs`),
    /// then the shared handling (`route_mouse`).
    pub(super) fn handle_mouse(&mut self, m: MouseEvent) {
        if self.prompt.is_some() {
            // A prompt swallows the mouse; only its input has the I-beam.
            self.pointer = self.pointer_at(m.column, m.row);
            self.pointer_cell = Some((m.column, m.row));
            return;
        }
        let target = self.mouse_target(m.column, m.row, m.kind);
        let action = self.mouse_action(&m);
        let keeps_default = matches!(target, MouseTarget::CheatSheet(_) | MouseTarget::Keys(_));
        self.route_mouse(target, action, (m.column, m.row), false);
        if !keeps_default {
            self.pointer = self.pointer_at(m.column, m.row);
            self.pointer_cell = Some((m.column, m.row));
        }
    }

    /// An event the terminal frontend has resolved: a drag in progress takes its moves and
    /// release through `drag_move` / `drag_end` (the pointer resolved by `drag_point`), everything
    /// else through `mouse_on`. `at` is the event's cell: the terminal resolver keeps it (an action
    /// carries none) for the drag points, the touch hold and the menu anchors. `replay`: a touch
    /// press (tap or hold) replayed as the plain click, so it skips the touch branches that would
    /// record it again.
    pub(super) fn route_mouse(&mut self, target: MouseTarget, a: MouseAction, at: (u16, u16), replay: bool) {
        // Every event first, as the tab tooltip's rest sees them all (back / forward and a
        // drag's report included); idempotent, so `mouse_on_with` calling it again is harmless.
        if !replay {
            self.tab_tip_mouse(&a, &target);
        }
        // An open overlay (cheat sheet, Keyboard Shortcuts, palette) has every event first,
        // before the touch hold, a program's report or the back / forward buttons.
        let overlay = matches!(
            target,
            MouseTarget::CheatSheet(_) | MouseTarget::Keys(_) | MouseTarget::Palette(_)
        );
        if overlay {
            let point = self.drag_point(at.0, at.1);
            match a.kind {
                PointerKind::Move {
                    button: Some(Button::Left),
                } if self.drag.is_some() => self.drag_move(&target, point, a),
                PointerKind::Up(Button::Left) if self.drag.is_some() => self.drag_end(&target, point, a),
                _ => self.mouse_on_with(target, a, replay, Some(at)),
            }
            return;
        }
        let back_forward = matches!(
            a.kind,
            PointerKind::Down(Button::Back | Button::Forward)
                | PointerKind::Up(Button::Back | Button::Forward)
                | PointerKind::Move {
                    button: Some(Button::Back | Button::Forward)
                }
        );
        if back_forward {
            return self.mouse_on_with(target, a, replay, Some(at));
        }
        if !replay && let Some(hold) = self.touch_hold_event(&a, at) {
            // The release goes the ordinary way: it drops a lifted tab where it was (no move).
            self.route_mouse(target, a, at, true);
            self.right_click(&hold.target, hold.at);
            self.needs_redraw = true;
            return;
        }
        if matches!(self.drag, Some(Drag::Report { .. })) {
            let point = self.drag_point(at.0, at.1);
            if self.drag_report(&point, &a) {
                return;
            }
        }
        match a.kind {
            PointerKind::Move {
                button: Some(Button::Left),
            } if self.drag.is_some() => {
                let point = self.drag_point(at.0, at.1);
                self.drag_move(&target, point, a);
            }
            PointerKind::Up(Button::Left) if self.drag.is_some() => {
                let point = self.drag_point(at.0, at.1);
                self.drag_end(&target, point, a);
            }
            _ if replay => self.mouse_on_with(target, a, true, Some(at)),
            _ => self.mouse_on_with(target, a, false, Some(at)),
        }
    }

    /// A drag starts: what a press that arms one calls. The pointer's moves then arrive as
    /// `drag_move`, its release as `drag_end`.
    pub fn drag_start(&mut self, drag: Drag) {
        self.drag = Some(drag);
    }

    /// An event over `target`, no drag armed (a press, the wheel, a move; a drag's moves and
    /// release go to `drag_move` / `drag_end`). The press's count is the action's: a frontend
    /// that never sets one (count 0) clicks singly.
    pub fn mouse_on(&mut self, target: MouseTarget, action: MouseAction) {
        self.mouse_on_with(target, action, false, None)
    }

    /// The overlays that take every mouse event while open (cheat sheet, Keyboard Shortcuts,
    /// palette), before anything else sees it.
    fn overlay_mouse(&mut self, target: &MouseTarget, a: &MouseAction) -> bool {
        match target {
            MouseTarget::CheatSheet(part) => self.cheat_sheet_mouse(part, a),
            MouseTarget::Keys(part) => self.keyboard_shortcuts_mouse(part, a),
            MouseTarget::Palette(part) => self.palette_mouse(part, a),
            _ => return false,
        }
        true
    }

    /// A popup (context menu, code actions, completion, hover, peek) that takes the event.
    fn popup_mouse(&mut self, target: &MouseTarget, a: &MouseAction) -> bool {
        self.context_menu_mouse(a, target)
            || self.code_actions_mouse(a, target)
            || self.completion_mouse(a, target)
            || self.hover_mouse(a, target)
            || self.peek_mouse(a, target)
    }

    /// A pointer move with a drag in progress: `point` is what the drag needs from it
    /// (`drag_point` in the terminal frontend), `target` what it is over (a popup swallows it).
    pub fn drag_move(&mut self, target: &MouseTarget, point: DragPoint, a: MouseAction) {
        if self.overlay_drag(target, &point, false) {
            return;
        }
        self.tab_tip_mouse(&a, target);
        if self.popup_mouse(target, &a) {
            return;
        }
        match self.drag.clone() {
            Some(Drag::SideBorder) => match point {
                DragPoint::SideWidth(w) => self.ui.side_width = w.max(MIN_SIDE_WIDTH),
                // The GUI measures its border in pixels; its layout clamps them to the window.
                DragPoint::SideWidthPx(px) => self.ui.side_gui_width = Some(px.max(1)),
                _ => {}
            },
            // A border's top row follows the pointer; `layout::compute` keeps both minimums.
            Some(Drag::PanelBorder) => {
                if let DragPoint::PanelBorder { row, terminal_top } = point {
                    let bottom = terminal_top.unwrap_or(self.status_row());
                    self.ui.panel_height = border_height(row, bottom, MIN_PANEL_HEIGHT);
                }
            }
            Some(Drag::TerminalBorder) => {
                if let DragPoint::TerminalBorder { row, bottom } = point {
                    self.ui.terminal_height = border_height(row, bottom, MIN_TERMINAL_HEIGHT);
                }
            }
            Some(Drag::Divider(d)) => {
                if let DragPoint::Divider(ratio) = point {
                    let groups = if d.terminal {
                        &mut self.terminals
                    } else {
                        &mut self.groups
                    };
                    groups.tree.set_ratio(&d, ratio);
                }
            }
            Some(Drag::Text { anchor, word }) => {
                if let DragPoint::Text(Some(tp)) = point
                    && let Some((buf, view)) = self.active_mut()
                {
                    let at = tp.at;
                    // The buffer may have changed since the press (a background edit, a reload).
                    let fit = |p: ByteIdx| ByteIdx(buf.rope.floor_char_boundary(p.0.min(buf.rope.len())));
                    let anchor = (fit(anchor.0), fit(anchor.1));
                    // Dragging back past the anchor keeps the whole anchor word/line selected;
                    // after a double-click the pointer rounds out to whole words.
                    let (a, h) = if word {
                        round_word_drag(&buf.rope, anchor, at)
                    } else if at < anchor.0 {
                        (anchor.1, at)
                    } else {
                        (anchor.0, at.max(anchor.1))
                    };
                    view.selections = Selections::single(Selection::new(a, h));
                    view.reveal_cursor = true;
                }
            }
            Some(Drag::AddedText { anchor }) => {
                if let DragPoint::Text(Some(tp)) = point
                    && let Some((buf, view)) = self.active_mut()
                {
                    let at = tp.at;
                    let anchor = ByteIdx(buf.rope.floor_char_boundary(anchor.0.min(buf.rope.len())));
                    let mut list = view.selections.as_slice().to_vec();
                    let newest = view.selections.newest_index();
                    list[newest] = Selection::new(anchor, at);
                    view.selections = Selections::with_newest(list, view.selections.primary_index(), newest);
                    view.reveal_pos = Some(at);
                }
            }
            Some(Drag::Column) => {
                if let DragPoint::Text(Some(tp)) = point {
                    self.column_select_to((tp.line, tp.col));
                }
            }
            Some(Drag::Field(target)) => {
                if let DragPoint::Field(at) = point
                    && let Some(field) = self.field_mut(target)
                {
                    field.drag_to(at);
                }
            }
            Some(Drag::ScrollBar { target, grab }) => self.scrollbar_drag(target, &point, grab),
            Some(Drag::Tab(_)) => self.tab_drag_to(&point),
            Some(Drag::Press { .. }) => self.press_moved(&point),
            Some(Drag::Explorer(_)) => self.explorer_drag_to(&point),
            Some(Drag::Hex(g)) => self.hex_drag(g, &point),
            Some(Drag::Markdown(g)) => self.markdown_drag(g, &point),
            Some(Drag::Diff(g)) => self.diff_drag(g, &point),
            Some(Drag::Terminal { .. }) => self.terminal_drag(&point),
            // Taken by `drag_report` before this.
            Some(Drag::Report { .. }) => {}
            Some(Drag::FileHistoryDivider) => self.drag_side_section(0, &point),
            Some(Drag::HistoryDivider) if self.ui.side_panel == SidePanel::SourceControl => {
                self.drag_scm_section(&point)
            }
            Some(Drag::HistoryDivider) => self.drag_side_section(1, &point),
            Some(Drag::ReviewDivider(pane)) => self.drag_review_divider(pane, &point),
            None => {}
        }
    }

    /// The release of a drag in progress, `point` where it is as `drag_move`'s.
    pub fn drag_end(&mut self, target: &MouseTarget, point: DragPoint, a: MouseAction) {
        if self.overlay_drag(target, &point, true) {
            return;
        }
        self.tab_tip_mouse(&a, target);
        if self.popup_mouse(target, &a) {
            return;
        }
        // A press released without a drag selected no cell: nothing stays to copy.
        if let Some(Drag::Terminal { run, .. }) = self.drag.clone()
            && let Some(run) = self.terminal_run_by_id(run)
        {
            run.set_dragging(false);
            if run.selection().is_some_and(|s| s.anchor == s.head) {
                run.clear_selection();
            }
        }
        if matches!(self.drag, Some(Drag::Press { .. })) {
            self.press_released(&point);
        }
        if matches!(self.drag, Some(Drag::Tab(_))) {
            self.finish_tab_drag(&point);
        }
        if matches!(self.drag, Some(Drag::Explorer(_))) {
            self.finish_explorer_drag(&point);
        }
        self.drag = None;
        // No moves arrive during a drag: the thumb released away from the pointer
        // mustn't keep the hover colour from before the press.
        self.scrollbar_hover(target);
    }

    /// An overlay's drag (its scroll bar's thumb, the palette's input selection).
    fn overlay_drag(&mut self, target: &MouseTarget, point: &DragPoint, end: bool) -> bool {
        match target {
            MouseTarget::CheatSheet(part) | MouseTarget::Keys(part) => {
                self.pointer = Pointer::Default;
                if end {
                    self.drag = None;
                } else if let Some(Drag::ScrollBar { target, grab }) = self.drag {
                    self.scrollbar_drag(target, point, grab);
                }
                let over = match part {
                    OverlayPart::Bar(b) => MouseTarget::ScrollBar(*b),
                    _ => MouseTarget::Nothing,
                };
                self.scrollbar_hover(&over);
                true
            }
            MouseTarget::Palette(_) => {
                if end {
                    if matches!(self.drag, Some(Drag::Field(FieldTarget::Palette))) {
                        self.drag = None;
                    }
                } else if matches!(self.drag, Some(Drag::Field(FieldTarget::Palette)))
                    && let DragPoint::Field(at) = point
                    && let Some(p) = self.palette.as_mut()
                {
                    p.field.drag_to(*at);
                }
                true
            }
            _ => false,
        }
    }

    /// An event while a `Drag::Report` holds the mouse: to its program, the pointer clamped into
    /// its area; the release ends it. A press outside the area means the release was lost (the
    /// drag is stale): it ends and the press is handled as usual (false). True when taken.
    pub fn drag_report(&mut self, point: &DragPoint, a: &MouseAction) -> bool {
        let Some(Drag::Report { run }) = self.drag.clone() else {
            return false;
        };
        let DragPoint::Terminal(tp) = point else {
            self.drag = None;
            return false;
        };
        if matches!(a.kind, PointerKind::Down(_)) && !tp.inside {
            self.drag = None;
            return false;
        }
        if matches!(a.kind, PointerKind::Up(_)) {
            self.drag = None;
        }
        // A wheel's lines become one xterm wheel event per notch, as in `terminal_mouse`.
        if let PointerKind::Wheel { y, .. } = a.kind
            && y != 0.0
        {
            let (_, rows) = self
                .wheel_frac
                .take(ScrollKey::Terminal(run), 0.0, y / self.wheel_notch());
            if rows != 0
                && let Some(program) = self.terminal_run_by_id(run)
                && program.status().is_running()
            {
                let bytes = {
                    let screen = program.screen();
                    let s = screen.screen();
                    mouse::encode(&cell_event(tp, a), s.mouse_protocol_mode(), s.mouse_protocol_encoding())
                };
                if let Some(bytes) = bytes {
                    for _ in 0..rows.unsigned_abs() {
                        program.write_mouse(bytes.clone(), false);
                    }
                }
            }
            return true;
        }
        if let Some(run) = self.terminal_run_by_id(run)
            && run.status().is_running()
        {
            let bytes = {
                let screen = run.screen();
                let s = screen.screen();
                mouse::encode(&cell_event(tp, a), s.mouse_protocol_mode(), s.mouse_protocol_encoding())
            };
            if let Some(bytes) = bytes {
                run.write_mouse(bytes, matches!(a.kind, PointerKind::Move { .. }));
            }
        }
        true
    }

    /// The run a mouse event over a shell or task tab goes to, and the pointer's cell on its screen.
    pub(super) fn terminal_run_for(&self, t: &MouseTarget) -> Option<(&Run, TermPoint)> {
        match t {
            MouseTarget::Editor(e) => match &e.view {
                ViewPoint::Terminal(tp) => Some((&self.any_group(e.group)?.active_shell()?.run, *tp)),
                _ => None,
            },
            MouseTarget::Panel(p) => match (self.ui.panel_tab, p.term) {
                (PanelTab::Task(id), Some(tp)) => Some((self.tasks.get(id)?, tp)),
                _ => None,
            },
            _ => None,
        }
    }

    /// A left press on a shell or task tab focuses it.
    fn focus_terminal_target(&mut self, t: &MouseTarget) {
        match t {
            MouseTarget::Editor(e) => self.focus_group(e.group),
            MouseTarget::Panel(_) => {
                if let PanelTab::Task(id) = self.ui.panel_tab {
                    self.focus_panel(PanelTab::Task(id));
                }
            }
            _ => {}
        }
    }

    /// A mouse event over a shell or task tab whose program reports the mouse: to its terminal as
    /// xterm sends it (`tasks::mouse`), its cells counted from the area; a left click also focuses
    /// what it lands on. Nothing while the program hasn't asked for the mouse or has ended, or
    /// the view is scrolled back (the wheel scrolls the scrollback then). True when the program
    /// has the event, so jed's click / wheel handling stays out of it.
    pub(super) fn terminal_mouse(&mut self, target: &MouseTarget, a: &MouseAction) -> bool {
        // A drag jed started elsewhere (text, a scroll bar, a tab, a border) keeps its moves
        // and release.
        if self.drag.is_some() {
            return false;
        }
        // The wheel over a program gets whole notches: its lines accumulate in the core's
        // fraction, so a trackpad's small deltas add up. A full-screen program without mouse
        // reporting (less, man) gets a cursor key per line; an xterm mouse report one wheel
        // event per notch (`wheel_notch` lines).
        if let PointerKind::Wheel { y, .. } = a.kind
            && y != 0.0
        {
            let Some((run, tp)) = self.terminal_run_for(target) else {
                return false;
            };
            if !run.status().is_running() {
                return false;
            }
            let id = run.id;
            let cursor = run.alternate_scroll();
            let reporting = {
                let screen = run.screen();
                let s = screen.screen();
                s.mouse_protocol_mode() != MouseProtocolMode::None && s.scrollback() == 0
            };
            if cursor.is_none() && !reporting {
                return false;
            }
            let (_, rows) = if cursor.is_some() {
                self.wheel_frac.take(ScrollKey::Terminal(id), 0.0, y)
            } else {
                self.wheel_frac
                    .take(ScrollKey::Terminal(id), 0.0, y / self.wheel_notch())
            };
            let Some(run) = self.terminal_run_by_id(id) else {
                return true;
            };
            if let Some(app_cursor) = cursor {
                if rows != 0
                    && let Some(bytes) = mouse::alternate_scroll(a.kind.into(), app_cursor, rows.unsigned_abs())
                {
                    run.write(&bytes);
                }
            } else if rows != 0 {
                let bytes = {
                    let screen = run.screen();
                    let s = screen.screen();
                    mouse::encode(
                        &cell_event(&tp, a),
                        s.mouse_protocol_mode(),
                        s.mouse_protocol_encoding(),
                    )
                };
                if let Some(bytes) = bytes {
                    // One xterm wheel event per whole notch.
                    for _ in 0..rows.unsigned_abs() {
                        run.write_mouse(bytes.clone(), false);
                    }
                }
            }
            return true;
        }
        let Some((run, tp)) = self.terminal_run_for(target) else {
            return false;
        };
        if !run.status().is_running() {
            return false;
        }
        let bytes = {
            let screen = run.screen();
            let s = screen.screen();
            if s.mouse_protocol_mode() == MouseProtocolMode::None || s.scrollback() != 0 {
                return false;
            }
            // 0-based cells in the run's screen (`encode` makes them the protocol's 1-based
            // ones), the pointer clamped into the area.
            mouse::encode(
                &cell_event(&tp, a),
                s.mouse_protocol_mode(),
                s.mouse_protocol_encoding(),
            )
        };
        if let Some(bytes) = bytes {
            let motion = matches!(a.kind, PointerKind::Move { .. });
            run.write_mouse(bytes, motion);
        }
        let id = run.id;
        if matches!(a.kind, PointerKind::Down(_)) {
            self.drag_start(Drag::Report { run: id });
        }
        if a.kind == PointerKind::Down(Button::Left) {
            self.focus_terminal_target(target);
        }
        true
    }

    /// A left press over a shell or task tab whose program hasn't asked for the mouse (so
    /// `terminal_mouse` let it through): it seeds a selection (a drag extends it, `terminal_drag`,
    /// and a click without a drag clears it). The cells are the screen's visible-viewport cells,
    /// the space `tasks::select` copies from. False for other events (the wheel scrolls the
    /// scrollback), and while a program reports the mouse it keeps every event.
    fn terminal_select(&mut self, target: &MouseTarget, a: &MouseAction) -> bool {
        if a.kind != PointerKind::Down(Button::Left) {
            return false;
        }
        let reports = match self.terminal_run_for(target) {
            None => return false,
            Some((run, _)) => run.screen().screen().mouse_protocol_mode() != MouseProtocolMode::None,
        };
        if reports {
            return false;
        }
        let count = a.click_count;
        let Some((run, tp)) = self.terminal_run_for(target) else {
            return false;
        };
        let id = run.id;
        let (cell, seed) = {
            let screen = run.screen();
            let s = screen.screen();
            if s.mouse_protocol_mode() != MouseProtocolMode::None {
                return false;
            }
            let (on_screen, cell) = tp_cells(s, &tp);
            // A double-click selects the path-like run under the pointer (none on a
            // non-path cell: the empty selection a click makes).
            let seed = match on_screen {
                Some(at) if count == 2 => select::path_run(s, at),
                _ => None,
            };
            // A press is an empty selection until the pointer moves, so a click clears it.
            // Set while the screen is held, so no output lands between the cell and the drag.
            let (anchor, head) = seed.unwrap_or((cell, cell));
            run.set_dragging(true);
            run.set_selection(select::Selection { anchor, head });
            (cell, seed)
        };
        let (anchor, head) = seed.unwrap_or((cell, cell));
        self.focus_terminal_target(target);
        self.drag_start(Drag::Terminal {
            run: id,
            anchor: (anchor, head),
            word: seed.is_some(),
        });
        true
    }

    /// The pointer moved with a terminal selection started: extends it.
    fn terminal_drag(&mut self, point: &DragPoint) {
        let Some(Drag::Terminal { run, anchor, word }) = self.drag.clone() else {
            return;
        };
        let DragPoint::Terminal(tp) = point else { return };
        let Some(run) = self.terminal_run_by_id(run) else {
            return;
        };
        // The screen is held from taking the lines output scrolled to setting the selection,
        // so no chunk's shift of the anchor is lost in between.
        let screen = run.screen();
        // The selection was dropped meanwhile (a resize, Clear, output that changed its
        // text): our copy of the anchor is stale (possibly past the new width), so the drag
        // ends instead of rebuilding a selection from it.
        if run.selection().is_none() {
            drop(screen);
            run.set_dragging(false);
            self.drag = None;
            return;
        }
        // Output scrolled meanwhile: the anchor followed its text, so must our copy.
        let moved = run.take_drag_lines() as isize;
        let anchor = (
            select::shift_drag_cell(anchor.0, moved),
            select::shift_drag_cell(anchor.1, moved),
        );
        let s = screen.screen();
        let (on_screen, head) = tp_cells(s, tp);
        let word_run = on_screen.filter(|_| word).and_then(|at| select::path_run(s, at));
        let (start, head) = if word {
            select::round_run_drag(anchor, head, word_run)
        } else {
            (anchor.0, head)
        };
        run.set_selection(select::Selection { anchor: start, head });
        drop(screen);
        if moved != 0
            && let Some(Drag::Terminal { anchor: stored, .. }) = &mut self.drag
        {
            *stored = anchor;
        }
    }

    /// The pointer's shape over a terminal screen: the shape its program asked for (OSC 22) while
    /// it runs and the view is live, else the terminal's own (the default).
    pub(super) fn terminal_pointer(run: &Run) -> Pointer {
        let live = run.screen().screen().scrollback() == 0;
        match run.pointer() {
            Some(name) if live && run.status().is_running() => Pointer::Named(name),
            _ => Pointer::Default,
        }
    }

    pub(super) fn terminal_run_by_id(&self, id: RunId) -> Option<&Run> {
        self.tasks
            .get(id)
            .or_else(|| self.shell_tabs().find(|s| s.run.id == id).map(|s| &s.run))
    }

    /// `replay`: a touch press (tap or hold) replayed as the plain click, so it skips the touch
    /// branch that would record it again. `at` is the pointer's cell when the frontend kept one
    /// (the terminal resolver's touch presses and the menu anchor): a pixel frontend places its
    /// own menus and passes `None`.
    pub(super) fn mouse_on_with(&mut self, target: MouseTarget, a: MouseAction, replay: bool, at: Option<(u16, u16)>) {
        // A left press with no count (a frontend that doesn't count clicks) is one click:
        // 0 means "not counted", never "no click".
        let a = if a.kind == PointerKind::Down(Button::Left) && a.click_count == 0 {
            MouseAction { click_count: 1, ..a }
        } else {
            a
        };
        if self.overlay_mouse(&target, &a) {
            return;
        }
        // The mouse's back / forward buttons navigate wherever the pointer is, and over a terminal
        // or a popup too, so they are handled before anything looks at the target. A drag while one
        // is held and its release are consumed here too: the button is jed's, so a terminal
        // program must never see it.
        match a.kind {
            PointerKind::Down(Button::Back) => {
                self.execute(Command::NavBack);
                return;
            }
            PointerKind::Down(Button::Forward) => {
                self.execute(Command::NavForward);
                return;
            }
            PointerKind::Move {
                button: Some(Button::Back | Button::Forward),
            }
            | PointerKind::Up(Button::Back | Button::Forward) => return,
            _ => {}
        }
        if !replay {
            self.tab_tip_mouse(&a, &target);
        }
        if self.popup_mouse(&target, &a) {
            return;
        }
        let target = match target {
            MouseTarget::Find { part, under } => {
                if self.find_mouse(&part, &a) {
                    return;
                }
                *under
            }
            t => t,
        };
        if !replay && self.touch_dismiss_side(&a) {
            return;
        }
        let left_down = a.kind == PointerKind::Down(Button::Left);
        if !replay && self.touch() && left_down && Self::is_view_hit(&target) {
            // A finger on a view or an Explorer row: a swipe, a tap or a hold, decided as it goes.
            self.drag = None;
            if self.inline_rename.is_some() {
                self.commit_inline_rename();
            }
            self.touch_press(target, a, at.unwrap_or((0, 0)));
            return;
        }
        if self.diff_mouse(&target, &a) || self.hex_mouse(&target, &a) || self.markdown_mouse(&target, &a) {
            return;
        }
        if self.drag.is_none() && self.terminal_link_click(&target, &a) {
            return;
        }
        if self.terminal_mouse(&target, &a) {
            return;
        }
        if self.terminal_select(&target, &a) {
            return;
        }
        // The wheel scrolls the surface under the pointer by its fractional columns / rows.
        // Shift + the vertical wheel scrolls a text tab sideways (VS Code); every list keeps
        // scrolling vertically.
        if let PointerKind::Wheel { x, y, .. } = a.kind {
            let sideways =
                x == 0.0 && a.shift() && matches!(target, MouseTarget::Editor(_) | MouseTarget::StickyLine(..));
            let (dx, dy) = if sideways { (self.shift_columns(y), 0.0) } else { (x, y) };
            self.scroll_by(&target, dx, dy);
            return;
        }
        match a.kind {
            PointerKind::Down(Button::Left) => {
                // A press while a drag is already armed means the previous drag's release never
                // arrived (the button went up outside the terminal, or a popup swallowed it): that
                // drag is stale, and the marker / shade it left must go. `left_click` re-arms a
                // fresh drag where the press starts one.
                self.drag = None;
                if self.inline_rename.is_some() {
                    self.commit_inline_rename();
                }
                if !replay && self.touch() && Self::is_bar_hit(&target) {
                    // A finger on a tab bar: a swipe, a tap or a hold, decided as it goes.
                    self.touch_press(target, a, at.unwrap_or((0, 0)));
                    return;
                }
                let count = a.click_count;
                self.left_click(&target, &a, count);
            }
            PointerKind::Down(Button::Middle) => match target {
                MouseTarget::Tab(g, i) | MouseTarget::TabClose(g, i) => self.close_tab(g, i),
                MouseTarget::PanelTab(PanelTab::Task(id)) | MouseTarget::PanelTabClose(id) => self.close_task(id),
                _ => {}
            },
            // A pixel frontend places its own menus; the terminal's opens at the pressed cell.
            PointerKind::Down(Button::Right) => self.right_click(&target, at.unwrap_or((0, 0))),
            // The drag's moves and release arrive through `drag_move` / `drag_end` while one is
            // armed; without one a release only clears what a lost press left.
            PointerKind::Up(Button::Left) => {
                self.drag = None;
                self.scrollbar_hover(&target);
            }
            PointerKind::Move { button: None } => {
                self.scm_hover(&target);
                self.search_hover(&target);
                self.scrollbar_hover(&target);
            }
            _ => {}
        }
    }

    /// The list surface and bar target a pixel wheel over `target` scrolls by fractions: the
    /// side panel's list (not the Code Review panel's regions), a history section, the bottom
    /// panel's Problems or Locations.
    fn list_surface(&self, target: &MouseTarget) -> Option<(ListSurface, ScrollTarget)> {
        use MouseTarget as T;
        let side = |p: SidePanel| (p != SidePanel::Review).then_some((ListSurface::Side, ScrollTarget::Side(p)));
        let panel = |t: PanelTab| match t {
            PanelTab::Task(_) => None,
            t => Some((ListSurface::Panel, ScrollTarget::Panel(t))),
        };
        match target {
            T::HistoryRow(_) | T::HistoryHeader => Some((ListSurface::History, ScrollTarget::History)),
            T::FileHistoryRow(_) | T::FileHistoryHeader => Some((ListSurface::FileHistory, ScrollTarget::FileHistory)),
            T::ExplorerRow(_) | T::SidePanel(_) => side(self.ui.side_panel),
            T::Panel(_) | T::PanelTab(_) | T::PanelTabClose(_) | T::PanelBorder => panel(self.ui.panel_tab),
            T::ScrollBar(bar) => match bar.target {
                ScrollTarget::Side(p) => side(p),
                ScrollTarget::Panel(t) => panel(t),
                ScrollTarget::History => Some((ListSurface::History, ScrollTarget::History)),
                ScrollTarget::FileHistory => Some((ListSurface::FileHistory, ScrollTarget::FileHistory)),
                _ => None,
            },
            _ => None,
        }
    }

    /// Where `surface`'s list is: its top row and the last top (`None` when it isn't shown).
    fn list_extent(&mut self, surface: ListSurface) -> Option<(usize, usize)> {
        let target = match surface {
            ListSurface::Side => ScrollTarget::Side(self.ui.side_panel),
            ListSurface::History => ScrollTarget::History,
            ListSurface::FileHistory => ScrollTarget::FileHistory,
            ListSurface::Panel => ScrollTarget::Panel(self.ui.panel_tab),
            ListSurface::CheatSheet => ScrollTarget::CheatSheet,
            ListSurface::Keys => ScrollTarget::Keys,
            ListSurface::Palette => return self.palette.as_ref().map(|p| p.scroll_extent()),
            ListSurface::Completion => return self.completion.popup.as_ref().map(|p| p.scroll_extent()),
        };
        if matches!(
            target,
            ScrollTarget::Side(SidePanel::Review) | ScrollTarget::Panel(PanelTab::Task(_))
        ) {
            return None;
        }
        self.with_scrollable(target, |s| {
            let s = s.scroll();
            (s.top.min(s.max_top), s.max_top)
        })
    }

    /// The rows a frontend's wheel notch is: the `mouse_wheel_scroll_lines` setting in a pixel
    /// frontend (its wheel handlers read it), else the terminal's `WHEEL_LINES`.
    pub(super) fn wheel_notch(&self) -> f32 {
        if self.gui {
            self.settings.mouse_wheel_scroll_lines.max(1) as f32
        } else {
            WHEEL_LINES as f32
        }
    }

    /// A Shift + vertical wheel's columns: a vertical notch's rows (`wheel_notch`) are a
    /// sideways step of `SIDE_STEP` columns (VS Code), scaled for a fractional wheel so the
    /// proportion holds. The multiply comes first so a whole notch is exact.
    pub(super) fn shift_columns(&self, y: f32) -> f32 {
        y * SIDE_STEP as f32 / self.wheel_notch()
    }

    /// Which list a shared surface shows (the side panel, the bottom tab): a stored offset
    /// belongs to one of them.
    fn list_shown(&self, surface: ListSurface) -> Option<ScrollTarget> {
        match surface {
            ListSurface::Side | ListSurface::History => Some(ScrollTarget::Side(self.ui.side_panel)),
            ListSurface::Panel => Some(ScrollTarget::Panel(self.ui.panel_tab)),
            _ => None,
        }
    }

    /// The fraction of a row `surface`'s first row is scrolled up by a pixel wheel (`0` in the
    /// terminal UI, after any move of the list's top, and on its last page): a pixel frontend
    /// draws the rows that far up, with one more row below.
    pub fn list_frac(&mut self, surface: ListSurface) -> f32 {
        if !self.gui {
            return 0.0;
        }
        match self.list_extent(surface) {
            Some((top, max)) => self.list_fracs.get(surface.key(), self.list_shown(surface), top, max),
            None => {
                self.list_fracs.at.remove(&surface.key());
                0.0
            }
        }
    }

    /// A wheel of `dy` lines over `surface`'s list: the whole rows to scroll by (the list's own
    /// `scroll_by` applies them, keeping its clamping), with the rest kept as `list_frac`. Without
    /// a pixel frontend, or for a list that isn't shown, the whole rows of `WheelFrac`.
    pub(super) fn list_wheel(&mut self, surface: ListSurface, dy: f32) -> isize {
        let key = surface.key();
        let extent = if self.gui && dy != 0.0 {
            self.list_extent(surface)
        } else {
            None
        };
        let Some((top, max)) = extent else {
            self.list_fracs.at.remove(&key);
            return self.wheel_frac.take(key, 0.0, dy).1;
        };
        let shown = self.list_shown(surface);
        let frac = self.list_fracs.get(key, shown, top, max);
        let (new, frac) = jtui::scrollbar::carry_frac(top, frac, dy, max);
        self.list_fracs.at.insert(key, (frac, new, shown));
        new as isize - top as isize
    }

    /// Scrolls the surface under `target` by `dx` columns and `dy` rows in fractional lines. The
    /// whole rows go through the whole-row dispatcher [`Self::wheel`]; a group's whole columns
    /// to `scroll_group_columns`; the fraction waits for the next event (`WheelFrac`). A pixel
    /// frontend hands over lines (it divides by its line height).
    pub(super) fn scroll_by(&mut self, target: &MouseTarget, dx: f32, dy: f32) {
        let Some(key) = ScrollKey::of(target) else {
            return;
        };
        // A pixel frontend scrolls a text editor, a diff, a hex tab and a shell's or task's
        // scrollback by exactly the fractional rows (each view's own `top_frac`); the rest keeps
        // whole rows and carries the fraction (`WheelFrac`).
        let dy = if self.gui && dy != 0.0 && self.scroll_frac_surface(target, dy) {
            0.0
        } else {
            dy
        };
        if self.gui
            && dy != 0.0
            && let Some((surface, _)) = self.list_surface(target)
        {
            let rows = self.list_wheel(surface, dy);
            if rows != 0 {
                self.wheel(target, rows);
            }
            return;
        }
        let (cols, rows) = self.wheel_frac.take(key, dx, dy);
        if cols != 0 {
            match target {
                MouseTarget::Editor(e) => self.scroll_group_columns(e.group, cols),
                MouseTarget::StickyLine(g, _) => self.scroll_group_columns(*g, cols),
                // Both of a group's bars scroll the tab underneath, so a sideways wheel over
                // either scrolls its columns, as over the editor.
                MouseTarget::ScrollBar(bar) => match bar.target {
                    ScrollTarget::Group(g) | ScrollTarget::Columns(g) => self.scroll_group_columns(g, cols),
                    _ => {}
                },
                _ => {}
            }
        }
        if rows != 0 {
            self.wheel(target, rows);
        }
    }

    /// Scrolls the surface under `target` that keeps a sub-row offset by `dy` fractional rows
    /// (negative up): a text editor, diff or hex tab (the editor area or either of its bars), a
    /// shell tab's or the shown task's scrollback; whether `target` is one.
    fn scroll_frac_surface(&mut self, target: &MouseTarget, dy: f32) -> bool {
        if matches!(
            target,
            MouseTarget::Panel(_) | MouseTarget::PanelTab(_) | MouseTarget::PanelTabClose(_) | MouseTarget::PanelBorder
        ) || matches!(target, MouseTarget::ScrollBar(bar) if matches!(bar.target, ScrollTarget::Panel(PanelTab::Task(_))))
        {
            return match self.shown_task().and_then(|id| self.tasks.get(id)) {
                Some(run) if matches!(self.ui.panel_tab, PanelTab::Task(_)) => {
                    run.scroll_by_frac(dy);
                    true
                }
                _ => false,
            };
        }
        let group = match target {
            MouseTarget::Editor(e) => e.group,
            MouseTarget::StickyLine(g, _) => *g,
            MouseTarget::ScrollBar(bar) => match bar.target {
                ScrollTarget::Group(g) | ScrollTarget::Columns(g) => g,
                _ => return false,
            },
            _ => return false,
        };
        if let Some(shell) = self.any_group(group).and_then(|g| g.active_shell()) {
            shell.run.scroll_by_frac(dy);
            return true;
        }
        let groups = if is_terminal_group(group) {
            &mut self.terminals
        } else {
            &mut self.groups
        };
        let Some(g) = groups.get_mut(group) else {
            return false;
        };
        if let Some(d) = g.active_diff_mut() {
            d.scroll_by_frac(dy);
            return true;
        }
        if let Some(i) = g.active_image_mut() {
            // A row is two screen pixels (half blocks).
            i.pan_by(0.0, dy * 2.0);
            return true;
        }
        if let Some(h) = g.active_hex_mut() {
            if h.whole_rows {
                h.scroll_by(self.wheel_frac.take(ScrollKey::Group(group), 0.0, dy).1);
            } else {
                h.scroll_by_frac(dy);
            }
            return true;
        }
        let Some(tab) = g.active_tab_mut() else {
            return false;
        };
        let Some(buf) = self.buffers.get(tab.buffer) else {
            return false;
        };
        tab.view.scroll_rows_frac(&buf.rope, dy);
        true
    }

    /// Scrolls group `group`'s active tab sideways by `cols` columns: a text tab's
    /// `View::scroll_columns`, a diff's / preview's own (a hex tab has none). Over the rows a
    /// diff or preview takes the wheel through its own handler first.
    fn scroll_group_columns(&mut self, group: GroupId, cols: isize) {
        let Some(g) = self.any_group_mut(group) else {
            return;
        };
        if let Some(tab) = g.active_tab_mut() {
            tab.view.scroll_columns(cols);
        } else if let Some(d) = g.active_diff_mut() {
            d.scroll_columns(cols);
        } else if let Some(m) = g.active_markdown_mut() {
            m.scroll_cols(cols);
        } else if let Some(i) = g.active_image_mut() {
            i.pan_by(cols as f32, 0.0);
        }
    }

    /// The wheel (`delta` rows, negative up) over `target`.
    fn wheel(&mut self, target: &MouseTarget, delta: isize) {
        use MouseTarget as T;
        match target {
            T::SidePanel(SideHit::Search(p)) => self.search_scroll(delta, p.as_ref().and_then(|p| p.list_row)),
            T::SidePanel(SideHit::Scm(_)) => self.scm_scroll(delta),
            T::SidePanel(SideHit::Review(p)) => self.review_scroll(delta, matches!(p, Some(ReviewPart::ConvList(_)))),
            T::SidePanel(SideHit::Tools(_)) => self.tools_scroll(delta),
            T::HistoryRow(_) | T::HistoryHeader => self.side_history().scroll_by(delta),
            T::FileHistoryRow(_) | T::FileHistoryHeader => self.file_history_view.scroll_by(delta),
            T::ExplorerRow(_) | T::SidePanel(_) => self.explorer.scroll_by(delta),
            // The wheel over the tab bar moves it a tab at a time (never focusing it).
            T::TabBar(g) | T::Tab(g, _) | T::TabClose(g, _) => {
                if let Some(group) = self.any_group_mut(*g) {
                    group.scroll_tabs(delta.signum());
                }
            }
            T::Panel(_) | T::PanelTab(_) | T::PanelTabClose(_) | T::PanelBorder => match self.ui.panel_tab {
                PanelTab::Problems => self.problems_scroll(delta),
                PanelTab::Locations => self.locations_scroll(delta),
                PanelTab::Task(_) => self.task_scroll(delta),
            },
            // Scrolls the group under the mouse, without focusing it (a shell tab
            // scrolls its scrollback). The wheel over one of its bars does the same.
            T::Editor(e) => self.wheel_group(e.group, delta),
            T::StickyLine(g, _) => self.wheel_group(*g, delta),
            T::ScrollBar(bar) => match bar.target {
                ScrollTarget::Group(g) | ScrollTarget::Columns(g) => self.wheel_group(g, delta),
                ScrollTarget::Side(SidePanel::Explorer) => self.explorer.scroll_by(delta),
                ScrollTarget::Side(SidePanel::Search) => self.search_scroll(delta, None),
                ScrollTarget::Side(SidePanel::SourceControl) => self.scm_scroll(delta),
                ScrollTarget::Side(SidePanel::Review) => self.review_scroll(delta, false),
                ScrollTarget::Side(SidePanel::Tools) => self.tools_scroll(delta),
                ScrollTarget::Panel(PanelTab::Problems) => self.problems_scroll(delta),
                ScrollTarget::Panel(PanelTab::Locations) => self.locations_scroll(delta),
                ScrollTarget::Panel(PanelTab::Task(_)) => self.task_scroll(delta),
                ScrollTarget::History => self.side_history().scroll_by(delta),
                ScrollTarget::FileHistory => self.file_history_view.scroll_by(delta),
                ScrollTarget::CheatSheet | ScrollTarget::Keys => {}
            },
            _ => {}
        }
    }

    /// The wheel over group `group` (`delta` rows, negative up): a shell tab scrolls its
    /// scrollback, a text tab its lines, a diff its rows, a hex tab its byte rows, a preview its
    /// blocks. (Over a bar this replaces the views' own wheel handling, which only sees their
    /// cells.)
    fn wheel_group(&mut self, group: crate::layout::GroupId, delta: isize) {
        if let Some(shell) = self.any_group(group).and_then(|g| g.active_shell()) {
            shell.run.scroll(delta);
            return;
        }
        let groups = if is_terminal_group(group) {
            &mut self.terminals
        } else {
            &mut self.groups
        };
        let Some(group) = groups.get_mut(group) else {
            return;
        };
        if let Some(tab) = group.active_tab_mut() {
            if let Some(buf) = self.buffers.get(tab.buffer) {
                tab.view.mark_pointer_scroll();
                tab.view.scroll_lines(&buf.rope, delta);
            }
        } else if let Some(d) = group.active_diff_mut() {
            d.scroll_by(delta);
        } else if let Some(i) = group.active_image_mut() {
            i.pan_by(0.0, delta as f32 * 2.0);
        } else if let Some(h) = group.active_hex_mut() {
            h.scroll_by(delta);
        } else if let Some(m) = group.active_markdown_mut() {
            m.scroll_by(delta);
        }
    }

    fn left_click(&mut self, target: &MouseTarget, a: &MouseAction, count: u8) {
        use MouseTarget as T;
        match target {
            T::Icon(panel) if !self.mode.allows_view(*panel) => {}
            T::Icon(panel) => {
                if self.ui.side_visible && self.ui.side_panel == *panel {
                    self.ui.side_visible = false;
                    self.ui.focus = Focus::Editor;
                } else {
                    self.focus_side(*panel);
                }
            }
            T::SideBorder => self.drag_start(Drag::SideBorder),
            T::ExplorerRow(index) if self.ui.side_panel == SidePanel::Explorer => {
                self.ui.focus = Focus::SidePanel;
                self.git_history.set_focused(false);
                self.file_history_view.set_focused(false);
                let rows = self.explorer.rows();
                let Some(entry) = rows.get(*index).map(|r| (r.entry.path.clone(), r.entry.is_dir)) else {
                    return;
                };
                drop(rows);
                self.explorer.selected = Some(entry.0.clone());
                self.explorer_drag_start(entry.0.clone());
                // Folders toggle on a single click; files open on a double click.
                // (A finger has no double click: in the touch layout a tap opens a file too.)
                let touch = self.touch();
                if entry.1 || count >= 2 || touch {
                    self.toggle_or_open(&entry.0, count >= 2 || touch);
                }
            }
            T::SidePanel(SideHit::Search(p)) => self.search_click(p.as_ref(), a, count),
            T::SidePanel(SideHit::Scm(p)) => self.scm_click(p.as_ref(), a, count),
            T::SidePanel(SideHit::Review(p)) => self.review_click(p.as_ref()),
            T::SidePanel(SideHit::Tools(row)) => self.tools_click(row.as_ref()),
            // The history's header toggles the collapse; a commit row selects it.
            T::FileHistoryHeader => {
                self.ui.focus = Focus::SidePanel;
                self.git_history.set_focused(false);
                self.file_history_view.set_focused(true);
                self.file_history_view.toggle_collapsed();
            }
            T::FileHistoryRow(row) => {
                self.ui.focus = Focus::SidePanel;
                self.git_history.set_focused(false);
                self.file_history_view.set_focused(true);
                self.file_history_view.select_row(*row);
                // A single click compares the entry (Enter's too).
                self.file_history_command(crate::command::FileHistoryCommand::Open);
            }
            T::FileHistoryDivider => self.drag_start(Drag::FileHistoryDivider),
            T::HistoryHeader => {
                self.ui.focus = Focus::SidePanel;
                self.file_history_view.set_focused(false);
                self.side_history().set_focused(true);
                self.side_history().toggle_collapsed();
            }
            T::HistoryRow(row) => {
                self.ui.focus = Focus::SidePanel;
                self.file_history_view.set_focused(false);
                let branch = self.ui.side_panel == SidePanel::SourceControl;
                self.side_history().set_focused(true);
                // The "Reading history…" row under the commits is no commit.
                if *row >= self.side_history().commits.len() {
                    return;
                }
                self.side_history().select_row(*row);
                // A single click opens the commit (Enter's too).
                if let Some(id) = self.side_history().selected().map(str::to_string) {
                    // The branch's commits have no file to highlight or open first.
                    let file = if branch { None } else { self.git_history_file() };
                    self.open_commit(&id, file);
                    self.side_opened();
                }
            }
            T::HistoryDivider => self.drag_start(Drag::HistoryDivider),
            T::ExplorerRow(_) | T::SidePanel(SideHit::Plain) => {
                self.ui.focus = Focus::SidePanel;
                if self.ui.side_panel == SidePanel::Explorer {
                    self.git_history.set_focused(false);
                    self.file_history_view.set_focused(false);
                }
            }
            T::Divider(d) => self.drag_start(Drag::Divider(d.clone())),
            T::Tab(g, i) => {
                let (g, i) = (*g, *i);
                self.focus_group(g);
                self.activate_tab(i);
                // A drag that never leaves the tab is just a click: it stays active.
                let drag = Drag::Tab(TabDrag {
                    from: g,
                    index: i,
                    tab: self.any_group(g).and_then(|group| group.tabs.get(i)).map(Tab::identity),
                    target: None,
                });
                self.drag_start(drag);
            }
            T::TabClose(g, i) => self.close_tab(*g, *i),
            T::TabBar(g) => self.focus_group(*g),
            T::NewTab(g) => self.new_tab_in(*g),
            T::TabArrow(g, forward) => {
                self.focus_group(*g);
                if let Some(group) = self.any_group_mut(*g) {
                    group.scroll_tabs(if *forward { 1 } else { -1 });
                }
            }
            T::Breadcrumbs(g, depth) => self.breadcrumb_click(*g, *depth),
            T::StickyLine(g, line) => self.sticky_click(*g, *line),
            T::Banner(g, action) => {
                self.focus_group(*g);
                if let Some(a) = action {
                    self.execute(a.command());
                }
            }
            T::Editor(e) if is_terminal_group(e.group) => self.focus_group(e.group),
            T::Editor(e) => {
                let plain = a.modifiers.is_empty();
                let tp = match &e.view {
                    ViewPoint::Text(tp) => *tp,
                    _ => None,
                };
                match &e.special {
                    Special::Bulb(group) if plain => return self.bulb_click(*group),
                    Special::Merge(button, start) if plain => return self.merge_click(e.group, *button, *start),
                    Special::BlameHash(id) if plain => return self.blame_hash_click(e.group, id),
                    _ => {}
                }
                if plain
                    && let Some(tp) = tp
                    && tp.marker_col
                    && tp.first_row
                    && !tp.past_end
                    && self.gutter_click(e.group, tp.line)
                {
                    return;
                }
                self.focus_group(e.group);
                self.editor_click(tp, a, count);
            }
            // Scrolls without focusing anything or moving a cursor or a list's selection.
            T::ScrollBar(bar) => self.scrollbar_click(bar),
            T::PanelBorder => self.drag_start(Drag::PanelBorder),
            T::TerminalBorder => self.drag_start(Drag::TerminalBorder),
            T::PanelTab(tab) => self.focus_panel(*tab),
            T::PanelTabClose(id) => self.close_task(*id),
            T::Panel(p) => match self.ui.panel_tab {
                PanelTab::Problems => self.problems_click(p.row.as_ref(), count),
                PanelTab::Locations => self.locations_click(p.row.as_ref(), count),
                PanelTab::Task(_) => self.task_click(),
            },
            T::StatusProblems if self.mode.allows(Command::ToggleProblems) => self.problem_counts_clicked(),
            T::StatusProblems => {}
            T::TitleButton(i) => self.title_button_clicked(*i),
            T::StatusIndentation => self.indentation_clicked(),
            T::StatusLanguage => self.change_language_mode(),
            T::StatusEnvironment => self.show_select_environment(),
            T::Status
            | T::Title
            | T::Hover { .. }
            | T::Completion { .. }
            | T::CodeActions { .. }
            | T::ContextMenu { .. }
            | T::QuickDiff(_)
            | T::Find { .. }
            | T::Palette(_)
            | T::CheatSheet(_)
            | T::Keys(_)
            | T::Nothing => {}
        }
    }

    /// A click on the inline blame's commit hash opens that commit (as a Git History row does)
    /// without touching the cursor or selection.
    fn blame_hash_click(&mut self, group: crate::layout::GroupId, id: &str) {
        self.focus_group(group);
        self.open_commit(id, None);
    }

    /// A click on a merge conflict's action row: Accept Current / Incoming / Both applies that
    /// side of the button's conflict (one undo step); Compare opens the conflict's current and
    /// incoming blocks in a diff tab.
    fn merge_click(&mut self, group: crate::layout::GroupId, button: MergeButton, start: ByteIdx) {
        self.focus_group(group);
        self.ui.focus = Focus::Editor;
        match button {
            MergeButton::Accept(choice) => {
                if !self.active_writable() {
                    return;
                }
                let Some((buf, view)) = self.active_mut() else {
                    return;
                };
                let revision = buf.revision();
                let conflict = buf
                    .conflicts
                    .scan(&buf.rope, revision)
                    .iter()
                    .find(|c| c.start == start)
                    .cloned();
                if let Some(conflict) = conflict {
                    // The cursor may be far from the conflict: keep the viewport where it is.
                    let reveal = view.reveal_cursor;
                    crate::edit::accept_merge(buf, view, choice, std::slice::from_ref(&conflict));
                    view.reveal_cursor = reveal;
                }
            }
            MergeButton::Compare => self.compare_conflict(Some(start)),
        }
    }

    /// Right-click: on a tab, its menu at the pointer (`open_tab_menu`, the tab activated first);
    /// in a text tab's text, the same menu for the active file (`open_editor_menu`, selections untouched);
    /// on an Explorer row, its menu (`open_explorer_menu`, the row selected first).
    pub(super) fn right_click(&mut self, target: &MouseTarget, at: (u16, u16)) {
        use MouseTarget as T;
        match target {
            T::Tab(g, i) | T::TabClose(g, i) => {
                self.open_tab_menu(*g, *i, at);
            }
            T::Editor(e) => {
                let in_text = matches!(&e.view, ViewPoint::Text(Some(tp)) if tp.in_text)
                    && !matches!(e.special, Special::Merge(..));
                self.open_editor_menu(e.group, at, in_text)
            }
            T::SidePanel(SideHit::Review(p)) => self.review_menu(at, p.as_ref()),
            T::SidePanel(SideHit::Scm(p)) => self.scm_menu(at, p.as_ref()),
            T::ExplorerRow(index) if self.ui.side_panel == SidePanel::Explorer => {
                let Some(path) = self.explorer.rows().get(*index).map(|r| r.entry.path.clone()) else {
                    return;
                };
                self.open_explorer_menu(path, at);
            }
            _ => {}
        }
    }

    fn editor_click(&mut self, tp: Option<TextPoint>, a: &MouseAction, count: u8) {
        self.ui.focus = Focus::Editor;
        let alt = a.alt();
        let shift = a.shift();
        if alt && shift {
            // Shift+Alt+click / drag: a box from the current selection's anchor (VS Code).
            if let Some(tp) = tp {
                // The buffer may have shrunk since the target was resolved (a replayed touch
                // press): the line is clamped to the text.
                let last = self
                    .active_buffer()
                    .map_or(0, |b| pos::line_count(&b.rope).saturating_sub(1));
                self.column_select_to((tp.line.min(last), tp.col));
                self.drag_start(Drag::Column);
            }
            return;
        }
        let Some(at) = tp.map(|tp| tp.at) else {
            return;
        };
        let Some((buf, view)) = self.active_mut() else { return };
        buf.seal_undo();
        let rope = &buf.rope;
        // The buffer may have changed since the target was resolved (a replayed touch press, a
        // reload): the byte is pulled into the text, as `drag_move` does.
        let at = ByteIdx(rope.floor_char_boundary(at.0.min(rope.len())));
        // A commit tab's stat line: a click opens that file's change.
        let stat = buf.commit.as_ref().and_then(|c| c.file_at(pos::line_of(rope, at)));
        let (start, end) = match count {
            2 => pos::word_range(rope, at),
            3 => {
                let line = pos::line_of(rope, at);
                let next = if line + 1 < pos::line_count(rope) {
                    pos::line_start(rope, line + 1)
                } else {
                    ByteIdx(rope.len())
                };
                (pos::line_start(rope, line), next)
            }
            _ => (at, at),
        };
        if alt {
            self.drag = alt_click(view, at, (start, end), count);
            return;
        }
        view.selections = if shift && count == 1 {
            Selections::single(Selection::new(view.selections.primary().anchor, at))
        } else {
            Selections::single(Selection::new(start, end))
        };
        // Cmd+Click (Ctrl+Click on Linux; mouse reports carry Ctrl, rarely Cmd): go to definition.
        // On a web link it opens that instead (VS Code).
        let go = a.ctrl_or_cmd();
        if go && !shift && count == 1 {
            let line = pos::line_of(rope, at);
            let start = pos::line_start(rope, line);
            let text = rope.slice(start.0..pos::line_end(rope, line).0).to_string();
            if let Some(url) = crate::url::url_at(&text, at.0 - start.0) {
                let url = url.to_string();
                self.open_url(url);
                return;
            }
            self.go_to_definition();
            return;
        }
        if let Some(k) = stat
            && !shift
            && count == 1
        {
            self.open_commit_diff(self.groups.active, k);
            return;
        }
        self.drag_start(Drag::Text {
            anchor: (start, end),
            word: count == 2,
        });
    }

    /// Box-selects in the active view from its current box corner (or its primary selection's
    /// anchor) to `to`.
    fn column_select_to(&mut self, to: Cell) {
        let settings = self.settings.clone();
        if let Some((buf, view)) = self.active_mut() {
            buf.seal_undo();
            let tab_width = settings.for_buffer(buf).tab_width;
            let (from, _) = column::current(&buf.rope, view, tab_width);
            column::select(&buf.rope, view, from, to, tab_width);
        }
    }

    /// The text field a `FieldTarget` names, when it is showing.
    pub(super) fn field_ref(&self, target: FieldTarget) -> Option<&TextField> {
        match target {
            FieldTarget::Find(Field::Find) => Some(&self.find.query),
            FieldTarget::Find(Field::Replace) => Some(&self.find.replace),
            FieldTarget::Search(Input::Query) => Some(&self.search_view.query),
            FieldTarget::Search(Input::Include) => Some(&self.search_view.include),
            FieldTarget::Search(Input::Exclude) => Some(&self.search_view.exclude),
            FieldTarget::Search(Input::Replace) => Some(&self.search_view.replace),
            FieldTarget::Palette => Some(&self.palette.as_ref()?.field),
        }
    }

    /// The same field, to change.
    pub(super) fn field_mut(&mut self, target: FieldTarget) -> Option<&mut TextField> {
        match target {
            FieldTarget::Find(Field::Find) => Some(&mut self.find.query),
            FieldTarget::Find(Field::Replace) => Some(&mut self.find.replace),
            FieldTarget::Search(Input::Query) => Some(&mut self.search_view.query),
            FieldTarget::Search(Input::Include) => Some(&mut self.search_view.include),
            FieldTarget::Search(Input::Exclude) => Some(&mut self.search_view.exclude),
            FieldTarget::Search(Input::Replace) => Some(&mut self.search_view.replace),
            FieldTarget::Palette => Some(&mut self.palette.as_mut()?.field),
        }
    }
}

/// A screen cell in a view's text area `text` to (line, byte, line-relative display column):
/// `mouse_hit::text_point_at` (what the terminal frontend resolves a pointer with), for the
/// tests of the mapping.
#[cfg(test)]
fn hit_at(
    rope: &Rope,
    view: &mut View,
    text: Rect,
    x: u16,
    y: u16,
    clamp: bool,
    tab_width: usize,
) -> Option<(usize, ByteIdx, DisplayCol)> {
    let p = super::mouse_hit::text_point_at(rope, view, text, x, y, clamp, tab_width)?;
    Some((p.line, p.at, p.col))
}

/// The byte offset under screen column `x` of a field drawn in `rect` scrolled by `scroll`
/// columns: `x` relative to the input's left edge, through its scroll. A pointer past either end
/// (a drag) maps past the visible text, so the field scrolls to follow the selection; the row is
/// ignored.
pub(super) fn field_at(field: &TextField, rect: Rect, scroll: usize, x: u16) -> usize {
    field.offset_at_col(x as i64 - rect.x as i64, scroll)
}

/// Alt+Click (VS Code): with several selections, clicking on or in one removes it; otherwise a
/// cursor is added there and becomes the newest. A double / triple Alt+Click makes the newest
/// selection the word / line instead. Returns the drag that follows (extending the new cursor).
fn alt_click(view: &mut View, at: ByteIdx, range: (ByteIdx, ByteIdx), count: u8) -> Option<Drag> {
    let sels = &view.selections;
    let (primary, newest) = (sels.primary_index(), sels.newest_index());
    let mut list = sels.as_slice().to_vec();
    if count >= 2 {
        list[newest] = Selection::new(range.0, range.1);
        view.selections = Selections::with_newest(list, primary, newest);
        return None;
    }
    if list.len() > 1
        && let Some(i) = list.iter().position(|s| s.start() <= at && at <= s.end())
    {
        list.remove(i);
        // Keep the primary and newest on their selections; a removed one passes to the last.
        let fix = |k: usize| match k.cmp(&i) {
            std::cmp::Ordering::Less => k,
            std::cmp::Ordering::Equal => list.len() - 1,
            std::cmp::Ordering::Greater => k - 1,
        };
        let (p, n) = (fix(primary), fix(newest));
        view.selections = Selections::with_newest(list, p, n);
        return None;
    }
    list.push(Selection::cursor(at));
    let newest = list.len() - 1;
    view.selections = Selections::with_newest(list, primary, newest);
    Some(Drag::AddedText { anchor: at })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_fracs_count_only_while_the_top_is_the_stored_one_and_not_on_the_last_page() {
        let mut f = ListFracs::default();
        f.at.insert(ScrollKey::Side, (0.5, 3, None));
        assert_eq!(f.get(ScrollKey::Side, None, 3, 10), 0.5);
        assert_eq!(f.get(ScrollKey::Side, None, 3, 10), 0.5, "reading doesn't consume it");
        // The top moved: dropped, and not back when the top returns to the stored row.
        assert_eq!(f.get(ScrollKey::Side, None, 4, 10), 0.0);
        assert_eq!(f.get(ScrollKey::Side, None, 3, 10), 0.0);
        // The list shrank so that the top is its last page: no offset.
        f.at.insert(ScrollKey::Side, (0.5, 3, None));
        assert_eq!(f.get(ScrollKey::Side, None, 3, 3), 0.0);
        assert_eq!(f.get(ScrollKey::Palette, None, 0, 10), 0.0, "another list has its own");
        // Another side panel or panel tab is shown: dropped.
        let side = |p| Some(ScrollTarget::Side(p));
        f.at.insert(ScrollKey::Side, (0.5, 3, side(SidePanel::Explorer)));
        assert_eq!(f.get(ScrollKey::Side, side(SidePanel::Search), 3, 10), 0.0);
        assert_eq!(f.get(ScrollKey::Side, side(SidePanel::Explorer), 3, 10), 0.0);
    }

    #[test]
    fn alt_click_removal_keeps_primary_and_newest_on_their_selections() {
        let heads = |v: &View| v.selections.iter().map(|s| s.head.0).collect::<Vec<_>>();
        let mut v = View::new();
        let list = [0, 2, 4, 6].map(|p| Selection::cursor(ByteIdx(p))).to_vec();
        v.selections = Selections::with_newest(list, 2, 3);
        let none = (ByteIdx(0), ByteIdx(0));
        // Removing one before both: they shift down with their selections.
        assert!(alt_click(&mut v, ByteIdx(0), none, 1).is_none());
        assert_eq!(heads(&v), vec![2, 4, 6]);
        assert_eq!((v.selections.primary().head.0, v.selections.newest().head.0), (4, 6));
        // Removing the primary passes it to the last selection.
        assert!(alt_click(&mut v, ByteIdx(4), none, 1).is_none());
        assert_eq!(heads(&v), vec![2, 6]);
        assert_eq!(v.selections.primary().head.0, 6);
        // A click inside a selection, at either end, removes it.
        v.selections = Selections::new(
            vec![Selection::new(ByteIdx(1), ByteIdx(3)), Selection::cursor(ByteIdx(6))],
            0,
        );
        alt_click(&mut v, ByteIdx(3), none, 1);
        assert_eq!(heads(&v), vec![6]);
        // The last one is never removed: a click on it adds a cursor that merges into it.
        assert!(alt_click(&mut v, ByteIdx(6), none, 1).is_some());
        assert_eq!(heads(&v), vec![6]);
        // Elsewhere: a new cursor, the newest, the primary unchanged.
        alt_click(&mut v, ByteIdx(1), none, 1);
        assert_eq!(heads(&v), vec![1, 6]);
        assert_eq!((v.selections.primary().head.0, v.selections.newest().head.0), (6, 1));
    }

    /// Without wrapping a cell is its line and display column, as before.
    #[test]
    fn cells_map_to_a_line_and_column_without_wrapping() {
        let rope = Rope::from_str("  aaaa bbbb cccc\ndddd\n");
        let mut view = View::new();
        let text = Rect::new(3, 1, 10, 6);
        let hit = hit_at(&rope, &mut view, text, text.x + 3, text.y + 1, false, 4);
        assert_eq!(hit, Some((1, ByteIdx(20), DisplayCol(3))));
        assert_eq!(hit_at(&rope, &mut view, text, text.x, text.y + 99, false, 4), None);
    }

    /// With wrapping a cell maps through the row drawn there: its text's bytes on the row's
    /// first row, its indentation and the row's first byte on a continuation row, and past its
    /// text the line column keeps the cell's distance (a box's corner past the line's end).
    #[test]
    fn cells_map_through_the_wrapped_rows() {
        let rope = Rope::from_str("  aaaa bbbb cccc\ndddd\n");
        let mut view = View::new();
        (view.width, view.height) = (6, 6);
        view.wrapping = true;
        let text = Rect::new(3, 1, 10, 6);
        // Line 0 is three rows at width 6; each continuation row starts at its two-space
        // indentation and its text follows.
        let hit = |view: &mut View, x: u16, y: u16| hit_at(&rope, view, text, x, y, false, 4);
        assert_eq!(
            hit(&mut view, text.x + 4, text.y + 1),
            Some((0, ByteIdx(9), DisplayCol(9)))
        );
        assert_eq!(
            hit(&mut view, text.x + 1, text.y + 1),
            Some((0, ByteIdx(7), DisplayCol(7))),
            "in the continuation row's indentation: its first byte"
        );
        assert_eq!(
            hit(&mut view, text.x + 2, text.y + 3),
            Some((1, ByteIdx(19), DisplayCol(2))),
            "the next line's first row"
        );
        // Scrolled into the line's second row: the first screen row is that row.
        view.set_top(&rope, 0, 1);
        assert_eq!(hit(&mut view, text.x + 3, text.y), Some((0, ByteIdx(8), DisplayCol(8))));
    }

    /// A cell past a wrapped row's text keeps its distance from the text in the line column,
    /// as the unwrapped mapping does, so a box's corner can lie beyond the line's end.
    #[test]
    fn cells_past_a_wrapped_rows_text_keep_the_line_column() {
        let rope = Rope::from_str("ab cd ef\n");
        let mut view = View::new();
        (view.width, view.height) = (3, 4);
        view.wrapping = true;
        let text = Rect::new(3, 1, 8, 4);
        // Rows "ab " / "cd " / "ef": five columns into the second row is past "cd ".
        assert_eq!(
            hit_at(&rope, &mut view, text, text.x + 5, text.y + 1, false, 4),
            Some((0, ByteIdx(6), DisplayCol(8)))
        );
        // The last row: past "ef", the line's end plus the extra columns.
        assert_eq!(
            hit_at(&rope, &mut view, text, text.x + 4, text.y + 2, false, 4),
            Some((0, ByteIdx(8), DisplayCol(10)))
        );
    }

    #[test]
    fn word_drag_rounds_to_whole_words() {
        let rope = Rope::from_str("aaa bbb ccc\n");
        let b = ByteIdx;
        let anchor = (b(4), b(7));
        assert_eq!(round_word_drag(&rope, anchor, b(9)), (b(4), b(11)));
        assert_eq!(round_word_drag(&rope, anchor, b(1)), (b(7), b(0)));
        assert_eq!(round_word_drag(&rope, anchor, b(5)), anchor);
        assert_eq!(round_word_drag(&rope, anchor, b(4)), anchor, "the anchor word's start");
        assert_eq!(round_word_drag(&rope, anchor, b(3)), (b(7), b(3)), "the space before");
        assert_eq!(round_word_drag(&rope, anchor, b(8)), (b(4), b(11)), "a word's start");
    }

    #[test]
    fn wheel_fractions_add_up_to_the_rows_they_cross() {
        let mut frac = WheelFrac::default();
        let key = ScrollKey::Group(1);
        assert_eq!(frac.take(key, 0.0, 0.4), (0, 0), "less than a row: nothing yet");
        assert_eq!(frac.take(key, 0.0, 0.4), (0, 0));
        assert_eq!(frac.take(key, 0.0, 0.4), (0, 1), "three of them cross one row");
        assert_eq!(frac.take(key, 0.0, 0.0), (0, 0), "the rest waits");
    }

    #[test]
    fn wheel_fractions_go_backwards_and_keep_their_sign() {
        let mut frac = WheelFrac::default();
        let key = ScrollKey::Group(1);
        assert_eq!(frac.take(key, 0.0, -0.5), (0, 0));
        assert_eq!(frac.take(key, 0.0, -0.6), (0, -1), "one row up");
        assert_eq!(frac.take(key, 0.0, -0.2), (0, 0), "the 0.1 left over isn't a row");
        assert_eq!(frac.take(key, 0.0, -0.9), (0, -1), "-1.0 total");
    }

    #[test]
    fn wheel_fractions_are_per_surface_and_per_axis() {
        let mut frac = WheelFrac::default();
        assert_eq!(frac.take(ScrollKey::Group(1), 0.0, 0.7), (0, 0));
        assert_eq!(frac.take(ScrollKey::Group(2), 0.0, 0.7), (0, 0), "another surface");
        assert_eq!(frac.take(ScrollKey::Side, 0.7, 0.0), (0, 0), "columns, not rows");
        assert_eq!(frac.take(ScrollKey::Group(1), 0.0, 0.4), (0, 1));
        assert_eq!(frac.take(ScrollKey::Side, 0.4, 0.0), (1, 0), "half a column twice");
    }
}
