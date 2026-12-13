//! Scroll bars (`ui::scrollbar` draws them, `scrollbar` has the maths): the editors', the side
//! bar's list (explorer, Search results, Source Control, Tools) and the bottom panel's (Problems,
//! Locations), each named by a `ScrollTarget`. A press on the thumb grabs it; one on the track
//! jumps the view so the thumb centres on the pointer (VS Code's default, `scrollbar.scrollByPage`
//! off) and grabs it there. Dragging scrolls keeping the grab, the pointer anywhere, until the
//! button is released. Nothing is focused and no cursor or list selection moves, as with the
//! wheel.

use super::App;
use super::mouse::Drag;
use crate::group::{Tab, is_terminal_group};
use crate::layout::{PanelTab, ScrollTarget, SidePanel};
use crate::mouse_target::{BarPoint, DragPoint, MouseTarget};
use crate::problems;
use crate::scrollbar::{Columns, MIN_THUMB_PX, Scroll, Scrollable};
use crate::tasks::TerminalScroll;
use crate::view::TextScroll;

impl App {
    /// The scroll bar being dragged (drawn in the active colour).
    pub fn scrollbar_dragged(&self) -> Option<ScrollTarget> {
        match self.drag {
            Some(Drag::ScrollBar { target, .. }) => Some(target),
            _ => None,
        }
    }

    /// Runs `f` on what `target`'s bar scrolls: a group's active tab, the list the side bar or
    /// the panel shows (`None` when it's gone). A new scrollable list adds its arm here (and
    /// its drawing reports its bar under the same target).
    pub(super) fn with_scrollable<R>(
        &mut self,
        target: ScrollTarget,
        f: impl FnOnce(&mut dyn Scrollable) -> R,
    ) -> Option<R> {
        match target {
            ScrollTarget::Group(g) => {
                // Either area's group (a field borrow: the text arm borrows `self.buffers` too).
                let groups = if is_terminal_group(g) {
                    &mut self.terminals
                } else {
                    &mut self.groups
                };
                let group = groups.get_mut(g)?;
                match group.tabs.get_mut(group.active)? {
                    Tab::Text(t) => {
                        let rope = &self.buffers.get(t.buffer)?.rope;
                        Some(f(&mut TextScroll {
                            view: &mut t.view,
                            rope,
                        }))
                    }
                    Tab::Diff(d) => Some(f(d.as_mut())),
                    Tab::Hex(h) => Some(f(h.as_mut())),
                    Tab::Markdown(m) => Some(f(m.as_mut())),
                    Tab::Image(_) => None,
                    Tab::Shell(s) => Some(f(&mut TerminalScroll { run: &s.run })),
                }
            }
            ScrollTarget::Columns(g) => {
                let group = self.groups.get_mut(g)?;
                match group.tabs.get_mut(group.active)? {
                    Tab::Text(t) => Some(f(&mut Columns {
                        scroll_width: t.view.scroll_width,
                        width: t.view.width,
                        left_col: &mut t.view.left_col,
                    })),
                    Tab::Diff(d) => Some(f(&mut Columns {
                        scroll_width: d.scroll_width,
                        width: d.text_width,
                        left_col: &mut d.left_col,
                    })),
                    Tab::Markdown(m) => Some(f(&mut Columns {
                        scroll_width: m.scroll_width(),
                        width: m.view_width,
                        left_col: &mut m.left,
                    })),
                    Tab::Hex(_) | Tab::Image(_) | Tab::Shell(_) => None,
                }
            }
            ScrollTarget::Side(panel) if !self.ui.side_visible || self.ui.side_panel != panel => None,
            ScrollTarget::Side(SidePanel::Explorer) => Some(f(&mut self.explorer)),
            ScrollTarget::Side(SidePanel::Search) => {
                let results = self.search.as_ref()?;
                Some(f(&mut self.search_view.list.scrollable(&results.files)))
            }
            ScrollTarget::Side(SidePanel::SourceControl) => {
                let rows = self.scm.rows(self.git.status.as_ref()?);
                Some(f(&mut self.scm.scrollable(&rows)))
            }
            ScrollTarget::Side(SidePanel::Review) => {
                let rows = self.review.file_count();
                Some(f(&mut self.review.view.scrollable(rows)))
            }
            ScrollTarget::Side(SidePanel::Tools) => {
                let rows = self.tools_rows().len();
                Some(f(&mut self.tools_view.scrollable(rows)))
            }
            ScrollTarget::Panel(tab) if !self.ui.panel_visible || self.ui.panel_tab != tab => None,
            ScrollTarget::Panel(PanelTab::Problems) => {
                let files = problems::files(&self.lsp.diagnostics, &self.buffers);
                Some(f(&mut self.problems.list.scrollable(&files)))
            }
            ScrollTarget::Panel(PanelTab::Locations) => {
                let l = self.locations.as_mut()?;
                Some(f(&mut l.list.scrollable(&l.files)))
            }
            ScrollTarget::Panel(PanelTab::Task(id)) => Some(f(&mut TerminalScroll {
                run: self.tasks.get(id)?,
            })),
            ScrollTarget::History
                if !self.ui.side_visible
                    || !matches!(self.ui.side_panel, SidePanel::Explorer | SidePanel::SourceControl) =>
            {
                None
            }
            ScrollTarget::History => Some(f(&mut self.side_history().scrollable())),
            ScrollTarget::FileHistory if !self.ui.side_visible || self.ui.side_panel != SidePanel::Explorer => None,
            ScrollTarget::FileHistory => Some(f(&mut self.file_history_view.scrollable())),
            ScrollTarget::CheatSheet => Some(f(self.cheat_sheet.as_mut()?)),
            ScrollTarget::Keys => Some(f(self.keys.as_mut()?)),
        }
    }

    pub(crate) fn target_scroll(&mut self, target: ScrollTarget) -> Option<Scroll> {
        self.with_scrollable(target, |s| s.scroll())
    }

    fn set_target_top(&mut self, target: ScrollTarget, top: usize) {
        self.with_scrollable(target, |s| s.set_top(top));
    }

    /// Thumb positions per track cell: 2 for the vertical bars (half blocks), 1 for the horizontal.
    pub(super) fn resolution(target: ScrollTarget) -> u16 {
        match target {
            ScrollTarget::Columns(_) => 1,
            _ => 2,
        }
    }

    /// Whether `target`'s bar is measured in pixels: the GUI's vertical bar of a text, diff, hex or shell tab
    /// (`along` / `len` of its [`BarPoint`] and drag points, and the grab, are pixels, and the
    /// thumb follows the pointer exactly, as `Scroll::thumb_px` places it).
    pub fn bar_in_pixels(&self, target: ScrollTarget) -> bool {
        let ScrollTarget::Group(g) = target else {
            return false;
        };
        // The bottom terminal area draws its bars as cells (its own pixel layout: deferred).
        self.gui
            && !is_terminal_group(g)
            && self.any_group(g).is_some_and(|g| {
                g.active_tab().is_some()
                    || g.active_diff().is_some()
                    || g.active_hex().is_some()
                    || g.active_shell().is_some()
            })
    }

    /// Runs `f` on group `g`'s active text tab's view (none for a diff, hex or shell tab).
    fn with_text_scroll_view(&mut self, g: crate::layout::GroupId, f: impl FnOnce(&mut crate::view::View)) {
        let groups = if is_terminal_group(g) {
            &mut self.terminals
        } else {
            &mut self.groups
        };
        if let Some(t) = groups.get_mut(g).and_then(|g| g.active_tab_mut()) {
            f(&mut t.view);
        }
    }

    /// A press on a pixel bar (`bar_in_pixels`): the thumb is grabbed where it is held; the
    /// track centres it on the pointer.
    fn scrollbar_click_px(&mut self, bar: &BarPoint, on_thumb: bool) {
        let ScrollTarget::Group(_) = bar.target else {
            return;
        };
        let (pos, len) = (f32::from(bar.along), f32::from(bar.len));
        let grab = self
            .with_scrollable(bar.target, |t| {
                let (scroll, frac) = (t.scroll(), t.frac());
                let (start, thumb) = Scroll { shown: true, ..scroll }
                    .thumb_px(frac, len, MIN_THUMB_PX)
                    .unwrap_or((0.0, 0.0));
                if on_thumb {
                    return pos - start;
                }
                t.set_top_f(scroll.top_at_px(len, MIN_THUMB_PX, pos - thumb / 2.0));
                thumb / 2.0
            })
            .unwrap_or(0.0);
        self.drag_start(Drag::ScrollBar {
            target: bar.target,
            grab: grab.max(0.0) as u16,
        });
    }

    /// A left press on a scroll bar: `bar` is where on its track.
    pub(super) fn scrollbar_click(&mut self, bar: &BarPoint) {
        let target = bar.target;
        if self.bar_in_pixels(target) {
            if let Some(on_thumb) = bar.thumb {
                self.scrollbar_click_px(bar, on_thumb);
            }
            return;
        }
        let Some(on_thumb) = bar.thumb else { return };
        let Some(scroll) = self.target_scroll(target) else {
            return;
        };
        // The vertical bar's thumb moves in half rows ([`Self::resolution`]).
        let k = Self::resolution(target);
        let (pos, len) = (bar.along * k, bar.len * k);
        let grab = if on_thumb {
            let start = scroll.thumb(len).map_or(0, |t| t.start);
            pos.saturating_sub(start)
        } else {
            let grab = scroll.thumb(len).map_or(0, |t| t.len / 2);
            let top = scroll.top_at(len, i32::from(pos) - i32::from(grab));
            self.set_target_top(target, top);
            grab
        };
        self.drag_start(Drag::ScrollBar { target, grab });
    }

    /// The pointer `point` (its cell along the track) while dragging `target`'s thumb by its
    /// cell `grab`.
    pub(super) fn scrollbar_drag(&mut self, target: ScrollTarget, point: &DragPoint, grab: u16) {
        let DragPoint::ScrollBar { along, len } = *point else {
            return;
        };
        if let ScrollTarget::Group(g) = target
            && self.bar_in_pixels(target)
        {
            let start = along as f32 - f32::from(grab);
            self.with_scrollable(target, |t| {
                let top = t.scroll().top_at_px(f32::from(len), MIN_THUMB_PX, start);
                t.set_top_f(top);
            });
            // A drag follows the pointer: it never animates (a track click, which does, is the
            // press that started it).
            self.with_text_scroll_view(g, |v| v.mark_pointer_scroll());
            return;
        }
        let Some(scroll) = self.target_scroll(target) else {
            return;
        };
        let k = i32::from(Self::resolution(target));
        let start = k * along - i32::from(grab);
        self.set_target_top(target, scroll.top_at(len * k as u16, start));
    }

    /// Every pointer move: which thumb (if any) it is over.
    pub(super) fn scrollbar_hover(&mut self, target: &MouseTarget) {
        let over = match target {
            MouseTarget::ScrollBar(b) if b.thumb == Some(true) => Some(b.target),
            _ => None,
        };
        if over != self.ui.scrollbar_hover {
            self.ui.scrollbar_hover = over;
            self.needs_redraw = true;
        }
    }
}
