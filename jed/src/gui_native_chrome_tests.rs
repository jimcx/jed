//! gui_native_chrome tests: the tab bar model, the split trees' identity and the per-group
//! content layout, and (shared with the other GUI model tests) a cell frame built from those new
//! seams. The pixel layout is jed-gui's (`jed-gui/src/gui_tests.rs`); the terminal UI's cell
//! layout stays `SplitTree::layout`.

use ratatui::layout::{Position, Rect};

use crate::app::{App, EditorPopups, GroupContent, GroupContentFrame, GroupLayouts, PopupArea};
use crate::layout::{CellRect, Divider, GroupId, bar_and_rest};
use crate::mouse_target::{DragPoint, FindPart, MouseAction, MouseTarget, Special};
use crate::tab_bar::{TabBar, tab_bar};

/// One group as a cell frame: its tab bar (the TUI's cells), its content area, and what
/// `group_content` laid out (cells local to the content area).
#[derive(Debug)]
pub(crate) struct TestGroup {
    pub id: GroupId,
    pub active: bool,
    pub bar: Rect,
    pub editor: Rect,
    pub tab_bar: TabBar,
    pub content: GroupContent,
    pub frame: Option<GroupContentFrame>,
    pub shade: Option<Rect>,
    pub banner: Option<crate::disk::BannerView>,
    /// A shell tab's screen area (local cells).
    pub shell: Option<CellRect>,
}

/// The find widget in the cell frame: its content and the cells the TUI lays it out in.
#[derive(Debug, Clone)]
pub(crate) struct FindFrame {
    pub view: crate::find_rows::FindView,
    pub cells: crate::find_rows::FindCells,
}

impl std::ops::Deref for FindFrame {
    type Target = crate::find_rows::FindCells;
    fn deref(&self) -> &Self::Target {
        &self.cells
    }
}

/// A workspace laid out in cells through the new seams, for the model tests that need the
/// terminal UI's cell geometry (the GUI's pixels are its own).
#[derive(Debug)]
pub(crate) struct TestFrame {
    pub groups: Vec<TestGroup>,
    pub dividers: Vec<Divider>,
    pub layouts: GroupLayouts,
    pub popups: EditorPopups,
    pub find: Option<FindFrame>,
}

impl TestFrame {
    pub fn group(&self, id: GroupId) -> Option<&TestGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn group_at(&self, (x, y): (u16, u16)) -> Option<&TestGroup> {
        self.groups.iter().find(|g| g.editor.contains(Position { x, y }))
    }

    /// The target under cell (`x`, `y`), as the old cell resolver did: a popup, a divider, a
    /// tab / its close / the bar / an arrow / `+`, a banner, a bar, or a group's content (through
    /// `group_content_target`).
    pub fn target(&self, app: &mut App, field_at: Option<usize>, x: i32, y: i32) -> MouseTarget {
        if app.prompt.is_some() || x < 0 || y < 0 {
            return MouseTarget::Nothing;
        }
        let (px, py) = (
            x.clamp(0, i32::from(u16::MAX)) as u16,
            y.clamp(0, i32::from(u16::MAX)) as u16,
        );
        let at = Position { x: px, y: py };
        if let Some(d) = self.dividers.iter().find(|d| d.rect.contains(at)) {
            return MouseTarget::Divider(d.id());
        }
        for g in &self.groups {
            if g.bar.contains(at) {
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
        }
        let under = self.under(app, at);
        let Some(find) = self.find.as_ref().filter(|_| app.find.visible) else {
            return under;
        };
        if !find.rect.contains(at) {
            return under;
        };
        let part = if let Some(i) = find.toggles.iter().position(|t| t.contains(at)) {
            FindPart::Toggle(i)
        } else if let Some(field) = find.field_at(at.x, at.y) {
            FindPart::Input(field, field_at.unwrap_or(0))
        } else {
            FindPart::Row(match find.replace {
                Some(r) if py == r.y => crate::find::Field::Replace,
                _ => crate::find::Field::Find,
            })
        };
        MouseTarget::Find {
            part,
            under: Box::new(under),
        }
    }

    /// `target` without the find widget.
    fn under(&self, app: &mut App, at: Position) -> MouseTarget {
        let (px, py) = (at.x, at.y);
        for g in &self.groups {
            if let Some(b) = g.banner.as_ref().filter(|b| b.hit.row.contains(at)) {
                let action = b.hit.actions.iter().find(|(r, _)| r.contains(at)).map(|(_, a)| *a);
                return MouseTarget::Banner(g.id, action);
            }
            let (ex, ey) = (px as i32 - i32::from(g.editor.x), py as i32 - i32::from(g.editor.y));
            let local = Position {
                x: ex.max(0) as u16,
                y: ey.max(0) as u16,
            };
            if let Some(b) = self.layouts.get(g.id).and_then(|h| h.bars.as_ref()) {
                if let Some(v) = b.vertical.as_ref().filter(|v| v.hit.track.contains(local)) {
                    return crate::app::bar_target(v.target, v.hit, local.x, local.y);
                }
                if let Some(v) = b.horizontal.as_ref().filter(|v| v.hit.track.contains(local)) {
                    return crate::app::bar_target(v.target, v.hit, local.x, local.y);
                }
                if b.vertical.as_ref().is_some_and(|v| v.area.contains(local))
                    || b.horizontal.as_ref().is_some_and(|v| v.area.contains(local))
                    || b.marks.as_ref().is_some_and(|m| m.area.contains(local))
                {
                    return MouseTarget::Nothing;
                }
            }
            if g.editor.contains(at) {
                let mut target = app.group_content_target(g.id, self.layouts.get(g.id), ex, ey);
                if let MouseTarget::Editor(hit) = &mut target
                    && let Some(group) = app.bulb_at(&self.popups, px, py)
                {
                    hit.special = Special::Bulb(group);
                }
                return target;
            }
        }
        MouseTarget::Nothing
    }

    /// Builds the editor popups from the laid-out groups (for the popup tests).
    pub fn fill_popups(&mut self, app: &mut App) -> &EditorPopups {
        let areas: Vec<PopupArea> = self
            .groups
            .iter()
            .filter_map(|g| {
                let frame = g.frame.as_ref()?;
                let hit = frame.layout.as_ref()?.hit.clone();
                Some(PopupArea {
                    group: g.id,
                    content: frame.content,
                    editor: CellRect::from(g.editor),
                    hit,
                })
            })
            .collect();
        self.popups = app.fill_popups(&areas);
        &self.popups
    }

    /// A pointer event at cell (`x`, `y`), with the drag point the drag in progress resolves to
    /// (a divider's ratio, a bar's thumb, a text / diff / hex / shell cell).
    pub fn act(&self, app: &mut App, kind: crossterm::event::MouseEventKind, x: i32, y: i32) {
        let point = self.auto_point(app, x, y);
        self.act_point(app, kind, x, y, point, None);
    }

    /// The drag point for a drag in progress at cell (`x`, `y`), resolved through the new seams.
    fn auto_point(&self, app: &mut App, x: i32, y: i32) -> DragPoint {
        use crate::app::Drag;
        let Some(drag) = app.dragging() else {
            return DragPoint::None;
        };
        match drag {
            Drag::Divider(id) => self
                .dividers
                .iter()
                .find(|d| d.id() == *id)
                .map_or(DragPoint::None, |d| {
                    DragPoint::Divider(d.ratio_at(
                        x.clamp(0, i32::from(u16::MAX)) as u16,
                        y.clamp(0, i32::from(u16::MAX)) as u16,
                    ))
                }),
            Drag::ScrollBar { target, .. } => {
                let target = *target;
                let group = match target {
                    crate::layout::ScrollTarget::Group(g) | crate::layout::ScrollTarget::Columns(g) => g,
                    _ => return DragPoint::None,
                };
                let Some(g) = self.group(group) else {
                    return DragPoint::None;
                };
                let Some(bar) = self
                    .layouts
                    .get(group)
                    .and_then(|h| h.bars.as_ref())
                    .and_then(|b| b.bar(target))
                else {
                    return DragPoint::None;
                };
                if matches!(target, crate::layout::ScrollTarget::Columns(_)) {
                    DragPoint::ScrollBar {
                        along: x - i32::from(g.editor.x) - i32::from(bar.hit.track.x),
                        len: bar.hit.track.width,
                    }
                } else {
                    DragPoint::ScrollBar {
                        along: y - i32::from(g.editor.y) - i32::from(bar.hit.track.y),
                        len: bar.hit.track.height,
                    }
                }
            }
            Drag::Tab(_) => DragPoint::Tab(None),
            Drag::Field(_) => DragPoint::Field(0),
            Drag::Text { .. } | Drag::AddedText { .. } | Drag::Column => {
                let id = app.groups.active;
                match self.group(id) {
                    Some(g) => app.content_drag_point(
                        id,
                        self.layouts.get(id),
                        x - i32::from(g.editor.x),
                        y - i32::from(g.editor.y),
                    ),
                    None => DragPoint::None,
                }
            }
            Drag::Diff(id) | Drag::Hex(id) => match self.group(*id) {
                Some(g) => app.content_drag_point(
                    *id,
                    self.layouts.get(*id),
                    x - i32::from(g.editor.x),
                    y - i32::from(g.editor.y),
                ),
                None => DragPoint::None,
            },
            Drag::Terminal { run, .. } | Drag::Report { run } => {
                match app.shell_group(*run).and_then(|id| self.group(id)) {
                    Some(g) => {
                        let id = g.id;
                        app.content_drag_point(
                            id,
                            self.layouts.get(id),
                            x - i32::from(g.editor.x),
                            y - i32::from(g.editor.y),
                        )
                    }
                    None => DragPoint::None,
                }
            }
            _ => DragPoint::None,
        }
    }

    /// `act`, with the drag point the drag in progress resolves to (and, in a find input, the
    /// byte offset the frontend measured).
    pub fn act_point(
        &self,
        app: &mut App,
        kind: crossterm::event::MouseEventKind,
        x: i32,
        y: i32,
        point: DragPoint,
        field_at: Option<usize>,
    ) {
        let target = self.target(app, field_at, x, y);
        let fallback = self
            .group_at((
                x.clamp(0, i32::from(u16::MAX)) as u16,
                y.clamp(0, i32::from(u16::MAX)) as u16,
            ))
            .map(|g| g.id);
        app.workspace_mouse(target, point, MouseAction::new(kind.into(), 0), fallback);
    }

    pub fn click(&self, app: &mut App, x: i32, y: i32) {
        use crossterm::event::{MouseButton, MouseEventKind};
        self.act(app, MouseEventKind::Down(MouseButton::Left), x, y);
        self.act(app, MouseEventKind::Up(MouseButton::Left), x, y);
    }
}

/// A banner view whose cells are moved by (`dx`, `dy`).
fn offset_banner(mut b: crate::disk::BannerView, dx: u16, dy: u16) -> crate::disk::BannerView {
    b.hit.row.x += dx;
    b.hit.row.y += dy;
    for (r, _) in &mut b.hit.actions {
        r.x += dx;
        r.y += dy;
    }
    b
}

/// A find view's cells moved by (`dx`, `dy`), for the cell-frame tests.
#[allow(dead_code)]
fn offset_find(mut v: crate::find_rows::FindCells, dx: u16, dy: u16) -> crate::find_rows::FindCells {
    let at = |r: &mut Rect| {
        r.x += dx;
        r.y += dy;
    };
    at(&mut v.rect);
    at(&mut v.query);
    if let Some(r) = &mut v.replace {
        at(r);
    }
    for t in &mut v.toggles {
        at(t);
    }
    v.count_at = (v.count_at.0 + dx, v.count_at.1 + dy);
    if let Some((_, row)) = &mut v.error {
        *row += dy;
    }
    v
}

/// Lays a scratch workspace out in `cols` x `rows` cells through the new seams: the split tree's
/// cell layout, each group's content through `group_content`, and its tab bar through
/// `tab_bar` (the TUI's cells).
pub(crate) fn test_frame(app: &mut App, cols: u16, rows: u16) -> TestFrame {
    let (cells, dividers) = app.groups.tree.layout(Rect::new(0, 0, cols, rows));
    let metrics = app.tab_metrics();
    let ids = (app.groups.len() >= 2).then(|| app.groups.ids());
    let mut groups = Vec::new();
    let mut layouts = GroupLayouts::default();
    let mut find = None;
    for (id, rect) in cells {
        let (bar, area) = bar_and_rest(rect, metrics, app.settings.tabs_at_bottom);
        let active = id == app.groups.active;
        let pad = crate::find_rows::pad(app, area);
        let frame = app.group_content(id, area.width, area.height, pad);
        if let Some(l) = frame.as_ref().and_then(|f| f.layout.as_ref()) {
            layouts.push(l.hit.clone());
        }
        let content = frame
            .as_ref()
            .map(|f| f.content)
            .or_else(|| app.group_content_kind(id))
            .unwrap_or(GroupContent::Splash);
        // The banner is local to the content area: move it into window cells as the old cell
        // frame had it. The find widget's cells come from its content at the area's top right.
        let shell = frame.as_ref().and_then(|f| f.layout.as_ref()).and_then(|l| l.hit.shell);
        let banner = frame
            .as_ref()
            .and_then(|f| f.banner.clone())
            .map(|b| offset_banner(b, area.x, area.y));
        let view = frame.as_ref().and_then(|f| f.find.clone()).map(|v| {
            let cells = crate::find_rows::find_cells(&v, area);
            FindFrame { view: v, cells }
        });
        let editor = frame.as_ref().map_or(area, |f| {
            Rect::new(
                area.x + f.editor.x,
                area.y + f.editor.y,
                f.editor.width,
                f.editor.height,
            )
        });
        if active {
            find = view.clone();
        }
        let drop = app.tab_drop_in(id);
        let lifted = app.tab_lifted_in(id);
        let number = ids
            .as_ref()
            .and_then(|ids| ids.iter().position(|&g| g == id))
            .map(|i| (i + 1).to_string());
        let Some(group) = app.groups.get_mut(id) else {
            continue;
        };
        let tab_bar = tab_bar(bar, group, &app.buffers, active, drop, number, &metrics, lifted);
        let shade = app.tab_drop_shade(id, area);
        groups.push(TestGroup {
            id,
            active,
            bar,
            editor,
            tab_bar,
            content,
            frame,
            shade,
            banner,
            shell,
        });
    }
    TestFrame {
        groups,
        dividers,
        layouts,
        popups: EditorPopups::default(),
        find,
    }
}

/// The terminal area laid out in cells through the new seams: its top row is the border; the
/// groups below it carry their `TERMINAL_KEYS` label and their shell content.
#[derive(Debug)]
pub(crate) struct TestTerminal {
    pub groups: Vec<TestGroup>,
    pub dividers: Vec<Divider>,
    pub size: (u16, u16),
    pub layouts: GroupLayouts,
}

impl TestTerminal {
    pub fn group(&self, id: GroupId) -> Option<&TestGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// The target under the area-local cell (`x`, `y`).
    pub fn target(&self, app: &mut App, x: i32, y: i32) -> MouseTarget {
        if app.prompt.is_some() || x < 0 || y < 0 {
            return MouseTarget::Nothing;
        }
        let (px, py) = (
            x.clamp(0, i32::from(u16::MAX)) as u16,
            y.clamp(0, i32::from(u16::MAX)) as u16,
        );
        let at = Position { x: px, y: py };
        if py == 0 {
            return MouseTarget::TerminalBorder;
        }
        if let Some(d) = self.dividers.iter().find(|d| d.rect.contains(at)) {
            return MouseTarget::Divider(d.id());
        }
        for g in &self.groups {
            if g.bar.contains(at) {
                let hit = &g.tab_bar.hit;
                if let Some(t) = hit.tabs.iter().find(|t| (t.close_x0..t.close_x1).contains(&px)) {
                    return MouseTarget::TabClose(g.id, t.index);
                }
                if let Some(t) = hit.tabs.iter().find(|t| (t.x0..t.x1).contains(&px)) {
                    return MouseTarget::Tab(g.id, t.index);
                }
                return MouseTarget::TabBar(g.id);
            }
            if g.editor.contains(at) {
                let (ex, ey) = (px as i32 - i32::from(g.editor.x), py as i32 - i32::from(g.editor.y));
                return app.group_content_target(g.id, self.layouts.get(g.id), ex, ey);
            }
        }
        MouseTarget::Nothing
    }
}

/// Lays the terminal area of `cols` x `rows` cells out for the model tests.
pub(crate) fn test_terminal(app: &mut App, cols: u16, rows: u16) -> TestTerminal {
    let rest = Rect::new(0, 1, cols, rows.saturating_sub(1));
    let (cells, mut dividers) = app.terminals.tree.layout(rest);
    for d in &mut dividers {
        d.terminal = true;
    }
    let metrics = app.tab_metrics();
    let ids = (app.terminals.len() >= 2).then(|| app.terminals.ids());
    let mut groups = Vec::new();
    let mut layouts = GroupLayouts::default();
    for (id, rect) in cells {
        let (bar, area) = bar_and_rest(rect, metrics, app.settings.tabs_at_bottom);
        let active = id == app.terminals.active;
        let frame = app.group_content(id, area.width, area.height, 0);
        let shell = frame.as_ref().and_then(|f| f.layout.as_ref()).and_then(|l| l.hit.shell);
        if let Some(l) = frame.as_ref().and_then(|f| f.layout.as_ref()) {
            layouts.push(l.hit.clone());
        }
        let content = frame
            .as_ref()
            .map(|f| f.content)
            .or_else(|| app.group_content_kind(id))
            .unwrap_or(GroupContent::Splash);
        let number = ids
            .as_ref()
            .and_then(|ids| ids.iter().position(|&g| g == id))
            .and_then(|i| crate::tab_bar::TERMINAL_KEYS.get(i))
            .map(|c| c.to_string());
        let drop = app.tab_drop_in(id);
        let lifted = app.tab_lifted_in(id);
        let Some(group) = app.terminals.get_mut(id) else {
            continue;
        };
        let tab_bar = tab_bar(bar, group, &app.buffers, active, drop, number, &metrics, lifted);
        groups.push(TestGroup {
            id,
            active,
            bar,
            editor: area,
            tab_bar,
            content,
            frame,
            shade: None,
            banner: None,
            shell,
        });
    }
    TestTerminal {
        groups,
        dividers,
        size: (cols, rows),
        layouts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tab bar model lists the tabs in order with their ids, titles, dirty marks and the
    /// active one; a shared title shows the parent folder as its description, a unique one none.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_native_chrome_b_tab_model_lists_ids_and_descriptions() {
        let dir = tempfile::tempdir().unwrap();
        let one = dir.path().join("a/same.txt");
        let two = dir.path().join("b/same.txt");
        let three = dir.path().join("other.txt");
        std::fs::create_dir(dir.path().join("a")).unwrap();
        std::fs::create_dir(dir.path().join("b")).unwrap();
        std::fs::write(&one, "one\n").unwrap();
        std::fs::write(&two, "two\n").unwrap();
        std::fs::write(&three, "three\n").unwrap();
        let mut app = crate::Loaded::scratch(dir.path(), None).unwrap().into_app_gui();
        app.begin();
        app.test_open_file(one);
        app.test_open_file(two);
        app.test_open_file(three);
        assert!(app.settle(|a| a.groups.active_group().tabs.len() == 3).await);
        let model = app.tab_bar_model(app.groups.active).expect("the group's model");
        assert_eq!(model.tabs.len(), 3);
        assert!(
            model.tabs.iter().enumerate().all(|(i, t)| t.index == i),
            "the ids are the tabs' places: {:?}",
            model.tabs.iter().map(|t| t.index).collect::<Vec<_>>()
        );
        assert_eq!(model.tabs.iter().filter(|t| t.active).count(), 1);
        assert!(model.tabs[model.active].active, "the active flag is the active index");
        assert_eq!(
            model.tabs.iter().filter(|t| t.title == "same.txt").count(),
            2,
            "the shared title"
        );
        let unique = model
            .tabs
            .iter()
            .find(|t| t.title == "other.txt")
            .expect("the unique file");
        assert_eq!(unique.description, None, "a unique title shows none");
        let mut descriptions: Vec<_> = model
            .tabs
            .iter()
            .filter(|t| t.title == "same.txt")
            .map(|t| t.description.clone())
            .collect();
        descriptions.sort();
        assert_eq!(
            descriptions,
            [Some("a".to_string()), Some("b".to_string())],
            "a shared title shows the parent folder"
        );
    }

    /// The split tree's identity survives the cell layout: `Divider::id` names the split, and
    /// `set_ratio` by id moves it.
    #[test]
    fn gui_native_chrome_b_divider_identity_sets_the_ratio() {
        use crate::layout::{SplitDir, SplitTree};
        let mut t = SplitTree::new(0);
        assert!(t.split(0, SplitDir::Right, 1));
        let (cells, divs) = t.layout(Rect::new(0, 0, 81, 21));
        assert_eq!(cells[0].1.width, 40);
        let id = divs[0].id();
        assert_eq!(id.path, Vec::<bool>::new());
        assert!(!id.terminal);
        assert_eq!(id.dir, SplitDir::Right);
        t.set_ratio(&id, 0.25);
        assert_eq!(t.layout(Rect::new(0, 0, 81, 21)).0[0].1.width, 20);
        // A nested split's id walks its path (the right half's own split).
        t.split(1, SplitDir::Down, 2);
        let (_, divs) = t.layout(Rect::new(0, 0, 81, 21));
        let nested = divs
            .iter()
            .find(|d| d.id().path == vec![true])
            .expect("the nested split");
        let height = |t: &SplitTree| {
            t.layout(Rect::new(0, 0, 81, 21))
                .0
                .iter()
                .find(|(g, _)| *g == 1)
                .unwrap()
                .1
                .height
        };
        let before = height(&t);
        t.set_ratio(&nested.id(), 0.25);
        assert!(
            height(&t) < before,
            "the nested split's ratio moved by its path: {} from {before}",
            height(&t)
        );
    }

    /// The tree view mirrors the cell layout's splits and leaves.
    #[test]
    fn gui_native_chrome_b_tree_view_mirrors_the_layout() {
        use crate::layout::{NodeView, SplitDir, SplitTree};
        let mut t = SplitTree::new(0);
        t.split(0, SplitDir::Right, 1);
        t.split(1, SplitDir::Down, 2);
        let NodeView::Split { dir, path, a, b, .. } = t.view() else {
            panic!("a split");
        };
        assert_eq!(dir, SplitDir::Right);
        assert!(path.is_empty());
        assert!(matches!(*a, NodeView::Leaf(0)));
        let NodeView::Split { dir, path, a, b, .. } = *b else {
            panic!("a split");
        };
        assert_eq!(dir, SplitDir::Down);
        assert_eq!(path, vec![true]);
        assert!(matches!(*a, NodeView::Leaf(1)));
        assert!(matches!(*b, NodeView::Leaf(2)));
    }

    /// A group's content lays out in the cells given, with its banner and bars inside.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_native_chrome_b_group_content_is_local_and_carries_hits() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.txt");
        std::fs::write(&p, "one\ntwo\n").unwrap();
        let mut app = crate::Loaded::scratch(dir.path(), None).unwrap().into_app_gui();
        app.begin();
        app.test_open_file(p);
        assert!(app.settle(|a| a.groups.active_group().tabs.len() == 1).await);
        let g = app.groups.active;
        let frame = app.group_content(g, 40, 10, 0).expect("a text tab");
        assert_eq!(frame.content, GroupContent::Text);
        assert_eq!(frame.editor, CellRect::new(0, 0, 40, 10));
        assert_eq!(
            frame.content_area,
            CellRect::new(0, 0, 38, 10),
            "the bar and marks column"
        );
        let hit = frame.layout.as_ref().expect("rows").hit.clone();
        assert_eq!(hit.group, g);
        assert_eq!(hit.grid.rows, 10);
        // A click in the text at column 0 of the first line is byte 0.
        match app.group_content_target(g, Some(&hit), hit.grid.gutter_cols as i32, 0) {
            MouseTarget::Editor(hit) => assert_eq!(hit.group, g),
            other => panic!("{other:?}"),
        }
    }

    /// gui_native_chrome_d: the palette's content is rows and a scroll, not cells; the wheel
    /// moves `top` and the rows that follow it.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_native_chrome_d_palette_content_is_rows_and_scroll() {
        use crate::mouse_target::{MouseAction, MouseTarget, PalettePart, PointerKind};
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::Loaded::scratch(dir.path(), None).unwrap().into_app_gui();
        app.begin();
        app.test_execute(crate::command::Command::ShowCommands);
        let v = app.palette_view(crate::overlay_rows::PALETTE_ROWS).unwrap();
        assert_eq!(v.rows.len(), usize::from(crate::overlay_rows::PALETTE_ROWS));
        assert_eq!(v.top, 0);
        assert_eq!(v.rows.iter().filter(|r| r.selected).count(), 1);
        app.overlay_pointer(
            MouseTarget::Palette(PalettePart::Inside),
            Default::default(),
            MouseAction::new(PointerKind::Wheel { x: 0., y: 3. }, 0),
        );
        let v = app.palette_view(crate::overlay_rows::PALETTE_ROWS).unwrap();
        assert!(v.top > 0 && v.rows[0].index == v.top, "top {}", v.top);
    }

    /// gui_native_chrome_d: the prompt's content carries its lines and buttons and the input
    /// row; the TUI centres it in cells from the content's width.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_native_chrome_d_dialog_content_and_centred_cells() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "a\n").unwrap();
        let mut app = crate::milestone_tests::test_app(dir.path(), crate::buffer::Buffer::open(&path).unwrap());
        app.test_start();
        app.prompt = Some(crate::app::Prompt::ConfirmDelete {
            path: path.clone(),
            is_dir: false,
        });
        let v = app.dialog_view().unwrap();
        assert!(v.input.is_none());
        assert!(
            v.lines
                .last()
                .unwrap()
                .buttons()
                .any(|p| p.press == Some(crossterm::event::KeyCode::Char('C')))
        );
        let area = Rect::new(0, 0, 100, 30);
        let cells = crate::dialog_rows::dialog_cells(&v, area);
        assert_eq!(cells.rect.x, area.x + (area.width - cells.rect.width) / 2);
        assert_eq!(cells.rect.y, area.y + (area.height - cells.rect.height) / 2);

        // A name prompt's field: its row and the caret's column come from the content.
        app.test_execute(crate::command::Command::SaveAs);
        let v = app.dialog_view().unwrap();
        let field = v.input.as_ref().expect("the field");
        let cells = crate::dialog_rows::dialog_cells(&v, area);
        let input = cells.input.expect("the field's row");
        assert_eq!(input.y, cells.rect.y + 1 + field.row as u16);
        assert_eq!(
            field.cursor_col(),
            1 + field.field.text[..field.field.cursor].chars().count()
        );
    }

    /// gui_native_chrome_d: the find widget's content (inputs, toggles, count) has no rects; the
    /// TUI lays it out at the editor's top right and `pad` counts the rows it covers.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_native_chrome_d_find_content_and_cells() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "alpha beta\n").unwrap();
        let mut app = crate::milestone_tests::test_app(dir.path(), crate::buffer::Buffer::open(&path).unwrap());
        app.test_start();
        app.test_execute(crate::command::Command::OpenFind);
        app.type_text("alpha");
        let v = app.find_view().expect("the widget is open");
        assert_eq!(v.query_text.text, "alpha");
        assert!(v.replace_text.is_none() && v.error.is_none());
        let area = Rect::new(5, 3, 80, 20);
        let cells = crate::find_rows::find_cells(&v, area);
        assert_eq!(cells.rect.right(), area.right(), "at the top right");
        assert_eq!(cells.rect.y, area.y);
        assert_eq!(cells.query.y, cells.rect.y);
        assert_eq!(cells.toggles[0].y, cells.rect.y);
        // The text at the top gives the widget's rows up.
        let rows = app.group_content(app.groups.active, 40, 10, 1);
        let frame = rows.expect("a text tab");
        assert_eq!(frame.editor.y, 1, "one row of pad");
    }

    /// gui_native_chrome_d: a hover's anchor is its `ByteIdx` and that position's cell in the
    /// group; the rows are content, unwrapped.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_native_chrome_d_popup_anchor_is_the_byte_and_its_cell() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "aa\nbb\n").unwrap();
        let mut app = crate::milestone_tests::test_app(dir.path(), crate::buffer::Buffer::open(&path).unwrap());
        app.test_start();
        app.demo_hover(2);
        let mut f = test_frame(&mut app, 50, 20);
        f.fill_popups(&mut app);
        let v = f.popups.hover.as_ref().expect("the hover");
        assert_eq!(v.at, crate::buffer::pos::ByteIdx(0));
        let g = f.group(app.groups.active).unwrap();
        let gutter = f.layouts.get(g.id).unwrap().grid.gutter_cols as u16;
        assert_eq!(v.cell, (gutter, 0), "the model position's cell");
        assert_eq!(v.content.lines.len(), 2);
        assert_eq!(
            v.content.lines[0]
                .runs
                .iter()
                .map(|r| r.text.as_str())
                .collect::<String>(),
            "hover row 0"
        );
    }

    /// gui_native_chrome_e: a side-border drag from the GUI sets its pixel width (`SidePoint`'s
    /// `width_px`), leaving the TUI's cell width alone.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_native_chrome_e_side_border_drag_sets_the_gui_width_in_pixels() {
        use crate::app::SidePoint;
        use crate::mouse_target::{Button, PointerKind};
        let dir = tempfile::tempdir().unwrap();
        let mut app = crate::Loaded::scratch(dir.path(), None).unwrap().into_app_gui();
        app.begin();
        app.mouse_on(
            MouseTarget::SideBorder,
            MouseAction::new(PointerKind::Down(Button::Left), 1),
        );
        assert!(app.side_dragging());
        app.side_mouse(
            MouseTarget::Nothing,
            SidePoint::width_px(360),
            MouseAction::new(
                PointerKind::Move {
                    button: Some(Button::Left),
                },
                0,
            ),
        );
        assert_eq!(app.ui.side_gui_width, Some(360));
        assert_eq!(app.ui.side_width, 30, "the TUI's cells are untouched");
        app.side_mouse(
            MouseTarget::Nothing,
            SidePoint::width_px(360),
            MouseAction::new(PointerKind::Up(Button::Left), 0),
        );
        assert!(!app.side_dragging());
        // The cell path still resizes the TUI's `side_width`.
        app.drag_start(crate::app::Drag::SideBorder);
        app.drag_move(
            &MouseTarget::Nothing,
            DragPoint::SideWidth(44),
            MouseAction::new(
                PointerKind::Move {
                    button: Some(Button::Left),
                },
                0,
            ),
        );
        assert_eq!((app.ui.side_width, app.ui.side_gui_width), (44, Some(360)));
        assert_eq!(
            app.session_snapshot().side.gui_width,
            Some(360),
            "the GUI's pixels are what a save writes"
        );
    }

    /// gui_native_chrome_e: the Search view's matching line reaches the GUI whole (`None`): the
    /// GUI clips it in its UI font, where the TUI's cell cut trims the context before a far
    /// match.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_native_chrome_e_search_lines_are_whole_for_the_gui() {
        use crate::search_rows::{SearchRowKind, SideSearch};
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        std::fs::write(root.join("a.txt"), format!("{}foo tail\n", "x".repeat(120))).unwrap();
        let mut app = crate::Loaded::scratch(&root, None).unwrap().into_app_gui();
        app.begin();
        app.test_execute(crate::command::Command::FindInFiles);
        app.type_text("foo");
        assert!(
            app.settle(|a| {
                a.search.as_ref().is_some_and(|r| r.done && r.total == 1) && a.search_view.deadline().is_none()
            })
            .await
        );
        let line = |m: &SideSearch| {
            m.rows
                .iter()
                .find_map(|r| match &r.kind {
                    SearchRowKind::Line { cut, pieces } => {
                        Some((*cut, pieces.iter().map(|(t, _)| t.as_str()).collect::<String>()))
                    }
                    _ => None,
                })
                .expect("a matching line")
        };
        let (cut, cut_text) = line(&app.side_search(20, Some(40)));
        let (whole, whole_text) = line(&app.side_search(20, None));
        assert!(cut, "the cell cut moves the window before the match");
        assert!(!whole, "nothing is cut for the GUI");
        assert!(whole_text.ends_with("foo tail"));
        assert!(
            whole_text.len() > cut_text.len(),
            "{whole_text:?} is longer than {cut_text:?}"
        );
    }

    /// gui_native_chrome_e: the Code Review's lines reach the GUI whole too (`None`); the GUI
    /// truncates them in its UI font instead of the cell wrap.
    #[test]
    fn gui_native_chrome_e_review_lines_are_whole_for_the_gui() {
        use crate::review::ReviewState;
        use crate::review_rows::{ReviewEnv, side_review};
        let env = ReviewEnv {
            focused: false,
            local_head: None,
            pending_on: None,
            forge_name: None,
            drafts_on_forge: false,
        };
        let wrapped = side_review(&mut ReviewState::default(), env, 10, Some(20));
        assert!(wrapped.top.len() > 1, "the message wraps at 20 cells");
        let whole = side_review(&mut ReviewState::default(), env, 10, None);
        assert_eq!(whole.top.len(), 1);
        assert_eq!(whole.top[0].text, "No merge request looked up yet.");
    }

    /// gui_native_chrome_e: the GUI's side panel width is its own session key, in pixels; an
    /// older session (only the TUI's cells) reads it as unset.
    #[test]
    fn gui_native_chrome_e_gui_side_width_is_a_session_key() {
        use crate::layout::SidePanel;
        use crate::session::SideState;
        let side = SideState {
            visible: true,
            width: 30,
            gui_width: Some(320),
            view: SidePanel::Explorer,
            history_collapsed: false,
            history_height: 12,
            file_history_collapsed: false,
            file_history_height: 6,
        };
        let json = serde_json::to_string(&side).unwrap();
        assert!(json.contains("\"gui_width\":320"), "{json}");
        let back: SideState = serde_json::from_str(&json).unwrap();
        assert_eq!(back.gui_width, Some(320));
        let old: SideState = serde_json::from_str(
            r#"{"visible":true,"width":30,"view":"explorer","history_height":12,"file_history_height":6}"#,
        )
        .unwrap();
        assert_eq!(old.gui_width, None);
    }
}
