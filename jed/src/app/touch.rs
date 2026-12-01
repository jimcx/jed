//! The touch layout (`--touch` or `[settings] touch_layout`): `App::touch` and `tab_metrics` say
//! which layout is on, and a finger on a tab bar goes through `jtui::touch`'s rules (shared with
//! jmux). A left press on a bar hit records a pending `Drag::Press` with a `HOLD` deadline (`Timer::TouchHold`).
//! Motion past `SLOP` is a swipe that scrolls the bar by columns, following the finger; a
//! release within `SLOP` is a tap, acted on then (focus a tab, close it, scroll an arrow's tab,
//! the `+`, focus the group); the timer lifts a tab, after which it is an
//! ordinary `Drag::Tab` (`tab_drag.rs`).

use std::time::Instant;

use crossterm::event::{KeyModifiers, MouseEventKind};
use jtui::tabs::TabMetrics;
use jtui::touch::{Gesture, HOLD, Press};

use super::mouse::Drag;
use super::tab_drag::TabDrag;
use super::{App, Focus};
use crate::group::{Tab, is_terminal_group};
use crate::layout::GroupId;
use crate::mouse_target::{Button, DragPoint, MouseAction, MouseTarget, PointerKind, TermPoint, ViewPoint, WheelUnit};

/// A touch hold in progress: where it began (from the press's own gesture, the action carrying no
/// cell) and whether the finger has moved since.
#[derive(Debug, Clone)]
pub(super) struct TouchHold {
    pub(super) target: MouseTarget,
    pub(super) at: (u16, u16),
    moved: bool,
}

impl App {
    /// Whether the touch layout is on: `--touch` (which wins) or `touch_layout` in `settings.toml`.
    /// The one place everything touch reads it; a file opened through the socket doesn't change it.
    pub fn touch(&self) -> bool {
        self.touch_flag || self.settings.touch_layout
    }

    /// How every tab bar is laid out: the one source of a bar's rows and padding.
    pub fn tab_metrics(&self) -> TabMetrics {
        if self.touch() {
            TabMetrics::TOUCH
        } else {
            TabMetrics::NORMAL
        }
    }

    /// Brings the editor groups in line with the layout: in the touch layout side-by-side groups
    /// merge into one (`Groups::merge_side_by_side`) and new splits stack; with it off splits are
    /// as always (merged groups stay merged). Run at start, after the session restores and when the
    /// settings reload.
    pub(crate) fn sync_touch_layout(&mut self) {
        let touch = self.touch();
        self.groups.stacked = touch;
        if touch && self.groups.merge_side_by_side() {
            self.reveal_active();
        }
    }

    /// Hides the side panel as `ToggleSidebar` does; focus leaves it for the editor. Its width and
    /// view are kept.
    pub(super) fn hide_side(&mut self) {
        self.ui.side_visible = false;
        if self.ui.focus == Focus::SidePanel {
            self.ui.focus = Focus::Editor;
        }
    }

    /// The side panel opened or showed a tab in an editor group: in the touch layout (where it floats
    /// over the editor) it hides and focus goes to the editor.
    pub(super) fn side_opened(&mut self) {
        if self.touch() && self.ui.side_visible {
            self.hide_side();
            self.ui.focus = Focus::Editor;
        }
    }

    /// A problem or location was opened from the bottom panel: in the touch layout the panel hides
    /// (keeping its tab and height) and the editor has the keys.
    pub(super) fn panel_opened(&mut self) {
        if self.touch() && self.ui.panel_visible {
            self.hide_panel();
            self.ui.focus = Focus::Editor;
        }
    }

    /// A left press in the editor, bottom panel or terminal area outside the floating side panel
    /// hides it and goes no further.
    pub(super) fn touch_dismiss_side(&mut self, a: &MouseAction) -> bool {
        if !self.touch() || !self.ui.side_visible || a.kind != PointerKind::Down(Button::Left) {
            return false;
        }
        let outside = a.outside_side;
        if outside {
            self.hide_side();
        }
        outside
    }

    /// Whether a press on `hit` is on a tab bar.
    pub(super) fn is_bar_hit(target: &MouseTarget) -> bool {
        matches!(
            target,
            MouseTarget::Tab(..)
                | MouseTarget::TabClose(..)
                | MouseTarget::TabArrow(..)
                | MouseTarget::NewTab(_)
                | MouseTarget::TabBar(_)
        )
    }

    /// The tab a finger has picked up in `group`'s bar (drawn as `tab.lifted`).
    pub(crate) fn tab_lifted_in(&self, group: GroupId) -> Option<usize> {
        match &self.drag {
            Some(Drag::Tab(TabDrag { from, index, .. })) if self.touch() && *from == group => Some(*index),
            _ => None,
        }
    }

    /// Whether a press on `hit` is on a view the touch layout reads gestures in: a group's text,
    /// diff, hex or shell, or an Explorer row (the scroll bars, the gutter and the banner are other
    /// hits and act as always).
    pub(super) fn is_view_hit(target: &MouseTarget) -> bool {
        matches!(target, MouseTarget::Editor(_) | MouseTarget::ExplorerRow(_))
    }

    /// A finger lands on a bar or a view (`target`, pressed by `a` at cell `at`): remember the
    /// press and start its hold timer. The cell is the terminal resolver's, the action carrying
    /// none.
    pub(super) fn touch_press(&mut self, target: MouseTarget, a: MouseAction, at: (u16, u16)) {
        self.drag_start(Drag::Press {
            target,
            gesture: Press::new(at),
            deadline: Instant::now() + HOLD,
            event: a,
        });
    }

    /// When the pending press becomes a hold (`Timer::TouchHold`); none once it ends.
    pub(super) fn touch_deadline(&self) -> Option<Instant> {
        match &self.drag {
            Some(Drag::Press { deadline, .. }) => Some(*deadline),
            _ => None,
        }
    }

    /// `Timer::TouchHold` fired: the pending press, if its deadline has passed, becomes a hold.
    pub(super) fn touch_tick(&mut self, now: Instant) {
        if self.touch_deadline().is_some_and(|d| d <= now) {
            self.hold();
        }
    }

    /// A mouse event while a touch hold is going (or a fresh press ending it): a drag past the
    /// press's cell makes it a drag, not a menu; a release that never moved opens the menu the right
    /// button would (a lifted tab dropped where it was). The hold when it took the release: the
    /// caller then replays the release the ordinary way (it drops a lifted tab where it was, no
    /// move) and opens the menu.
    pub(super) fn touch_hold_event(&mut self, a: &MouseAction, at: (u16, u16)) -> Option<TouchHold> {
        match a.kind {
            PointerKind::Down(Button::Left) => self.touch_hold = None,
            PointerKind::Move {
                button: Some(Button::Left),
            } => {
                if let Some(h) = &mut self.touch_hold
                    && at != h.at
                {
                    h.moved = true;
                }
            }
            PointerKind::Up(Button::Left) => {
                let h = self.touch_hold.take()?;
                // A release in another cell is a drag even when the terminal sent no motion; a
                // prompt that opened meanwhile has the release.
                if h.moved || at != h.at || self.prompt.is_some() {
                    return None;
                }
                return Some(h);
            }
            _ => {}
        }
        None
    }

    /// Whether a touch press is pending (not yet a tap, swipe or hold).
    #[cfg(test)]
    pub(crate) fn press_pending(&self) -> bool {
        matches!(&self.drag, Some(Drag::Press { .. }))
    }

    /// Fires the pending press's hold timer without waiting for it.
    #[cfg(test)]
    pub(crate) fn test_hold(&mut self) {
        self.hold();
    }

    /// The pending press's hold timer fired. On a tab, lift it. On a view or an Explorer row, the
    /// press is replayed as the plain click, so a drag from here selects as a mouse drag does; the
    /// release without moving opens the menu (`touch_hold_event`). No pending press, or one that
    /// has swiped, does nothing.
    fn hold(&mut self) {
        let Some(Drag::Press {
            target, gesture, event, ..
        }) = &mut self.drag
        else {
            return;
        };
        if gesture.held() != Gesture::Lifted {
            return;
        }
        let (target, a, at) = (target.clone(), *event, gesture.origin());
        if Self::is_view_hit(&target) {
            self.drag = None;
            self.route_mouse(target.clone(), a, at, true);
            self.touch_hold = Some(TouchHold {
                target,
                at,
                moved: false,
            });
            self.needs_redraw = true;
            return;
        }
        let MouseTarget::Tab(group, index) = target else {
            return;
        };
        self.focus_group(group);
        self.activate_tab(index);
        self.drag_start(Drag::Tab(TabDrag {
            from: group,
            index,
            tab: self.any_group(group).and_then(|g| g.tabs.get(index)).map(Tab::identity),
            target: None,
        }));
        self.touch_hold = Some(TouchHold {
            target: MouseTarget::Tab(group, index),
            at,
            moved: false,
        });
        self.needs_redraw = true;
    }

    /// The finger moved while a press is pending: past `SLOP` it scrolls the bar or the view.
    pub(super) fn press_moved(&mut self, point: &DragPoint) {
        let DragPoint::Pointer { at, term, bar_width } = point else {
            return;
        };
        let Some(Drag::Press { target, gesture, .. }) = &mut self.drag else {
            return;
        };
        let target = target.clone();
        let Gesture::Swipe { dx, dy } = gesture.moved(*at) else {
            return;
        };
        if Self::is_view_hit(&target) {
            self.swipe_view(&target, *term, dx as isize, dy as isize);
            return;
        }
        // The tabs follow the finger, column for column: moving left brings later tabs in.
        let group = Self::bar_group(&target);
        let metrics = self.tab_metrics();
        // The width the tabs and arrows share, as drawn; a bar without arrows has nothing to scroll.
        let area = *bar_width;
        if let Some(area) = area
            && let Some(g) = self.any_group(group)
        {
            let widths = crate::ui::tabs::widths(g, &self.buffers, &metrics);
            // Never past what the renderer draws, or a reverse swipe would undo undrawn scroll; a
            // bar the arrows left beyond that only moves back.
            let max = crate::ui::tabs::max_offset(&widths, area, metrics);
            let at = g.scroll_offset(&widths);
            let to = if dx < 0 {
                (at + dx.unsigned_abs()).min(max.max(at))
            } else {
                at.saturating_sub(dx.unsigned_abs())
            };
            if let Some(g) = self.any_group_mut(group) {
                g.set_scroll_offset(to, &widths);
            }
        }
    }

    /// A swipe over a view scrolls what it shows by the rows and columns moved, the content
    /// following the finger, as the wheel does: a text, diff or hex tab's lines, a shell's
    /// scrollback (or, for a program that reports the mouse, one line per row, the core's
    /// fraction making one wheel event per notch), the Explorer's rows.
    fn swipe_view(&mut self, target: &MouseTarget, term: Option<TermPoint>, dx: isize, dy: isize) {
        let (rows, cols) = (-dy, -dx);
        let g = match target {
            MouseTarget::ExplorerRow(_) => {
                self.explorer.scroll_by(rows);
                return;
            }
            MouseTarget::Editor(e) => e.group,
            _ => return,
        };
        if self.any_group(g).is_some_and(|g| g.active_shell().is_some()) {
            // Taken out of the press, as the program only gets events outside a drag.
            let drag = self.drag.take();
            let kind = if rows < 0 {
                MouseEventKind::ScrollUp
            } else {
                MouseEventKind::ScrollDown
            };
            let wheel = MouseAction {
                kind: PointerKind::Wheel {
                    x: 0.0,
                    y: rows.signum() as f32,
                    unit: WheelUnit::Lines,
                },
                modifiers: KeyModifiers::NONE,
                click_count: 0,
                outside_side: false,
            };
            // The wheel event goes to the shell where the finger is.
            let over = match term {
                Some(tp) => MouseTarget::Editor(crate::mouse_target::EditorHit {
                    group: g,
                    view: ViewPoint::Terminal(tp),
                    special: crate::mouse_target::Special::None,
                }),
                None => target.clone(),
            };
            // A full-screen program without mouse reporting (less): a cursor key per row.
            if let Some(run) = self.any_group(g).and_then(|g| g.active_shell()).map(|s| &s.run)
                && run.status().is_running()
                && let Some(app_cursor) = run.alternate_scroll()
            {
                if let Some(bytes) = crate::tasks::mouse::alternate_scroll(kind, app_cursor, rows.unsigned_abs()) {
                    run.write(&bytes);
                }
                self.drag = drag;
                return;
            }
            let mut reported = false;
            for _ in 0..rows.abs() {
                reported = self.terminal_mouse(&over, &wheel);
            }
            self.drag = drag;
            if !reported && let Some(shell) = self.any_group(g).and_then(|g| g.active_shell()) {
                shell.run.scroll(rows);
            }
            return;
        }
        let Some(group) = self.groups.get_mut(g) else {
            return;
        };
        if let Some(d) = group.active_diff_mut() {
            d.scroll_by(rows);
            d.scroll_columns(cols);
        } else if let Some(h) = group.active_hex_mut() {
            h.scroll_by(rows);
        } else if let Some(tab) = group.active_tab_mut()
            && let Some(buf) = self.buffers.get(tab.buffer)
        {
            tab.view.scroll_lines(&buf.rope, rows);
            tab.view.scroll_columns(cols);
        }
    }

    /// The group whose tab bar `hit` is on.
    fn bar_group(target: &MouseTarget) -> GroupId {
        match target {
            MouseTarget::Tab(g, _)
            | MouseTarget::TabClose(g, _)
            | MouseTarget::TabArrow(g, _)
            | MouseTarget::NewTab(g)
            | MouseTarget::TabBar(g) => *g,
            _ => unreachable!("not a bar hit"),
        }
    }

    /// The finger lifted while a press is pending: a tap acts, anything else (a swipe) does nothing.
    pub(super) fn press_released(&mut self, point: &DragPoint) {
        let DragPoint::Pointer { at, .. } = point else {
            self.drag = None;
            return;
        };
        let Some(Drag::Press {
            target,
            mut gesture,
            event,
            ..
        }) = self.drag.take()
        else {
            return;
        };
        if gesture.released(*at) != Gesture::Tap {
            return;
        }
        if Self::is_view_hit(&target) {
            // A tap is the plain click (cursor, shell click, diff button, double / triple tap).
            self.route_mouse(target.clone(), event, *at, true);
            let up = MouseAction {
                kind: PointerKind::Up(Button::Left),
                ..event
            };
            self.route_mouse(target, up, *at, true);
            return;
        }
        self.tap(Self::bar_group(&target), &target);
    }

    fn tap(&mut self, group: GroupId, target: &MouseTarget) {
        match target {
            MouseTarget::Tab(_, index) => {
                let index = *index;
                self.focus_group(group);
                self.activate_tab(index);
            }
            MouseTarget::TabClose(_, index) => self.close_tab(group, *index),
            MouseTarget::TabArrow(_, forward) => {
                let forward = *forward;
                self.focus_group(group);
                if let Some(g) = self.any_group_mut(group) {
                    g.scroll_tabs(if forward { 1 } else { -1 });
                }
            }
            MouseTarget::NewTab(_) => self.new_tab_in(group),
            _ => self.focus_group(group),
        }
    }

    /// The `+` at a bar's end: a new tab in `group` (an untitled file, or a shell in the terminal area).
    pub(super) fn new_tab_in(&mut self, group: GroupId) {
        self.focus_group(group);
        if is_terminal_group(group) {
            self.new_shell();
        } else {
            self.new_untitled_file();
        }
    }
}
