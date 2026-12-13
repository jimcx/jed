//! The terminal frontend's half of mouse handling: the last frame's `HitMap` resolved to the
//! frontend-neutral [`MouseTarget`] / [`DragPoint`] that `App::mouse_on` / `drag_*` take. With
//! `pointer_at` (the pointer's shape) this is the only app code that reads `self.hits` for the
//! mouse; a pixel frontend builds the same targets from its own geometry.

use std::time::Instant;

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

pub use jtui::clicks::ClickTracker;

use super::App;
use super::mouse::{Drag, FieldTarget, field_at};
use super::tab_drag::{DropArea, TabDrop, drop_in_areas};
use crate::buffer::pos::{self, ByteIdx, DisplayCol};
use crate::find::Field;
use crate::group::Tab;
use crate::layout::{GroupId, Hit, HitMap, PanelTab, ScrollTarget, SidePanel, SplitDir, task_area};
use crate::mouse_target::*;
use crate::search_view::Input;
use crate::tasks::Run;
use crate::terminal::Pointer;

pub(super) fn rel_cell(rect: Rect, x: u16, y: u16) -> Cell2 {
    Cell2 {
        row: y.saturating_sub(rect.y) as usize,
        col: x.saturating_sub(rect.x) as usize,
    }
}

/// A pointer cell in a terminal screen's `area`: counted from its corner, clamped into it.
pub(super) fn term_point(area: Rect, x: u16, y: u16) -> TermPoint {
    term_point_below(area, x, y, false)
}

/// [`term_point`] over a screen a pixel frontend draws partly scrolled back (`below`, the run's
/// `scroll_frac` > 0): the partly shown row under the area is hit too, as row `height` (the next
/// newer line, `TermPoint::row`).
pub(super) fn term_point_below(area: Rect, x: u16, y: u16, below: bool) -> TermPoint {
    let rows = Rect {
        height: area.height + u16::from(below && area.height > 0),
        ..area
    };
    TermPoint {
        col: x.saturating_sub(area.x).min(area.width.saturating_sub(1)),
        row: y.saturating_sub(area.y).min(rows.height.saturating_sub(1)),
        width: area.width,
        height: area.height,
        inside: rows.contains(Position { x, y }),
    }
}

impl App {
    /// The `MouseAction` of a terminal mouse event, its kind in the shared vocabulary. A terminal
    /// reports no click count, so a left press counts here (from its cell).
    pub(super) fn mouse_action(&mut self, m: &MouseEvent) -> MouseAction {
        let p = Position { x: m.column, y: m.row };
        let r = &self.hits.regions;
        let outside_side = self.touch()
            && self.ui.side_visible
            && r.side.is_some_and(|s| !s.contains(p))
            && (r.editor.contains(p)
                || r.panel.is_some_and(|a| a.contains(p))
                || r.terminal.is_some_and(|a| a.contains(p)));
        let click_count = match m.kind {
            MouseEventKind::Down(MouseButton::Left) => self.clicks.click(Instant::now(), m.column, m.row),
            _ => 0,
        };
        MouseAction {
            kind: m.kind.into(),
            modifiers: m.modifiers,
            click_count,
            outside_side,
        }
    }

    /// What the pointer at cell (`x`, `y`) is over, for an event of `kind` (the wheel over a scroll
    /// bar is over what the bar scrolls).
    pub(super) fn mouse_target(&mut self, x: u16, y: u16, kind: MouseEventKind) -> MouseTarget {
        if self.prompt.is_some() {
            return MouseTarget::Nothing;
        }
        if self.cheat_sheet.is_some() {
            return MouseTarget::CheatSheet(self.cheat_part(x, y));
        }
        if self.keys.is_some() {
            return MouseTarget::Keys(self.keys_part(x, y));
        }
        if self.palette.is_some() {
            return MouseTarget::Palette(self.palette_part(x, y));
        }
        let wheel = matches!(
            kind,
            MouseEventKind::ScrollUp
                | MouseEventKind::ScrollDown
                | MouseEventKind::ScrollLeft
                | MouseEventKind::ScrollRight
        );
        let hit = match self.hits.hit(x, y) {
            // The wheel over a scroll bar scrolls what it scrolls, as the wheel over that.
            Hit::ScrollBar(t) if wheel => match t {
                ScrollTarget::Group(g) | ScrollTarget::Columns(g) => Hit::Editor(g),
                ScrollTarget::Side(_) => Hit::SidePanel,
                ScrollTarget::Panel(_) => Hit::Panel,
                ScrollTarget::History => Hit::HistoryRow(0),
                ScrollTarget::FileHistory => Hit::FileHistoryRow(0),
                ScrollTarget::CheatSheet | ScrollTarget::Keys => Hit::Nothing,
            },
            hit => hit,
        };
        let under = self.target_of(hit, x, y);
        // The find widget takes presses on it; other events go on to what is under it.
        let find = self
            .hits
            .find
            .filter(|f| self.find.visible && f.area.contains(Position { x, y }));
        match find {
            Some(f) if !under.is_popup() => MouseTarget::Find {
                part: self.find_part(f, x, y),
                under: Box::new(under),
            },
            _ => under,
        }
    }

    fn find_part(&self, hit: crate::layout::FindHit, x: u16, y: u16) -> FindPart {
        let p = Position { x, y };
        if let Some(i) = hit.toggles.iter().position(|r| r.contains(p)) {
            return FindPart::Toggle(i);
        }
        if hit.query.contains(p) {
            let at = super::mouse::field_at(&self.find.query, hit.query, hit.query_scroll, x);
            return FindPart::Input(Field::Find, at);
        }
        if let Some(r) = hit.replace
            && r.contains(p)
        {
            let at = super::mouse::field_at(&self.find.replace, r, hit.replace_scroll, x);
            return FindPart::Input(Field::Replace, at);
        }
        FindPart::Row(match hit.replace {
            Some(r) if y == r.y => Field::Replace,
            _ => Field::Find,
        })
    }

    fn target_of(&mut self, hit: Hit, x: u16, y: u16) -> MouseTarget {
        match hit {
            Hit::Icon(p) => MouseTarget::Icon(p),
            Hit::SideBorder => MouseTarget::SideBorder,
            Hit::ExplorerRow(row) => MouseTarget::ExplorerRow(self.explorer.scroll + row as usize),
            Hit::HistoryDivider => MouseTarget::HistoryDivider,
            Hit::FileHistoryDivider => MouseTarget::FileHistoryDivider,
            Hit::FileHistoryHeader => MouseTarget::FileHistoryHeader,
            Hit::FileHistoryRow(row) => {
                MouseTarget::FileHistoryRow(self.hits.file_history.map_or(0, |h| h.top) + row as usize)
            }
            Hit::HistoryHeader => MouseTarget::HistoryHeader,
            Hit::HistoryRow(row) => MouseTarget::HistoryRow(self.hits.history.map_or(0, |h| h.top) + row as usize),
            Hit::SidePanel => MouseTarget::SidePanel(self.side_hit(x, y)),
            Hit::Divider(i) => self
                .hits
                .dividers
                .get(i)
                .map_or(MouseTarget::Nothing, |d| MouseTarget::Divider(d.id.clone())),
            Hit::Tab(g, i) => MouseTarget::Tab(g, i),
            Hit::TabClose(g, i) => MouseTarget::TabClose(g, i),
            Hit::TabBar(g) => MouseTarget::TabBar(g),
            Hit::TabArrow(g, f) => MouseTarget::TabArrow(g, f),
            Hit::NewTab(g) => MouseTarget::NewTab(g),
            Hit::Banner(g, a) => MouseTarget::Banner(g, a),
            Hit::Breadcrumbs(g, d) => MouseTarget::Breadcrumbs(g, d),
            Hit::Sticky(g, line) => MouseTarget::StickyLine(g, line),
            Hit::Editor(g) => MouseTarget::Editor(self.editor_hit(g, x, y)),
            Hit::ScrollBar(t) => self
                .bar_point(t, x, y)
                .map_or(MouseTarget::Nothing, MouseTarget::ScrollBar),
            Hit::PanelBorder => MouseTarget::PanelBorder,
            Hit::TerminalBorder => MouseTarget::TerminalBorder,
            Hit::PanelTab(t) => MouseTarget::PanelTab(t),
            Hit::PanelTabClose(id) => MouseTarget::PanelTabClose(id),
            Hit::Panel => MouseTarget::Panel(self.panel_hit(x, y)),
            Hit::Status => MouseTarget::Status,
            Hit::Title => MouseTarget::Title,
            Hit::TitleButton(i) => MouseTarget::TitleButton(i),
            Hit::StatusProblems => MouseTarget::StatusProblems,
            Hit::StatusIndentation => MouseTarget::StatusIndentation,
            Hit::StatusLanguage => MouseTarget::StatusLanguage,
            Hit::StatusEnvironment => MouseTarget::StatusEnvironment,
            Hit::Hover => MouseTarget::Hover {
                link: self.hover.popup.as_ref().is_some_and(|p| p.link_row == Some(y)),
            },
            Hit::Completion => MouseTarget::Completion {
                row: self.hits.completion.and_then(|h| list_row(h.rows, h.top, y)),
            },
            Hit::CodeActions => MouseTarget::CodeActions {
                row: self.hits.code_actions.and_then(|h| list_row(h.rows, h.top, y)),
            },
            Hit::ContextMenu => MouseTarget::ContextMenu {
                item: self.hits.context_menu.and_then(|h| h.item_at(y)),
            },
            Hit::QuickDiff => MouseTarget::QuickDiff(match self.hits.quick_diff {
                Some(h) if h.stage.contains(Position { x, y }) => PeekPart::Stage,
                Some(h) if h.close.contains(Position { x, y }) => PeekPart::Close,
                _ => PeekPart::Body,
            }),
            Hit::Nothing => MouseTarget::Nothing,
        }
    }

    /// The pointer on `target`'s scroll bar.
    pub(super) fn bar_point(&self, target: ScrollTarget, x: u16, y: u16) -> Option<BarPoint> {
        self.hits
            .scrollbar(target)
            .map(|hit| crate::scrollbar_rows::bar_point(target, hit, x, y))
    }

    fn cheat_part(&self, x: u16, y: u16) -> OverlayPart {
        let Some(hit) = self.hits.cheat_sheet else {
            return OverlayPart::Undrawn;
        };
        let p = Position { x, y };
        if hit.scrollbar.is_some_and(|s| s.track.contains(p)) {
            return self
                .bar_point(ScrollTarget::CheatSheet, x, y)
                .map_or(OverlayPart::Inside, OverlayPart::Bar);
        }
        if hit.rect.contains(p) {
            OverlayPart::Inside
        } else {
            OverlayPart::Outside
        }
    }

    fn keys_part(&self, x: u16, y: u16) -> OverlayPart {
        let Some(hit) = self.hits.keys else {
            return OverlayPart::Undrawn;
        };
        let p = Position { x, y };
        if hit.scrollbar.is_some_and(|s| s.track.contains(p)) {
            return self
                .bar_point(ScrollTarget::Keys, x, y)
                .map_or(OverlayPart::Inside, OverlayPart::Bar);
        }
        if !hit.rect.contains(p) {
            return OverlayPart::Outside;
        }
        match self.keys.as_ref() {
            Some(view) if hit.rows.contains(p) => OverlayPart::Row(view.top + (y - hit.rows.y) as usize),
            _ => OverlayPart::Inside,
        }
    }

    fn palette_part(&self, x: u16, y: u16) -> PalettePart {
        let (Some(hit), Some(pal)) = (self.hits.palette, self.palette.as_ref()) else {
            return PalettePart::Undrawn;
        };
        let p = Position { x, y };
        if hit.input.contains(p) {
            PalettePart::Input(super::mouse::field_at(&pal.field, hit.input, hit.input_scroll, x))
        } else if hit.rows.contains(p) {
            PalettePart::Row(pal.scroll + (y - hit.rows.y) as usize)
        } else if hit.area.contains(p) {
            PalettePart::Inside
        } else {
            PalettePart::Outside
        }
    }

    fn panel_hit(&self, x: u16, y: u16) -> PanelHit {
        let p = Position { x, y };
        let row = self
            .hits
            .panel_list
            .as_ref()
            .filter(|h| h.list.contains(p))
            .and_then(|h| h.rows.get((y - h.list.y) as usize).cloned());
        let term = match (self.ui.panel_tab, self.hits.regions.panel) {
            (PanelTab::Task(id), Some(panel)) if self.tasks.get(id).is_some() => {
                Some(term_point(task_area(panel), x, y))
            }
            _ => None,
        };
        PanelHit { row, term }
    }

    fn side_hit(&self, x: u16, y: u16) -> SideHit {
        let p = Position { x, y };
        match self.ui.side_panel {
            SidePanel::Explorer => SideHit::Plain,
            SidePanel::Search => SideHit::Search(self.hits.search.as_ref().map(|h| self.search_point(h, x, y))),
            SidePanel::SourceControl => SideHit::Scm(self.hits.scm.as_ref().map(|h| {
                let row = h
                    .list
                    .contains(p)
                    .then(|| h.rows.get((y - h.list.y) as usize).cloned())
                    .flatten();
                let part = if h.refresh.contains(p) {
                    ScmPart::Refresh
                } else if let Some((_, key)) = h.discards.iter().find(|(r, _)| r.contains(p)) {
                    ScmPart::Discard(key.clone())
                } else if let Some((_, key, unstage)) = h.buttons.iter().find(|(r, ..)| r.contains(p)) {
                    ScmPart::Button(key.clone(), *unstage)
                } else if let Some(key) = &row {
                    ScmPart::Row(key.clone())
                } else {
                    ScmPart::Elsewhere
                };
                ScmPoint { part, row }
            })),
            SidePanel::Review => SideHit::Review(self.hits.review.as_ref().map(|h| self.review_part(h, p))),
            SidePanel::Tools => SideHit::Tools(self.hits.tools.as_ref().map(|h| {
                h.list
                    .contains(p)
                    .then(|| h.rows.get((y - h.list.y) as usize).cloned())
                    .flatten()
            })),
        }
    }

    fn search_point(&self, hit: &crate::layout::SearchHit, x: u16, y: u16) -> SearchPoint {
        use crate::command::SearchCommand as S;
        let at = Position { x, y };
        let list_row = hit.list.contains(at).then(|| (y - hit.list.y) as usize);
        let row = list_row.and_then(|i| hit.rows.get(i).cloned());
        let toggle = [S::ToggleCase, S::ToggleWholeWord, S::ToggleRegex, S::ToggleIgnored]
            .into_iter()
            .zip(hit.toggles)
            .find(|(_, r)| r.contains(at));
        let input = [Input::Query, Input::Include, Input::Exclude]
            .into_iter()
            .zip(hit.inputs)
            .find(|(_, r)| r.contains(at))
            .map(|(i, _)| i)
            .or_else(|| hit.replace.contains(at).then_some(Input::Replace));
        let part = if let Some((cmd, _)) = toggle {
            SearchPart::Toggle(cmd)
        } else if hit.replace_all.contains(at) {
            SearchPart::ReplaceAll
        } else if let Some((_, key)) = hit.replace_row.iter().find(|(r, _)| r.contains(at)) {
            SearchPart::ReplaceRow(key.clone())
        } else if let Some((_, key)) = hit.dismiss.iter().find(|(r, _)| r.contains(at)) {
            SearchPart::Dismiss(key.clone())
        } else if let Some((_, path)) = hit.chevrons.iter().find(|(r, _)| r.contains(at)) {
            SearchPart::Chevron(path.clone())
        } else if hit.details.contains(at) {
            SearchPart::Details
        } else if hit.replace_toggle.contains(at) {
            SearchPart::ReplaceToggle
        } else if let Some(input) = input {
            let col = self.field_position(FieldTarget::Search(input), x).unwrap_or(0);
            SearchPart::Input(input, col)
        } else if let Some(key) = &row {
            SearchPart::Row(key.clone())
        } else {
            SearchPart::Elsewhere
        };
        SearchPoint { part, list_row, row }
    }

    fn review_part(&self, h: &crate::layout::ReviewHit, p: Position) -> ReviewPart {
        if h.switcher.contains(p) {
            ReviewPart::Switcher
        } else if h.summary.contains(p) {
            ReviewPart::Summary
        } else if let Some((_, pane)) = h.dividers.iter().find(|d| d.0.contains(p)) {
            ReviewPart::Divider(*pane)
        } else if let Some((_, command)) = h.pending_buttons.iter().find(|b| b.0.contains(p)) {
            ReviewPart::Button(*command)
        } else if h.files_header.contains(p) {
            ReviewPart::FilesHeader
        } else if h.conv_header.contains(p) {
            ReviewPart::ConvHeader
        } else if h.conv_list.contains(p) {
            let row = h.conv_top + ((p.y - h.conv_list.y) / 2) as usize;
            ReviewPart::ConvList((row < h.conv_len).then_some((row, h.conv_len)))
        } else if h.pending_header.contains(p) {
            ReviewPart::PendingHeader
        } else if h.pending_list.contains(p) {
            let row = h.pending_top + (p.y - h.pending_list.y) as usize;
            ReviewPart::PendingList((row < h.pending_len).then_some((row, h.pending_len)))
        } else if h.list.contains(p)
            && let Some(path) = h.rows.get((p.y - h.list.y) as usize)
        {
            ReviewPart::File(path.clone())
        } else {
            ReviewPart::Elsewhere
        }
    }

    /// A terminal's output arrived: its program may have changed its OSC 22 shape, so the pointer
    /// is worked out again where it last was (not under the cheat sheet or Keyboard Shortcuts,
    /// which keep the default).
    pub(super) fn terminal_output_pointer(&mut self) {
        if let Some((x, y)) = self.pointer_cell
            && self.cheat_sheet.is_none()
            && self.keys.is_none()
        {
            self.pointer = self.pointer_at(x, y);
        }
    }

    /// The pointer's shape: a resize arrow over a border that drags (and while dragging one,
    /// wherever the pointer is), the I-beam over text you can type or select in (and while
    /// selecting text), else the terminal's own.
    pub(super) fn pointer_at(&self, x: u16, y: u16) -> Pointer {
        let p = Position { x, y };
        let divider = |dir: SplitDir| match dir {
            SplitDir::Right => Pointer::ColResize,
            SplitDir::Down => Pointer::RowResize,
        };
        match &self.drag {
            Some(Drag::SideBorder) => Pointer::ColResize,
            Some(
                Drag::PanelBorder
                | Drag::TerminalBorder
                | Drag::HistoryDivider
                | Drag::FileHistoryDivider
                | Drag::ReviewDivider(_),
            ) => Pointer::RowResize,
            Some(Drag::Divider(id)) => divider(id.dir),
            // Selecting text keeps the I-beam wherever the pointer goes: in an editor, a diff
            // view's panes or a one-line input (where the I-beam showed before the press).
            Some(Drag::Text { .. } | Drag::AddedText { .. } | Drag::Column | Drag::Diff(_) | Drag::Field(_)) => {
                Pointer::Text
            }
            Some(Drag::Report { run, .. }) => self
                .terminal_run_by_id(*run)
                .and_then(|r| r.pointer())
                .map_or(Pointer::Default, Pointer::Named),
            Some(_) => Pointer::Default,
            None if self.prompt.is_some() => {
                self.text_pointer_if(self.hits.prompt_input.is_some_and(|r| r.contains(p)))
            }
            None if self.palette.is_some() => {
                self.text_pointer_if(self.hits.palette.is_some_and(|h| h.input.contains(p)))
            }
            None => match self.hits.hit(x, y) {
                hit @ (Hit::Editor(_) | Hit::Panel)
                    if let Some((run, area)) = self.terminal_run(hit)
                        && area.contains(p) =>
                {
                    Self::terminal_pointer(run)
                }
                Hit::SideBorder => Pointer::ColResize,
                Hit::PanelBorder | Hit::TerminalBorder | Hit::HistoryDivider | Hit::FileHistoryDivider => {
                    Pointer::RowResize
                }
                Hit::Divider(i) => self
                    .hits
                    .dividers
                    .get(i)
                    .map_or(Pointer::Default, |d| divider(d.id.dir)),
                Hit::Editor(g) => self.text_pointer_if(self.editor_text_at(g, p)),
                Hit::SidePanel if self.review_divider_at(p) => Pointer::RowResize,
                Hit::SidePanel => {
                    let s = self.hits.search.as_ref();
                    self.text_pointer_if(
                        s.is_some_and(|s| s.inputs.iter().any(|r| r.contains(p)) || s.replace.contains(p)),
                    )
                }
                _ => Pointer::Default,
            },
        }
    }

    fn text_pointer_if(&self, over: bool) -> Pointer {
        if over { Pointer::Text } else { Pointer::Default }
    }

    /// Whether `p`, in group `g`'s editor, is over text you can type or select in: the find
    /// widget's inputs, a text tab's text area, a diff view's text panes (not its buttons).
    fn editor_text_at(&self, g: crate::layout::GroupId, p: Position) -> bool {
        if let Some(f) = &self.hits.find
            && f.area.contains(p)
        {
            return f.query.contains(p) || f.replace.is_some_and(|r| r.contains(p));
        }
        let (Some(group), Some(hit)) = (self.any_group(g), self.hits.group(g)) else {
            return false;
        };
        if group.active_tab().is_some() {
            return hit.text.contains(p)
                && !hit.merge_buttons.iter().any(|(r, _, _)| r.contains(p))
                && !hit.blame_hash.as_ref().is_some_and(|(r, _)| r.contains(p));
        }
        match (&hit.diff, group.active_diff()) {
            (Some(d), Some(_)) => {
                d.rows.contains(p)
                    && !d.buttons.iter().chain(&d.reverts).any(|(r, _)| r.contains(p))
                    && !d.moves.iter().any(|(r, _, _)| r.contains(p))
                    && !d.blocks.iter().any(|b| b.rect.contains(p))
                    && !hit.blame_hash.as_ref().is_some_and(|(r, _)| r.contains(p))
                    && !d.comment.is_some_and(|r| r.contains(p))
                    && hit.scrollbar.is_none_or(|s| !s.track.contains(p))
            }
            _ => false,
        }
    }

    /// The run a mouse event over a shell or task tab goes to, and the screen area its cells are
    /// in: `Hit::Editor(g)` with a shell tab active there, or `Hit::Panel` showing a task run.
    pub(super) fn terminal_run(&self, hit: Hit) -> Option<(&Run, Rect)> {
        match hit {
            Hit::Editor(g) => Some((&self.any_group(g)?.active_shell()?.run, self.hits.group(g)?.editor)),
            Hit::Panel => match self.ui.panel_tab {
                PanelTab::Task(id) => Some((self.tasks.get(id)?, task_area(self.hits.regions.panel?))),
                _ => None,
            },
            _ => None,
        }
    }

    /// The byte offset under screen column `x` in a field: mapped through its draw-time scroll;
    /// a pointer past either end (a drag) maps past the visible text, so the field scrolls.
    pub(super) fn field_position(&self, target: FieldTarget, x: u16) -> Option<usize> {
        let (rect, scroll) = field_geometry(&self.hits, target)?;
        let field = self.field_ref(target)?;
        (rect.width > 0).then(|| field_at(field, rect, scroll, x))
    }

    /// Whether `at` is on one of the panel's section dividers (the pointer shows a resize).
    pub(super) fn review_divider_at(&self, at: Position) -> bool {
        self.hits
            .review
            .as_ref()
            .is_some_and(|h| h.dividers.iter().any(|d| d.0.contains(at)))
    }

    /// The area a run's screen is drawn in (a task tab, or a group's shell tab), as drawn.
    pub(super) fn terminal_area(&self, id: crate::tasks::RunId) -> Option<Rect> {
        if let PanelTab::Task(t) = self.ui.panel_tab
            && t == id
            && self.tasks.get(id).is_some()
        {
            return Some(task_area(self.hits.regions.panel?));
        }
        let g = self.hits.groups.iter().map(|h| h.id).find(|g| {
            self.any_group(*g)
                .and_then(|g| g.active_shell())
                .is_some_and(|s| s.run.id == id)
        })?;
        Some(self.hits.group(g)?.editor)
    }

    fn editor_hit(&mut self, g: GroupId, x: u16, y: u16) -> EditorHit {
        let p = Position { x, y };
        let (kind_text, kind_diff, kind_hex, kind_md, shell) = match self.any_group(g) {
            Some(group) => (
                group.active_tab().is_some(),
                group.active_diff().is_some(),
                group.active_hex().is_some(),
                group.active_markdown().is_some(),
                group.active_shell().is_some(),
            ),
            None => (false, false, false, false, false),
        };
        let hit = self.hits.group(g);
        let mut special = Special::None;
        if let Some(h) = hit {
            if let Some((_, id)) = h.blame_hash.as_ref().filter(|(r, _)| r.contains(p)) {
                special = Special::BlameHash(id.clone());
            } else if let Some(&(_, button, start)) = h.merge_buttons.iter().find(|(r, _, _)| r.contains(p)) {
                special = Special::Merge(button, start);
            }
        }
        if let Some((group, rect)) = self.code_actions.bulb_hit
            && rect.contains(p)
            && kind_text
            && special == Special::None
        {
            special = Special::Bulb(group);
        }
        let view = if shell {
            match hit {
                Some(h) => ViewPoint::Terminal(term_point(h.editor, x, y)),
                None => ViewPoint::None,
            }
        } else if kind_text {
            ViewPoint::Text(self.text_point(g, x, y, false))
        } else if kind_diff {
            self.diff_point(g, x, y)
        } else if kind_hex {
            match hit {
                Some(h) => hex_point_in(h.hex.as_ref(), h.text, x, y),
                None => ViewPoint::None,
            }
        } else if kind_md {
            ViewPoint::Markdown(hit.filter(|h| h.text.contains(p)).map(|h| rel_cell(h.text, x, y)))
        } else {
            ViewPoint::None
        };
        EditorHit {
            group: g,
            view,
            special,
        }
    }

    fn diff_point(&self, g: GroupId, x: u16, y: u16) -> ViewPoint {
        match (
            self.hits.group(g).and_then(|h| h.diff.as_ref()),
            self.any_group(g).and_then(|g| g.active_diff()),
        ) {
            (Some(h), Some(_)) => diff_point_in(h, x, y),
            _ => ViewPoint::None,
        }
    }

    /// A screen cell in group `g`'s text area as a place in its active text tab. While wrapping,
    /// a screen row is a row of some line, so the byte comes from that row's break points
    /// (`wrap::Layout`), not from the line's whole unwrapped width; a cell in a continuation row's
    /// indentation lands at the row's first byte. With `clamp`, points outside the text area
    /// (while dragging) are pulled to its edge; else a pointer outside gives `None`, except left
    /// of the text, which means its first column.
    pub(super) fn text_point(&mut self, g: GroupId, x: u16, y: u16, clamp: bool) -> Option<TextPoint> {
        let text = self.hits.group(g)?.text;
        let settings = self.settings.clone();
        // Either area's group (a field borrow: the buffer is borrowed too).
        let groups = if crate::group::is_terminal_group(g) {
            &mut self.terminals
        } else {
            &mut self.groups
        };
        let tab = groups.get_mut(g)?.active_tab_mut()?;
        let buf = self.buffers.get(tab.buffer)?;
        let tab_width = settings.for_buffer(buf).tab_width;
        text_point_at(&buf.rope, &mut tab.view, text, x, y, clamp, tab_width)
    }

    /// What the pointer at (`x`, `y`) needs from the drag in progress.
    pub(super) fn drag_point(&mut self, x: u16, y: u16) -> DragPoint {
        let Some(drag) = self.drag.clone() else {
            return DragPoint::None;
        };
        match drag {
            Drag::SideBorder => match self.hits.regions.side {
                Some(side) => DragPoint::SideWidth((x + 1).saturating_sub(side.x)),
                None => DragPoint::None,
            },
            Drag::PanelBorder => DragPoint::PanelBorder {
                row: y,
                terminal_top: self.hits.regions.terminal.map(|t| t.y),
            },
            Drag::TerminalBorder => DragPoint::TerminalBorder {
                row: y,
                bottom: self.status_row(),
            },
            Drag::Divider(id) => self
                .hits
                .dividers
                .iter()
                .find(|d| d.id == id)
                .map_or(DragPoint::None, |d| DragPoint::Divider(d.ratio_at(x, y))),
            Drag::Text { .. } | Drag::AddedText { .. } | Drag::Column => {
                DragPoint::Text(self.text_point(self.groups.active, x, y, true))
            }
            Drag::ScrollBar { target, .. } => match self.hits.scrollbar(target) {
                Some(hit) => match target {
                    ScrollTarget::Columns(_) => DragPoint::ScrollBar {
                        along: i32::from(x) - i32::from(hit.track.x),
                        len: hit.track.width,
                    },
                    _ => DragPoint::ScrollBar {
                        along: i32::from(y) - i32::from(hit.track.y),
                        len: hit.track.height,
                    },
                },
                None => DragPoint::None,
            },
            Drag::Explorer(_) => DragPoint::Target(Box::new(self.mouse_target(x, y, MouseEventKind::Moved))),
            Drag::HistoryDivider | Drag::FileHistoryDivider => match self.hits.regions.side {
                Some(side) => {
                    let bottom = side.y + side.height;
                    DragPoint::SideSection {
                        to_bottom: bottom.saturating_sub(y),
                        body: bottom.saturating_sub(side.y + 2),
                    }
                }
                None => DragPoint::None,
            },
            Drag::ReviewDivider(_) => match self.hits.review.as_ref().map(|h| h.body) {
                Some(body) => DragPoint::ReviewSection {
                    to_bottom: (body.y + body.height).saturating_sub(y),
                    body: body.height,
                },
                None => DragPoint::None,
            },
            Drag::Hex(g) => match self.hits.group(g) {
                Some(h) => DragPoint::Hex(rel_cell(h.text, x, y)),
                None => DragPoint::None,
            },
            Drag::Markdown(g) => match self.hits.group(g) {
                Some(h) => DragPoint::Markdown(rel_cell(h.text, x, y)),
                None => DragPoint::None,
            },
            Drag::Diff(g) => match self.hits.group(g).and_then(|h| h.diff.as_ref()) {
                Some(h) => DragPoint::Diff(diff_cell(h, x, y)),
                None => DragPoint::None,
            },
            Drag::Terminal { run, .. } | Drag::Report { run, .. } => match self.terminal_area(run) {
                Some(area) => DragPoint::Terminal(term_point(area, x, y)),
                None => DragPoint::None,
            },
            Drag::Field(target) => match self.field_position(target, x) {
                Some(at) => DragPoint::Field(at),
                None => DragPoint::None,
            },
            Drag::Tab(d) => DragPoint::Tab(self.tab_drop_at(d.from, d.index, x, y)),
            Drag::Press { target, .. } => {
                let term = match &target {
                    MouseTarget::Editor(e) if matches!(e.view, ViewPoint::Terminal(_)) => {
                        self.hits.group(e.group).map(|h| term_point(h.editor, x, y))
                    }
                    _ => None,
                };
                let bar_width = match &target {
                    MouseTarget::Tab(g, _)
                    | MouseTarget::TabClose(g, _)
                    | MouseTarget::TabArrow(g, _)
                    | MouseTarget::NewTab(g)
                    | MouseTarget::TabBar(g) => self
                        .hits
                        .group(*g)
                        .and_then(|h| h.tab_arrows.as_ref().map(|a| a.forward.end.saturating_sub(h.tab_bar.x))),
                    _ => None,
                };
                DragPoint::Pointer {
                    at: (x, y),
                    term,
                    bar_width,
                }
            }
        }
    }

    /// Where a tab dragged out of `from` and dropped at (`x`, `y`) would land: a gap in the tab bar
    /// under the pointer, or a group's editor (on an edge band, or its centre). Anywhere else (a
    /// divider, the side panel, the status bar, a group `can_dock` refuses) there is no target.
    pub(super) fn tab_drop_at(&self, from: GroupId, index: usize, x: u16, y: u16) -> Option<TabDrop> {
        let shell = self
            .any_group(from)
            .is_some_and(|g| matches!(g.tabs.get(index), Some(Tab::Shell(_))));
        if shell && !self.ui.terminal_visible && self.hits.terminal_strip.is_some_and(|r| r.contains(Position { x, y }))
        {
            return Some(TabDrop::TerminalStrip);
        }
        let areas = self.hits.groups.iter().map(|g| DropArea {
            id: g.id,
            bar: g.tab_bar,
            tabs: &g.tabs,
            editor: g.editor,
        });
        drop_in_areas(areas, from, shell, x, y)
    }
}

/// The list row (`top` + its offset in `rows`) at screen row `y`.
fn list_row(rows: Rect, top: usize, y: u16) -> Option<usize> {
    (y >= rows.y && y < rows.y + rows.height).then(|| top + (y - rows.y) as usize)
}

pub(super) fn field_geometry(hits: &HitMap, target: FieldTarget) -> Option<(Rect, usize)> {
    match target {
        FieldTarget::Find(Field::Find) => {
            let hit = hits.find.as_ref()?;
            Some((hit.query, hit.query_scroll))
        }
        FieldTarget::Find(Field::Replace) => {
            let hit = hits.find.as_ref()?;
            Some((hit.replace?, hit.replace_scroll))
        }
        FieldTarget::Search(Input::Replace) => {
            let hit = hits.search.as_ref()?;
            Some((hit.replace, hit.replace_scroll))
        }
        FieldTarget::Search(input) => {
            let hit = hits.search.as_ref()?;
            let i = match input {
                Input::Query => 0,
                Input::Include => 1,
                Input::Exclude => 2,
                // Handled above (its rect is `replace`, not in `inputs`).
                Input::Replace => return None,
            };
            Some((hit.inputs[i], hit.input_scrolls[i]))
        }
        FieldTarget::Palette => {
            let hit = hits.palette.as_ref()?;
            Some((hit.input, hit.input_scroll))
        }
    }
}

/// A screen cell in a view's text area `text` as a place in its text (see `App::text_point`).
pub(super) fn text_point_at(
    rope: &ropey::Rope,
    view: &mut crate::view::View,
    text: Rect,
    x: u16,
    y: u16,
    clamp: bool,
    tab_width: usize,
) -> Option<TextPoint> {
    if text.width == 0 || text.height == 0 {
        return None;
    }
    let in_text = text.contains(Position { x, y });
    let marker_col = text.x != 0 && x + 1 == text.x;
    let (x, y) = if clamp {
        (
            x.clamp(text.x, text.x + text.width - 1),
            y.clamp(text.y, text.y + text.height - 1),
        )
    } else {
        (x.max(text.x), y)
    };
    if y < text.y || y >= text.y + text.height {
        return None;
    }
    let (dx, dy) = ((x - text.x) as usize, (y - text.y) as usize);
    if !view.wrapping || view.width == 0 {
        let raw = view.top_line() + dy;
        let past_end = raw >= pos::line_count(rope);
        let line = raw.min(pos::line_count(rope) - 1);
        let col = DisplayCol(view.left_col + dx);
        let at = pos::byte_at_col(rope, line, col, tab_width);
        let l = pos::Line::new(rope, line);
        let end_col = l.col(l.end(), tab_width);
        return Some(TextPoint {
            line,
            at,
            col,
            in_text,
            over: col < end_col,
            at_end: col == end_col,
            past_end,
            first_row: true,
            marker_col,
        });
    }
    let (revision, width) = (view.revision, view.width);
    let (top, top_row) = (view.top_line(), view.top_row());
    let (line, sub) = view.rows_down(rope, top, top_row, dy);
    let layout = view.wrap.layout(rope, revision, line, width, tab_width);
    let sub = sub.min(layout.len() - 1);
    let within = DisplayCol(dx.saturating_sub(layout.rows()[sub].col.0));
    let at = ByteIdx(pos::line_start(rope, line).0 + layout.byte_at(sub, within).0);
    // Past the row's last grapheme: keep the cell's distance from the text, so a box's corner
    // can lie beyond the line's end (the unwrapped mapping's column).
    let row_width = layout.row_width(sub);
    let extra = within.0.saturating_sub(row_width.0);
    let col = DisplayCol(pos::display_col(rope, at, tab_width).0 + extra);
    Some(TextPoint {
        line,
        at,
        col,
        in_text,
        over: within < row_width,
        at_end: within == row_width,
        past_end: false,
        first_row: sub == 0,
        marker_col,
    })
}

/// The diff view's point under cell (`x`, `y`) given what the last draw laid out (`hit`, in the
/// same cells as the pointer): the header and row buttons, a thread block, the rows' cell. Shared
/// by the terminal's `HitMap` and jed-gui's `DiffRows`.
pub(super) fn diff_point_in(h: &crate::layout::DiffHit, x: u16, y: u16) -> ViewPoint {
    let p = Position { x, y };
    let part = if h.open_file.is_some_and(|r| r.contains(p)) {
        DiffPart::OpenFile
    } else if h.comment.is_some_and(|r| r.contains(p)) {
        DiffPart::Comment
    } else if h.open_version.is_some_and(|r| r.contains(p)) {
        DiffPart::OpenVersion
    } else if h.restore.is_some_and(|r| r.contains(p)) {
        DiffPart::Restore
    } else if let Some(b) = h.blocks.iter().find(|b| b.rect.contains(p)) {
        DiffPart::Block(BlockPoint {
            thread: b.thread,
            rel: b.first + (y - b.rect.y) as usize,
            x: x.saturating_sub(b.rect.x) as usize,
            width: b.rect.width,
            on_toggle: b.toggle.is_some_and(|r| r.contains(p)),
        })
    } else {
        DiffPart::None
    };
    ViewPoint::Diff(DiffPoint {
        part,
        button: h.buttons.iter().find(|(r, _)| r.contains(p)).map(|(_, k)| *k),
        revert: h.reverts.iter().find(|(r, _)| r.contains(p)).map(|(_, k)| *k),
        apply: h
            .moves
            .iter()
            .find(|(r, _, _)| r.contains(p))
            .map(|(_, k, right)| (*k, *right)),
        cell: h.rows.contains(p).then(|| diff_cell(h, x, y)),
    })
}

/// The part of a hex tab under cell (`x`, `y`): `panel` is the inspector's hit data and `text`
/// the byte rows' rect, in one coordinate space with the point.
pub(super) fn hex_point_in(panel: Option<&crate::layout::HexHit>, text: Rect, x: u16, y: u16) -> ViewPoint {
    let p = Position { x, y };
    let part = match panel {
        Some(panel) => {
            if let Some((_, kind)) = panel.follow.iter().find(|(r, _)| r.contains(p)) {
                HexPart::Follow(*kind)
            } else if panel.toggle.contains(p) {
                HexPart::Toggle
            } else if let Some((_, kind)) = panel.rows.iter().find(|(r, _)| r.contains(p)) {
                HexPart::Row(*kind)
            } else {
                HexPart::None
            }
        }
        None => HexPart::None,
    };
    ViewPoint::Hex(HexPoint {
        part,
        offset: panel.map_or(0, |h| h.offset),
        cell: text.contains(p).then(|| rel_cell(text, x, y)),
    })
}

/// A pointer cell in a diff view's rows (clamped into them vertically).
pub(super) fn diff_cell(h: &crate::layout::DiffHit, x: u16, y: u16) -> DiffCell {
    let row = (y.clamp(h.rows.y, (h.rows.y + h.rows.height).saturating_sub(1)) - h.rows.y) as usize;
    DiffCell {
        row,
        dx: [x.saturating_sub(h.text_x[0]), x.saturating_sub(h.text_x[1])],
        right_of_divider: h.divider.is_some_and(|d| x > d),
        in_right_text: x >= h.text_x[1],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column,
            row,
            modifiers: crossterm::event::KeyModifiers::NONE,
        }
    }

    #[test]
    fn the_resolver_counts_a_left_press_and_only_a_left_press() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::milestone_tests::test_app(dir.path(), crate::buffer::Buffer::from_str(""));
        let left = |column, row| event(MouseEventKind::Down(MouseButton::Left), column, row);
        assert_eq!(app.mouse_action(&left(4, 2)).click_count, 1);
        assert_eq!(app.mouse_action(&left(4, 2)).click_count, 2, "the same cell, quickly");
        // Other buttons and event kinds are no click of jed's.
        assert_eq!(
            app.mouse_action(&event(MouseEventKind::Drag(MouseButton::Left), 4, 2))
                .click_count,
            0
        );
        assert_eq!(
            app.mouse_action(&event(MouseEventKind::Down(MouseButton::Middle), 4, 2))
                .click_count,
            0
        );
        // A press on another cell starts the count again.
        assert_eq!(app.mouse_action(&left(9, 5)).click_count, 1);
    }
}
