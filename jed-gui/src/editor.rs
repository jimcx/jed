//! The editor as a gpui `Element`: it lays the split tree out in pixels, paints each group's tab
//! bar in the UI font and its rows (`group_content`, the same row model the terminal UI paints)
//! as quads and shaped text on a fixed grid, then reports what it drew (`Frame`) back to the
//! `Root` for the mouse and the input method. Each run is shaped at its cell with a forced
//! advance, so proportional fallback glyphs and wide characters can't drift the grid.

use gpui::{
    App, Bounds, DispatchPhase, Element, ElementId, Entity, Font, GlobalElementId, Hsla, InspectorElementId, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, SharedString,
    StrikethroughStyle, TextAlign, TextRun, UnderlineStyle, Window, fill, point, px, relative, size,
};
use jed::gui::jtui::style::{Mods, Rgb, Style};
use jed::gui::{
    CellRect, CursorStyle, DiffRows, DividerId, EditorGrid, EditorPopups, EditorRows, FindView, GroupBarViews,
    GroupContent, GroupContentFrame, GroupLayout, GroupLayouts, GroupRows, HexRows, MouseTarget, NodeView, PopupArea,
    Run, SIDE_STEP, SplitDir, TabBarModel, TabKind, TermRows, WHEEL_LINES, splash_items,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::root::{Pointer, Root};
use crate::style;

/// The font's cell: what the grid is measured in.
#[derive(Clone)]
pub struct Metrics {
    pub font: Font,
    pub font_size: Pixels,
    /// The width of one cell (the advance of `m`).
    pub advance: Pixels,
    pub line_height: Pixels,
}

impl Metrics {
    /// Measures `font` at `size` points (`Root::editor_font` picks it). A degenerate measure
    /// falls back to a plausible cell, never zero.
    pub fn measure(window: &Window, font: Font, size: f32) -> Metrics {
        let font_size = px(size);
        let system = window.text_system();
        let id = system.resolve_font(&font);
        let advance = system.em_advance(id, font_size).unwrap_or(font_size * 0.6);
        let height = system.ascent(id, font_size) - system.descent(id, font_size);
        Metrics {
            font,
            font_size,
            advance: advance.max(px(1.)),
            line_height: height.ceil().max(font_size),
        }
    }

    /// The (columns, rows) that fit `bounds`, at least one each.
    pub fn cells(&self, bounds: Bounds<Pixels>) -> (usize, usize) {
        let cols = (bounds.size.width / self.advance).floor().max(1.) as usize;
        let rows = (bounds.size.height / self.line_height).floor().max(1.) as usize;
        (cols, rows)
    }
}

/// A gpui scroll delta as the core's fractional lines, `(columns, rows)`: a line delta is whole
/// notches (`WHEEL_LINES` rows, `SIDE_STEP` columns), pixels divide by the cell.
pub fn scroll_lines(delta: ScrollDelta, advance: Pixels, line_height: Pixels) -> (f32, f32) {
    match delta {
        ScrollDelta::Lines(l) => (l.x * SIDE_STEP as f32, l.y * WHEEL_LINES as f32),
        ScrollDelta::Pixels(p) => (p.x / advance, p.y / line_height),
    }
}

/// One tab as the bar laid it out in pixels.
#[derive(Clone)]
pub struct TabGeom {
    pub index: usize,
    /// The tab's bounds, clipped to the bar.
    pub bounds: Bounds<Pixels>,
    /// The close button's box, when it is shown (the active or the hovered tab).
    pub close: Option<Bounds<Pixels>>,
    /// The label, clipped to the tab's room.
    pub label: String,
    pub description: Option<String>,
    pub kind: TabKind,
    pub dirty: bool,
    pub active: bool,
    /// The active tab of a group that doesn't have the focus.
    pub unfocused: bool,
    pub lifted: bool,
}

/// A group as the pixel layout placed it, with its tab bar model and laid-out tabs.
#[derive(Clone)]
pub struct GroupGeom {
    pub id: jed::gui::GroupId,
    pub bar: Bounds<Pixels>,
    /// The group's content area in pixels.
    pub rect: Bounds<Pixels>,
    /// What the content area shows.
    pub content: GroupContent,
    /// The editor area in cells, relative to the workspace element (below the banner and the
    /// find widget's pad; the GUI tests' cell maths reads it).
    pub editor: CellRect,
    /// The rows' top left in pixels (after the banner and the find widget's pad).
    pub editor_origin: Point<Pixels>,
    pub model: TabBarModel,
    pub tabs: Vec<TabGeom>,
    /// How far the tab strip is scrolled, and how far it may.
    pub scroll: f32,
    pub max_scroll: f32,
    /// The gap a dragged tab would land in, on the bar's pixels.
    pub drop_x: Option<f32>,
    /// The zone a dragged tab would drop on in this content (the whole of it, or a half).
    pub shade: Option<Bounds<Pixels>>,
    /// The shell grid, for a terminal-area group (the element keeps the rows).
    pub shell: Option<TermRows>,
    /// A changed-on-disk banner: its row (local cells), resolved colours and parts.
    pub banner: Option<LaidBanner>,
    /// The banner view the frontend hit-tests (cells local to the group).
    pub banner_view: Option<jed::gui::BannerView>,
    pub bars: Option<GroupBarViews>,
}

/// One split divider as the pixel layout placed it: its 1 px line, 4 px grab band and the split's
/// whole area (for a drag's ratio).
#[derive(Clone)]
pub struct DividerGeom {
    pub id: DividerId,
    pub line: Bounds<Pixels>,
    pub grip: Bounds<Pixels>,
    pub parent: Bounds<Pixels>,
    pub dir: SplitDir,
}

/// A whole area's pixel layout (the editor's or the terminal area's below its border).
#[derive(Clone, Default)]
pub struct AreaGeom {
    pub groups: Vec<GroupGeom>,
    pub dividers: Vec<DividerGeom>,
}

impl AreaGeom {
    pub fn group(&self, id: jed::gui::GroupId) -> Option<&GroupGeom> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// The group whose content area holds `p`.
    pub fn group_at(&self, p: Point<Pixels>) -> Option<&GroupGeom> {
        self.groups.iter().find(|g| g.rect.contains(&p))
    }

    pub fn divider_at(&self, p: Point<Pixels>) -> Option<&DividerGeom> {
        self.dividers.iter().find(|d| d.grip.contains(&p))
    }
}

/// What the last paint laid out, kept by the `Root` to turn pixels into cells and cells into
/// pixels (clicks, drags, the input method's popup).
#[derive(Clone)]
pub struct Frame {
    /// The focused group's content area.
    pub bounds: Bounds<Pixels>,
    pub metrics: Metrics,
    /// The focused group's editor grid.
    pub grid: EditorGrid,
    /// The primary cursor's cell in the text area.
    pub cursor: Option<(usize, usize)>,
    /// The workspace's top left (the whole element) and its groups and dividers.
    pub origin: Point<Pixels>,
    /// The element's size in cells (the GUI tests' cell math reads it).
    #[allow(dead_code)]
    pub window_cells: (u16, u16),
    pub area: AreaGeom,
    /// Every group's small hit data, for the app's pointer entries.
    pub layouts: GroupLayouts,
    /// The editor popups (window cells, until the overlays move into the GUI).
    pub popups: EditorPopups,
    /// The find widget's local cells and its group's content origin (pixels).
    pub find: Option<(FindView, Point<Pixels>)>,
}

impl Frame {
    /// The cell under `p` counted from the workspace's top left; negative above or left of it.
    pub fn window_cell_at(&self, p: Point<Pixels>) -> (i32, i32) {
        let d = p - self.origin;
        (
            (d.x / self.metrics.advance).floor() as i32,
            (d.y / self.metrics.line_height).floor() as i32,
        )
    }

    /// The cell (gutter included, from the focused content area's top left) under `p`; negative
    /// above or left of the area.
    pub fn cell_at(&self, p: Point<Pixels>) -> (i32, i32) {
        let d = p - self.bounds.origin;
        (
            (d.x / self.metrics.advance).floor() as i32,
            (d.y / self.metrics.line_height).floor() as i32,
        )
    }

    /// The top left pixel of text-area cell (`col`, `row`).
    pub fn text_cell_origin(&self, col: usize, row: usize) -> Point<Pixels> {
        let m = &self.metrics;
        self.bounds.origin
            + point(
                m.advance * (self.grid.gutter_cols + col) as f32,
                m.line_height * row as f32,
            )
    }

    /// The cell inside `g`'s content area under `p` (negative above or left of it).
    pub fn content_cell(&self, g: &GroupGeom, p: Point<Pixels>) -> (i32, i32) {
        let d = p - g.editor_origin;
        (
            (d.x / self.metrics.advance).floor() as i32,
            (d.y / self.metrics.line_height).floor() as i32,
        )
    }

    /// The find widget's input under `p`, when it is over one.
    pub fn find_field_at(&self, p: Point<Pixels>) -> Option<jed::gui::FindField> {
        let (view, origin) = self.find.as_ref()?;
        let d = p - *origin;
        let x = (d.x / self.metrics.advance).floor().max(0.) as u16;
        let y = (d.y / self.metrics.line_height).floor().max(0.) as u16;
        view.field_at(x, y)
    }

    /// What the pointer at `p` is over: a popup, the find widget (over what is under it), a
    /// divider, a tab's close / the tab / its bar, a banner's action, a scroll bar, or a group's
    /// content (through the core's `group_content_target`).
    pub fn target(&self, app: &mut jed::gui::App, p: Point<Pixels>, field_at: Option<usize>) -> MouseTarget {
        use jed::gui::{FindField, FindPart, MouseTarget};
        let under = self.under(app, p);
        if under.is_popup() || !app.find.visible {
            return under;
        }
        let Some((view, origin)) = self.find.as_ref() else {
            return under;
        };
        let d = p - *origin;
        let x = (d.x / self.metrics.advance).floor().max(0.) as u16;
        let y = (d.y / self.metrics.line_height).floor().max(0.) as u16;
        let at = jed::gui::Position { x, y };
        if !view.rect.contains(at) {
            return under;
        }
        let part = if let Some(i) = view.toggles.iter().position(|t| t.rect.contains(at)) {
            FindPart::Toggle(i)
        } else if view.query.contains(at) {
            FindPart::Input(FindField::Find, field_at.unwrap_or(0))
        } else if view.replace.is_some_and(|r| r.contains(at)) {
            FindPart::Input(FindField::Replace, field_at.unwrap_or(0))
        } else {
            FindPart::Row(match view.replace {
                Some(r) if y == r.y => FindField::Replace,
                _ => FindField::Find,
            })
        };
        MouseTarget::Find {
            part,
            under: Box::new(under),
        }
    }

    /// `target` without the find widget: the popups, the dividers, the tab bars, the banners, the
    /// bars and a group's content.
    fn under(&self, app: &mut jed::gui::App, p: Point<Pixels>) -> MouseTarget {
        use jed::gui::{MouseTarget, Special};
        if app.prompt.is_some() {
            return MouseTarget::Nothing;
        }
        let (cx, cy) = self.window_cell_at(p);
        let (px, py) = (
            cx.clamp(0, i32::from(u16::MAX)) as u16,
            cy.clamp(0, i32::from(u16::MAX)) as u16,
        );
        if let Some(popup) = app.popup_target(&self.popups, px, py) {
            return popup;
        }
        if let Some(d) = self.area.divider_at(p) {
            return MouseTarget::Divider(d.id.clone());
        }
        if let Some(g) = self.area.groups.iter().find(|g| g.bar.contains(&p)) {
            if let Some(t) = g.tabs.iter().find(|t| t.close.is_some_and(|c| c.contains(&p))) {
                return MouseTarget::TabClose(g.id, t.index);
            }
            if let Some(t) = g.tabs.iter().find(|t| t.bounds.contains(&p)) {
                return MouseTarget::Tab(g.id, t.index);
            }
            return MouseTarget::TabBar(g.id);
        }
        let Some(g) = self.area.group_at(p) else {
            return MouseTarget::Nothing;
        };
        let (col, row) = self.content_cell(g, p);
        if let Some(b) = &g.banner_view
            && b.hit.row.contains(jed::gui::Position { x: px, y: py })
        {
            let action = b
                .hit
                .actions
                .iter()
                .find(|(r, _)| r.contains(jed::gui::Position { x: px, y: py }))
                .map(|(_, a)| *a);
            return MouseTarget::Banner(g.id, action);
        }
        let hit = self.layouts.get(g.id);
        let local = jed::gui::Position {
            x: col.clamp(0, i32::from(u16::MAX)) as u16,
            y: row.clamp(0, i32::from(u16::MAX)) as u16,
        };
        if let Some(bars) = hit.and_then(|h| h.bars.as_ref()) {
            if let Some(v) = bars.vertical.as_ref().filter(|v| v.hit.track.contains(local)) {
                return jed::gui::bar_target(v.target, v.hit, local.x, local.y);
            }
            if let Some(v) = bars.horizontal.as_ref().filter(|v| v.hit.track.contains(local)) {
                return jed::gui::bar_target(v.target, v.hit, local.x, local.y);
            }
            // The rest of a bar (a diff's header cell) and the marks column are no one's cells.
            if bars.vertical.as_ref().is_some_and(|v| v.area.contains(local))
                || bars.horizontal.as_ref().is_some_and(|v| v.area.contains(local))
                || bars.marks.as_ref().is_some_and(|m| m.area.contains(local))
            {
                return MouseTarget::Nothing;
            }
        }
        let mut target = app.group_content_target(g.id, hit, col, row);
        if let MouseTarget::Editor(hit) = &mut target
            && let Some(group) = app.bulb_at(&self.popups, px, py)
        {
            hit.special = Special::Bulb(group);
        }
        target
    }
}

/// The pixel bounds of cells `r` counted from `origin` (a `CellRect` or a ratatui `Rect`).
pub(crate) fn cell_bounds(origin: Point<Pixels>, m: &Metrics, r: impl Into<CellRect>) -> Bounds<Pixels> {
    let r = r.into();
    Bounds::new(
        origin + point(m.advance * f32::from(r.x), m.line_height * f32::from(r.y)),
        size(m.advance * f32::from(r.width), m.line_height * f32::from(r.height)),
    )
}

/// Lays `node` out in `area`: groups at the leaves, a split's 1 px divider line between the two
/// halves (they meet at it), with its 4 px grab band.
pub(crate) fn layout_tree(
    node: &NodeView,
    area: Bounds<Pixels>,
    terminal: bool,
    groups: &mut Vec<(jed::gui::GroupId, Bounds<Pixels>)>,
    dividers: &mut Vec<DividerGeom>,
) {
    match node {
        NodeView::Leaf(id) => groups.push((*id, area)),
        NodeView::Split { dir, ratio, path, a, b } => {
            let (ra, line, rb) = split_bounds(area, *dir, *ratio);
            let grab = (style::SASH_GRAB - style::SASH_WIDTH) / 2.;
            let grip = match dir {
                SplitDir::Right => Bounds::new(
                    point(line.origin.x - px(grab), area.origin.y),
                    size(px(style::SASH_GRAB), area.size.height),
                ),
                SplitDir::Down => Bounds::new(
                    point(area.origin.x, line.origin.y - px(grab)),
                    size(area.size.width, px(style::SASH_GRAB)),
                ),
            };
            dividers.push(DividerGeom {
                id: DividerId {
                    path: path.clone(),
                    terminal,
                    dir: *dir,
                },
                line,
                grip,
                parent: area,
                dir: *dir,
            });
            layout_tree(a, ra, terminal, groups, dividers);
            layout_tree(b, rb, terminal, groups, dividers);
        }
    }
}

/// Splits `area` into its two halves and the 1 px divider line between them (each half keeps a
/// minimum size in pixels when it fits).
fn split_bounds(area: Bounds<Pixels>, dir: SplitDir, ratio: f32) -> (Bounds<Pixels>, Bounds<Pixels>, Bounds<Pixels>) {
    let gap = px(style::SASH_WIDTH);
    let (len, min) = match dir {
        SplitDir::Right => (area.size.width, px(style::MIN_GROUP_W)),
        SplitDir::Down => (area.size.height, px(style::MIN_GROUP_H)),
    };
    let avail = (len - gap).max(px(0.));
    let min = min.min(avail / 2.);
    let first = (avail * ratio.clamp(0., 1.)).round().clamp(min, (avail - min).max(min));
    let second = (avail - first).max(px(0.));
    let at = |x: f32, y: f32| area.origin + point(px(x), px(y));
    match dir {
        SplitDir::Right => (
            Bounds::new(area.origin, size(first, area.size.height)),
            Bounds::new(at(f32::from(first), 0.), size(gap, area.size.height)),
            Bounds::new(at(f32::from(first + gap), 0.), size(second, area.size.height)),
        ),
        SplitDir::Down => (
            Bounds::new(area.origin, size(area.size.width, first)),
            Bounds::new(at(0., f32::from(first)), size(area.size.width, gap)),
            Bounds::new(at(0., f32::from(first + gap)), size(area.size.width, second)),
        ),
    }
}

/// The UI font a tab bar is drawn in.
#[derive(Clone)]
pub(crate) struct TabFont {
    pub font: Font,
    pub size: Pixels,
}

/// Measures `text` in the tab font.
fn ui_width(system: &gpui::WindowTextSystem, f: &TabFont, text: &str) -> Pixels {
    if text.is_empty() {
        return px(0.);
    }
    let run = TextRun {
        len: text.len(),
        font: f.font.clone(),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    system
        .shape_line(SharedString::from(text.to_string()), f.size, &[run], None)
        .width()
}

/// `text` cut with an ellipsis to fit `max` pixels.
fn fit_ui_text(system: &gpui::WindowTextSystem, f: &TabFont, text: &str, max: Pixels) -> (String, Pixels) {
    let width = ui_width(system, f, text);
    if width <= max || text.is_empty() {
        return (text.to_string(), width);
    }
    let ellipsis = "…";
    let mut out = String::new();
    for g in text.graphemes(true) {
        let mut next = out.clone();
        next.push_str(g);
        if ui_width(system, f, &next) + ui_width(system, f, ellipsis) > max {
            break;
        }
        out = next;
    }
    out.push_str(ellipsis);
    let width = ui_width(system, f, &out);
    (out, width)
}

/// Lays a group's tab strip out in `bar`: tab widths, labels clipped to them, the pixel scroll
/// offset (revealing the active tab when `reveal`), and where a drop would land.
#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_tabs(
    model: &TabBarModel,
    bar: Bounds<Pixels>,
    f: &TabFont,
    system: &gpui::WindowTextSystem,
    hovered: Option<usize>,
    scroll: f32,
    reveal: bool,
) -> (Vec<TabGeom>, f32, f32, Option<f32>) {
    let fixed = style::TAB_PAD * 2. + style::TAB_ICON + style::TAB_GAP + style::TAB_CLOSE;
    // Each tab's width first, from its whole label and description.
    let widths: Vec<f32> = model
        .tabs
        .iter()
        .map(|t| {
            let label = ui_width(system, f, &t.title);
            let desc = t
                .description
                .as_ref()
                .map_or(px(0.), |d| ui_width(system, f, d) + px(style::TAB_GAP));
            (f32::from(label) + f32::from(desc) + fixed).clamp(style::TAB_MIN_WIDTH, style::TAB_MAX_WIDTH)
        })
        .collect();
    let total: f32 = widths.iter().sum();
    let bar_w = f32::from(bar.size.width);
    let max_scroll = (total - bar_w).max(0.);
    // Start from where the caller left the strip; reveal the active tab when it changed.
    let mut scroll = scroll.clamp(0., max_scroll);
    if reveal && let Some(i) = model.tabs.iter().position(|t| t.active) {
        let start: f32 = widths[..i].iter().sum();
        let (x0, x1) = (start - scroll, start + widths[i] - scroll);
        if x1 > bar_w {
            scroll = (scroll + x1 - bar_w).min(max_scroll);
        } else if x0 < 0. {
            scroll = (scroll + x0).max(0.);
        }
    }
    let mut tabs = Vec::new();
    let mut cum = 0.;
    let mut drop_x = None;
    for (i, item) in model.tabs.iter().enumerate() {
        let w = widths[i];
        let x0 = cum - scroll;
        let x1 = x0 + w;
        if let Some(drop) = model.drop
            && drop == i
        {
            drop_x = Some(x0.clamp(0., bar_w));
        }
        cum += w;
        // Only what the bar shows.
        let left = x0.max(0.);
        let right = x1.min(bar_w);
        if right <= left {
            continue;
        }
        let room = (w - fixed).max(0.);
        let label_max = px(room).min(ui_width(system, f, &item.title));
        let (label, lw) = fit_ui_text(system, f, &item.title, label_max);
        let mut description = None;
        if let Some(desc) = &item.description {
            let left = room - f32::from(lw) - style::TAB_GAP;
            if left > 12. {
                let (d, _) = fit_ui_text(system, f, desc, px(left));
                if !d.is_empty() {
                    description = Some(d);
                }
            }
        }
        let bounds = Bounds::new(
            point(bar.origin.x + px(left), bar.origin.y),
            size(px(right - left), bar.size.height),
        );
        let shown_close = item.active || hovered == Some(i);
        let close = shown_close.then(|| {
            Bounds::new(
                point(
                    bar.origin.x + px(right.max(left) - style::TAB_PAD - style::TAB_CLOSE),
                    bar.origin.y + (bar.size.height - px(style::TAB_CLOSE)) / 2.,
                ),
                size(px(style::TAB_CLOSE), px(style::TAB_CLOSE)),
            )
        });
        tabs.push(TabGeom {
            index: i,
            bounds,
            close,
            label,
            description,
            kind: item.kind,
            dirty: item.dirty,
            active: item.active,
            unfocused: item.active && !model.active_group,
            lifted: model.lifted == Some(i),
        });
    }
    if model.drop == Some(model.tabs.len()) {
        drop_x = Some((total - scroll).clamp(0., bar_w));
    }
    (tabs, scroll, max_scroll, drop_x)
}

/// A tab bar's height for a group (its settings' `tabs_at_bottom` picks the side).
pub(crate) fn bar_height() -> Pixels {
    px(style::TAB_HEIGHT)
}

/// Paints a group's tab bar: its background, the tabs (in the UI font), the separators, the
/// close buttons / dirty dots, the drag gap, and the thin scroll bar on hover. `origin` is the
/// editor element's top left.
pub(crate) fn paint_tab_bar(
    g: &GroupGeom,
    theme: &jed::gui::Theme,
    f: &TabFont,
    hovered_bar: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let bar_bg = theme.neutral("tabBar").bg.map_or_else(Hsla::default, hsla);
    window.paint_quad(fill(g.bar, bar_bg));
    let dim = theme.neutral("tab.groupNumber").fg.map_or_else(Hsla::default, hsla);
    let separator = theme
        .neutral("tab.border")
        .bg
        .or(theme.neutral("tab.border").fg)
        .map_or_else(Hsla::default, hsla);
    for tab in &g.tabs {
        let key = if tab.lifted {
            "tab.lifted"
        } else if tab.active && tab.unfocused {
            "tab.unfocusedActive"
        } else if tab.active {
            "tab.active"
        } else {
            "tab.inactive"
        };
        let style = theme.neutral(key);
        let bg = style.bg.map_or(bar_bg, hsla);
        let fg = style.fg.map_or_else(Hsla::default, hsla);
        window.paint_quad(fill(tab.bounds, bg));
        // The 1 px separator between tabs.
        let line = Bounds::new(
            point(
                tab.bounds.origin.x + tab.bounds.size.width - px(style::TAB_SEPARATOR),
                tab.bounds.origin.y,
            ),
            size(px(style::TAB_SEPARATOR), tab.bounds.size.height),
        );
        window.paint_quad(fill(line, separator));
        let y = tab.bounds.origin.y + (tab.bounds.size.height - f.size) / 2.;
        let icon = style::kind_glyph(tab.kind);
        paint_ui(icon, tab.bounds.origin.x + px(style::TAB_PAD), y, f, dim, window, cx);
        let label_x = tab.bounds.origin.x + px(style::TAB_PAD + style::TAB_ICON + style::TAB_GAP);
        let label_w = ui_width(window.text_system(), f, &tab.label);
        paint_ui(&tab.label, label_x, y, f, fg, window, cx);
        if let Some(desc) = &tab.description {
            paint_ui(desc, label_x + label_w + px(style::TAB_GAP), y, f, dim, window, cx);
        }
        if let Some(close) = tab.close {
            paint_ui("×", close.origin.x + px(5.), close.origin.y + px(2.), f, fg, window, cx);
        } else if tab.dirty {
            // A dirty tab shows a dot in the close button's place until the pointer is on it.
            let at = point(
                tab.bounds.origin.x + tab.bounds.size.width - px(style::TAB_PAD + style::TAB_CLOSE) + px(6.),
                y,
            );
            paint_ui("●", at.x, at.y, f, fg, window, cx);
        }
    }
    if let Some(drop) = g.drop_x {
        let x = g.bar.origin.x + px(drop);
        let line = Bounds::new(
            point(x - px(1.), g.bar.origin.y + px(2.)),
            size(px(2.), (g.bar.size.height - px(4.)).max(px(0.))),
        );
        let color = theme
            .neutral("tab.dropMarker")
            .bg
            .or(theme.neutral("tab.dropMarker").fg)
            .map_or_else(Hsla::default, hsla);
        window.paint_quad(fill(line, color));
    }
    if hovered_bar && g.max_scroll > 0.5 {
        let total = g.max_scroll + f32::from(g.bar.size.width);
        let thumb = style::TAB_SCROLLBAR * f32::from(g.bar.size.width) / total;
        let travel = f32::from(g.bar.size.width) - thumb;
        let x = f32::from(g.bar.origin.x)
            + if g.max_scroll > 0. {
                g.scroll / g.max_scroll * travel
            } else {
                0.
            };
        let y = f32::from(g.bar.origin.y + g.bar.size.height) - style::TAB_SCROLLBAR_INSET - style::TAB_SCROLLBAR;
        let color = theme
            .neutral("scrollbarSlider.hoverBackground")
            .bg
            .or(theme.neutral("scrollbarSlider.hoverBackground").fg)
            .map_or_else(Hsla::default, hsla);
        window.paint_quad(fill(
            Bounds::new(point(px(x), px(y)), size(px(thumb), px(style::TAB_SCROLLBAR))),
            color,
        ));
    }
    // The group's number / terminal key at the bar's right end.
    if let Some(number) = &g.model.number {
        let w = ui_width(window.text_system(), f, number);
        let x = g.bar.origin.x + g.bar.size.width - w - px(6.);
        let y = g.bar.origin.y + (g.bar.size.height - f.size) / 2.;
        paint_ui(number, x, y, f, dim, window, cx);
    }
}

/// Paints `text` in the UI font at `(x, y)`.
fn paint_ui(text: &str, x: Pixels, y: Pixels, f: &TabFont, color: Hsla, window: &mut Window, cx: &mut App) {
    if text.is_empty() {
        return;
    }
    let run = TextRun {
        len: text.len(),
        font: f.font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(SharedString::from(text.to_string()), f.size, &[run], None);
    let _ = line.paint(point(x, y), f.size * 1.2, TextAlign::Left, None, window, cx);
}

/// The workspace's element: fills its parent, paints every group (tab bar, editor or splash),
/// the dividers and a tab drop's shade.
pub struct EditorElement {
    root: Entity<Root>,
}

impl EditorElement {
    pub fn new(root: Entity<Root>) -> Self {
        Self { root }
    }

    /// Reports the pointer over the editor to the root: presses and the wheel inside the bounds,
    /// moves and the release anywhere (a drag leaves the window's edge).
    fn listen(&self, frame: &Frame, whole: Bounds<Pixels>, window: &mut Window) {
        let root = self.root.clone();
        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
            let what = match ev.button {
                MouseButton::Left => Pointer::Down,
                MouseButton::Right => Pointer::Right,
                MouseButton::Middle => Pointer::Middle,
                _ => return,
            };
            if phase == DispatchPhase::Bubble && whole.contains(&ev.position) {
                root.update(cx, |r, cx| {
                    r.pointer(what, ev.position, ev.modifiers, ev.click_count as u8, window, cx)
                });
            }
        });
        let root = self.root.clone();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            let dragging = ev.pressed_button == Some(MouseButton::Left);
            if dragging || whole.contains(&ev.position) {
                let kind = if dragging { Pointer::Drag } else { Pointer::Moved };
                root.update(cx, |r, cx| r.pointer(kind, ev.position, ev.modifiers, 0, window, cx));
            }
        });
        let root = self.root.clone();
        window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && ev.button == MouseButton::Left {
                root.update(cx, |r, cx| {
                    r.pointer(Pointer::Up, ev.position, ev.modifiers, 0, window, cx)
                });
            }
        });
        let (root, f) = (self.root.clone(), frame.clone());
        window.on_mouse_event(move |ev: &ScrollEvent, phase, _window, cx| {
            if phase == DispatchPhase::Bubble && whole.contains(&ev.position) {
                // Positive is content moving down (scrolling up).
                let (dx, dy) = scroll_lines(ev.delta, f.metrics.advance, f.metrics.line_height);
                root.update(cx, |r, cx| r.wheel(dx, dy, ev.position, ev.modifiers, cx));
            }
        });
    }
}

/// A changed-on-disk banner's row: its local cells, resolved colours and parts.
#[derive(Clone)]
pub struct LaidBanner {
    pub row: jed::gui::Rect,
    pub base: Style,
    pub icon: Style,
    pub button: Style,
    pub message: String,
    /// Each button's start column in the row and its label (padded as in the TUI).
    pub buttons: Vec<(u16, String)>,
}

/// One group as `prepaint` resolved it for `paint`.
struct LaidGroup {
    geom: GroupGeom,
    rows: Option<EditorRows>,
    diff: Option<DiffRows>,
    hex: Option<HexRows>,
    shell: Option<TermRows>,
    md: Option<LaidMarkdown>,
    splash: Vec<(u16, u16, String, Style)>,
}

/// A Markdown preview ready to paint.
pub(crate) struct LaidMarkdown {
    pub(crate) layout: std::rc::Rc<crate::markdown::MdLayout>,
    pub(crate) sx: Pixels,
    pub(crate) sy: Pixels,
    pub(crate) selection: Option<(usize, usize)>,
    pub(crate) colors: crate::markdown::PageColors,
}

/// What `prepaint` hands to `paint`.
pub struct Laid {
    frame: Frame,
    groups: Vec<LaidGroup>,
    divider_color: Hsla,
    shade_color: Hsla,
    cursor_color: Hsla,
    /// The theme's `editor` style: the background of a view that isn't text.
    editor: Style,
    cursor_style: CursorStyle,
    /// The caret is in the visible half of its blink (`cursor_blinking` off: always).
    show_cursor: bool,
    /// The window's cursor shape over the pointer's last surface (gui-k3); `None` while a prompt
    /// or overlay is up, whose native elements set their own cursors.
    cursor: Option<gpui::CursorStyle>,
    /// The editor popups, resolved to paint operations.
    popups: Vec<crate::popups::Op>,
    /// The find widget, built and laid out over the workspace.
    find: Option<(gpui::AnyElement, Point<Pixels>)>,
    /// The tab font and the bar the pointer is over (`gui_k3`).
    tab_font: TabFont,
    hovered_bar: Option<jed::gui::GroupId>,
}
impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = Laid;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = gpui::Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Laid {
        let system = window.text_system().clone();
        let ui_style = window.text_style();
        let tab_font = TabFont {
            font: ui_style.font(),
            size: ui_style.font_size.to_pixels(window.rem_size()),
        };
        let (font, font_size) = self
            .root
            .update(cx, |root, _| (root.editor_font(&system), root.app.settings.font_size));
        let metrics = Metrics::measure(window, font, font_size);
        let (window_cols, window_rows) = metrics.cells(bounds);
        let origin = bounds.origin;
        self.root.update(cx, |root, _| {
            let editor = root.app.theme.neutral("editor");
            let cursor_color = root
                .app
                .theme
                .neutral("editorCursor.foreground")
                .fg
                .or(editor.fg)
                .map_or_else(Hsla::default, hsla);
            let divider = root.app.theme.neutral("editorGroup.border");
            let divider_color = divider.fg.or(divider.bg).map_or_else(Hsla::default, hsla);
            let shade = root.app.theme.neutral("editorGroup.dropBackground");
            let shade_color = shade
                .bg
                .or(shade.fg)
                .map_or_else(Hsla::default, |c| hsla(c).opacity(0.4));
            let cursor_style = root.app.settings.cursor_style;
            let show_cursor = root.cursor_visible();
            let window_cursor = (!root.app.mouse_taken()).then(|| cursor_style_for(root.pointer));

            // The split tree in pixels: groups meet at each 1 px divider.
            let tree = root.app.tree_view(false);
            let mut cells = Vec::new();
            let mut dividers = Vec::new();
            layout_tree(&tree, bounds, false, &mut cells, &mut dividers);

            let mut laid_groups = Vec::new();
            let mut layouts = GroupLayouts::default();
            let mut popup_areas = Vec::new();
            let mut find = None;
            let mut focused = None;
            let mut markdown = Vec::new();
            for (id, content) in cells {
                let active = id == root.app.groups.active;
                let (bar, content) = if root.app.settings.tabs_at_bottom {
                    (
                        Bounds::new(
                            point(content.origin.x, content.origin.y + content.size.height - bar_height()),
                            size(content.size.width, bar_height()),
                        ),
                        Bounds::new(
                            content.origin,
                            size(content.size.width, content.size.height - bar_height()),
                        ),
                    )
                } else {
                    (
                        Bounds::new(content.origin, size(content.size.width, bar_height())),
                        Bounds::new(
                            point(content.origin.x, content.origin.y + bar_height()),
                            size(content.size.width, content.size.height - bar_height()),
                        ),
                    )
                };
                let (cols, rows) = metrics.cells(content);
                let (cols, rows) = (
                    cols.min(usize::from(u16::MAX)) as u16,
                    rows.min(usize::from(u16::MAX)) as u16,
                );
                let model = root.app.tab_bar_model(id).unwrap_or_default();
                let hovered = root.tab_hover.filter(|(g, _)| *g == id).map(|(_, i)| i);
                let reveal = root.tab_reveal.remove(&id);
                let scroll = root.tab_scroll.get(&id).copied().unwrap_or(0.);
                let (tabs, scroll, max_scroll, drop_x) =
                    layout_tabs(&model, bar, &tab_font, &system, hovered, scroll, reveal);
                root.tab_scroll.insert(id, scroll);
                let kind = root.app.group_content_kind(id).unwrap_or(GroupContent::Splash);
                let content_frame = root.app.group_content(id, cols, rows);
                let (mut text_rows, mut diff, mut hex, mut shell) = (None, None, None, None);
                let mut editor_cells = CellRect::new(0, 0, cols, rows);
                let mut bars = None;
                let mut banner = None;
                let mut banner_view = None;
                if let Some(GroupContentFrame {
                    banner: b,
                    find: f,
                    layout,
                    bars: views,
                    editor: cells,
                    ..
                }) = content_frame
                {
                    editor_cells = cells;
                    bars = views;
                    if let Some(f) = f {
                        // `find_view` laid the widget out from the group's content area (its own
                        // cells, the banner's row included), before the pad that pushes the rows
                        // below it: place it at the content's origin, not at the rows'.
                        find = Some((f, content.origin));
                    }
                    if let Some(b) = b {
                        let base = root.app.theme.neutral("banner");
                        let (bx, by) = (
                            ((content.origin.x - origin.x) / metrics.advance).round().max(0.) as u16,
                            ((content.origin.y - origin.y) / metrics.line_height).round().max(0.) as u16,
                        );
                        let mut view = b.clone();
                        view.hit.row.x += bx;
                        view.hit.row.y += by;
                        for (r, _) in &mut view.hit.actions {
                            r.x += bx;
                            r.y += by;
                        }
                        banner_view = Some(view);
                        banner = Some(LaidBanner {
                            row: b.hit.row,
                            base,
                            icon: base.patch(root.app.theme.neutral("banner.icon")),
                            button: base.patch(root.app.theme.neutral("banner.action")),
                            message: clip_cells(&b.message, b.room),
                            buttons: b
                                .hit
                                .actions
                                .iter()
                                .map(|(r, a)| (r.x, format!(" {} ", a.label())))
                                .collect(),
                        });
                    }
                    if let Some(GroupLayout { rows: lrows, hit, .. }) = layout {
                        layouts.push(hit.clone());
                        popup_areas.push(PopupArea {
                            group: id,
                            content: kind,
                            editor: CellRect::new(
                                (((content.origin.x - origin.x) / metrics.advance).round() as u16)
                                    .saturating_add(editor_cells.x),
                                (((content.origin.y - origin.y) / metrics.line_height).round() as u16)
                                    .saturating_add(editor_cells.y),
                                cols,
                                rows,
                            ),
                            hit: hit.clone(),
                        });
                        match lrows {
                            GroupRows::Text(r) => {
                                if active {
                                    focused = Some((content, hit.grid, r.cursor));
                                }
                                text_rows = Some(r);
                            }
                            GroupRows::Diff(r) => diff = Some(r),
                            GroupRows::Hex(r) => hex = Some(r),
                            GroupRows::Shell(r) => shell = Some(r),
                            GroupRows::None => {}
                        }
                    }
                }
                let md = if kind == GroupContent::Markdown {
                    markdown.push(id);
                    root.typeset_markdown(id, content, &tab_font.font, &metrics, &system)
                } else {
                    None
                };
                let splash = if kind == GroupContent::Splash {
                    splash_items(cols, rows)
                        .into_iter()
                        .map(|i| (i.x, i.y, i.text, editor.patch(root.app.theme.neutral(i.key))))
                        .collect()
                } else {
                    Vec::new()
                };
                let shade = root.app.tab_drop_zone(id).map(|side| match side {
                    None => content,
                    Some(jed::gui::DropSide::Left) => {
                        Bounds::new(content.origin, size(content.size.width / 2., content.size.height))
                    }
                    Some(jed::gui::DropSide::Right) => Bounds::new(
                        point(content.origin.x + content.size.width / 2., content.origin.y),
                        size(content.size.width / 2., content.size.height),
                    ),
                    Some(jed::gui::DropSide::Up) => {
                        Bounds::new(content.origin, size(content.size.width, content.size.height / 2.))
                    }
                    Some(jed::gui::DropSide::Down) => Bounds::new(
                        point(content.origin.x, content.origin.y + content.size.height / 2.),
                        size(content.size.width, content.size.height / 2.),
                    ),
                });
                laid_groups.push(LaidGroup {
                    geom: GroupGeom {
                        id,
                        bar,
                        rect: content,
                        content: kind,
                        editor: CellRect::new(
                            ((content.origin.x - origin.x) / metrics.advance).round().max(0.) as u16 + editor_cells.x,
                            ((content.origin.y - origin.y) / metrics.line_height).round().max(0.) as u16
                                + editor_cells.y,
                            editor_cells.width,
                            editor_cells.height,
                        ),
                        editor_origin: content.origin
                            + point(
                                metrics.advance * f32::from(editor_cells.x),
                                metrics.line_height * f32::from(editor_cells.y),
                            ),
                        model,
                        tabs,
                        scroll,
                        max_scroll,
                        drop_x,
                        shade,
                        shell: None,
                        banner,
                        banner_view,
                        bars,
                    },
                    rows: text_rows,
                    diff,
                    hex,
                    shell,
                    md,
                    splash,
                });
            }
            root.forget_markdown(&markdown);
            let tab_tip = root.app.tab_tip_group().and_then(|(g, i)| {
                let geom = &laid_groups.iter().find(|lg| lg.geom.id == g)?.geom;
                let tab = geom.tabs.iter().find(|t| t.index == i)?;
                let cell_x = |p: Point<Pixels>| ((p.x - origin.x) / metrics.advance).floor() as u16;
                let cell_y = |p: Point<Pixels>| ((p.y - origin.y) / metrics.line_height).floor() as u16;
                let bar = CellRect::new(
                    cell_x(geom.bar.origin),
                    cell_y(geom.bar.origin),
                    (geom.bar.size.width / metrics.advance).floor() as u16,
                    (geom.bar.size.height / metrics.line_height).floor() as u16,
                );
                Some((bar, cell_x(tab.bounds.origin)))
            });
            // A tooltip over a terminal-area tab: placed from the terminal element's last layout.
            let tab_tip = tab_tip.or_else(|| {
                let (id, i) = root.app.tab_tip_group()?;
                let t = root.terminal.as_ref()?;
                let geom = t.view.group(id)?;
                let tab = geom.tabs.iter().find(|t| t.index == i)?;
                let cell_x = |p: Point<Pixels>| ((p.x - t.origin.x) / t.metrics.advance).floor() as u16;
                let cell_y = |p: Point<Pixels>| ((p.y - t.origin.y) / t.metrics.line_height).floor() as u16;
                let bar = CellRect::new(
                    cell_x(geom.bar.origin),
                    cell_y(geom.bar.origin),
                    (geom.bar.size.width / t.metrics.advance).floor() as u16,
                    (geom.bar.size.height / t.metrics.line_height).floor() as u16,
                );
                Some((bar, cell_x(tab.bounds.origin)))
            });
            let popups = root
                .app
                .fill_popups(&popup_areas, tab_tip, (window_cols as u16, window_rows as u16));
            let popup_ops = crate::popups::popup_ops(&root.app.theme, &popups, origin, &metrics);

            let (area, grid, cursor) = focused.unwrap_or((
                bounds,
                EditorGrid {
                    gutter_cols: 0,
                    text_cols: window_cols,
                    rows: window_rows,
                },
                None,
            ));
            let frame = Frame {
                bounds: area,
                metrics: metrics.clone(),
                grid,
                cursor,
                origin,
                window_cells: (window_cols as u16, window_rows as u16),
                area: AreaGeom {
                    groups: laid_groups.iter().map(|g| g.geom.clone()).collect(),
                    dividers,
                },
                layouts,
                popups: popups.clone(),
                find: find.clone(),
            };
            let has_keys = root.app.ui.focus == jed::gui::Focus::Find;
            let find = find.as_ref().map(|(v, at)| {
                let element = gpui::IntoElement::into_any_element(crate::find::find_widget(
                    &root.app.theme,
                    v,
                    has_keys,
                    &frame.metrics,
                    &root.fields,
                ));
                (element, *at)
            });
            Laid {
                find,
                frame,
                groups: laid_groups,
                divider_color,
                shade_color,
                cursor_color,
                editor,
                cursor_style,
                show_cursor,
                cursor: window_cursor,
                popups: popup_ops,
                tab_font,
                hovered_bar: root.tab_bar_hover,
            }
        })
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        laid: &mut Laid,
        window: &mut Window,
        cx: &mut App,
    ) {
        // The pointer's shape over the whole window (the side, panel, status and terminal
        // elements only report where the pointer is; this element paints every frame).
        if let Some(cursor) = laid.cursor {
            window.set_window_cursor_style(cursor);
        }
        let focus = self.root.read(cx).focus.clone();
        window.handle_input(
            &focus,
            gpui::ElementInputHandler::new(laid.frame.bounds, self.root.clone()),
            cx,
        );
        let frame = laid.frame.clone();
        self.root.update(cx, |root, _| root.frame = Some(frame.clone()));
        self.listen(&frame, bounds, window);

        let m = &laid.frame.metrics;
        let editor_bg = laid.editor.bg.map_or_else(Hsla::default, hsla);
        for g in &laid.groups {
            let geom = &g.geom;
            // The rows start below the banner and the find widget's pad (the content area), not
            // at its top; the banner and the widget are then painted above them.
            let editor = cell_bounds(
                geom.editor_origin,
                m,
                CellRect::new(0, 0, geom.editor.width, geom.editor.height),
            );
            match (&g.md, &g.rows, &g.diff, &g.hex, &g.shell) {
                (Some(md), ..) => md
                    .layout
                    .paint(geom.rect, md.sx, md.sy, md.selection, md.colors, window, cx),
                (None, Some(rows), ..) => paint_rows(rows, editor, m, laid, window, cx),
                (None, None, Some(diff), _, _) => {
                    paint_cells(&diff.base, &diff.rows, diff.cursor, editor, m, laid, window, cx)
                }
                (None, None, None, Some(hex), _) => {
                    paint_cells(&hex.base, &hex.rows, hex.cursor, editor, m, laid, window, cx)
                }
                (None, None, None, None, Some(term)) => {
                    paint_cells(&term.base, &term.rows, term.cursor, editor, m, laid, window, cx)
                }
                // No text: the splash for an empty group.
                (None, None, None, None, None) => {
                    window.paint_quad(fill(geom.rect, editor_bg));
                    for (x, y, text, style) in &g.splash {
                        let at = (geom.rect.origin.x, geom.rect.origin.y + m.line_height * f32::from(*y));
                        paint_text(text, usize::from(*x), style, &laid.editor, at, m, window, cx);
                    }
                }
            }
            if let Some(b) = &geom.banner {
                let at = (
                    geom.rect.origin.x,
                    geom.rect.origin.y + m.line_height * f32::from(b.row.y),
                );
                window.paint_quad(fill(
                    cell_bounds(geom.rect.origin, m, b.row),
                    colors(&b.base, &b.base).1.unwrap_or_default(),
                ));
                let none = Style::new();
                paint_text("⚠", usize::from(b.row.x) + 1, &b.icon, &none, at, m, window, cx);
                paint_text(
                    &b.message,
                    usize::from(b.row.x) + 3,
                    &b.base,
                    &b.base,
                    at,
                    m,
                    window,
                    cx,
                );
                for (x, label) in &b.buttons {
                    paint_text(label, usize::from(*x), &b.button, &b.base, at, m, window, cx);
                }
            }
            // The scroll bars and marks column, over the cells the rows left for them (in the
            // editor area, below the banner and the find pad).
            if let Some(bars) = &geom.bars {
                if let Some(bar) = &bars.vertical {
                    let area = cell_bounds(geom.editor_origin, m, bar.area);
                    paint_cells(&bar.base, &bar.rows, None, area, m, laid, window, cx);
                }
                if let Some(marks) = &bars.marks {
                    let area = cell_bounds(geom.editor_origin, m, marks.area);
                    paint_cells(&marks.base, &marks.rows, None, area, m, laid, window, cx);
                }
                if let Some(bar) = &bars.horizontal {
                    let area = cell_bounds(geom.editor_origin, m, bar.area);
                    paint_cells(&bar.base, &bar.rows, None, area, m, laid, window, cx);
                }
            }
        }
        self.root.update(cx, |root, cx| {
            for g in &laid.groups {
                paint_tab_bar(
                    &g.geom,
                    &root.app.theme,
                    &laid.tab_font,
                    laid.hovered_bar == Some(g.geom.id),
                    window,
                    cx,
                );
            }
        });
        for d in &laid.frame.area.dividers {
            window.paint_quad(fill(d.line, laid.divider_color));
        }
        for g in &laid.groups {
            if let Some(shade) = g.geom.shade {
                window.paint_quad(fill(shade, laid.shade_color));
            }
        }
        if let Some((find, at)) = laid.find.take() {
            use gpui::{ParentElement as _, Styled as _};
            let wrapper = gpui::div()
                .absolute()
                .left(at.x - bounds.origin.x)
                .top(at.y - bounds.origin.y)
                .w(bounds.size.width)
                .h(bounds.size.height)
                .child(find);
            let mut whole = gpui::IntoElement::into_any_element(wrapper);
            let space = bounds.size.map(gpui::AvailableSpace::Definite);
            whole.prepaint_as_root(bounds.origin, space, window, cx);
            whole.paint(window, cx);
        }
        // Over the find widget, as the TUI draws them and as the app hit-tests them.
        crate::popups::paint(&laid.popups, laid.frame.origin, m, window, cx);
        self.root.update(cx, |root, _| root.app.after_frame());
    }
}
fn clip_cells(text: &str, max: usize) -> String {
    let mut out = String::new();
    for g in text.graphemes(true) {
        if out.width() + g.width() > max {
            break;
        }
        out.push_str(g);
    }
    out
}

/// The neutral pointer shape (OSC 22's vocabulary, `App::pointer_for`) as gpui's cursor.
pub(crate) fn cursor_style_for(pointer: jed::gui::Pointer) -> gpui::CursorStyle {
    use gpui::CursorStyle;
    use jed::gui::Pointer;
    match pointer {
        Pointer::Default => CursorStyle::Arrow,
        Pointer::Text => CursorStyle::IBeam,
        Pointer::ColResize => CursorStyle::ResizeLeftRight,
        Pointer::RowResize => CursorStyle::ResizeUpDown,
        Pointer::Named("pointer") => CursorStyle::PointingHand,
        Pointer::Named("grab") => CursorStyle::OpenHand,
        Pointer::Named("grabbing") => CursorStyle::ClosedHand,
        Pointer::Named("crosshair") => CursorStyle::Crosshair,
        Pointer::Named("text") => CursorStyle::IBeam,
        Pointer::Named("vertical-text") => CursorStyle::IBeamCursorForVerticalLayout,
        Pointer::Named("ew-resize") => CursorStyle::ResizeLeftRight,
        Pointer::Named("ns-resize") => CursorStyle::ResizeUpDown,
        Pointer::Named(_) => CursorStyle::Arrow,
    }
}

/// A theme colour as gpui's.
pub(crate) fn hsla(c: Rgb) -> Hsla {
    gpui::rgb(u32::from(c.0) << 16 | u32::from(c.1) << 8 | u32::from(c.2)).into()
}

/// A style's colours with `base` for what it leaves open: (foreground, background if any).
/// Reversed swaps them, the editor's own colours standing in for an open side (a theme with
/// neither gives transparent black: colours come from the theme only).
fn colors(style: &Style, base: &Style) -> (Hsla, Option<Hsla>) {
    let fg = style.fg.or(base.fg).map_or_else(Hsla::default, hsla);
    if style.mods.contains(Mods::REVERSED) {
        let swapped_fg = style.bg.or(base.bg).map_or_else(Hsla::default, hsla);
        return (swapped_fg, Some(fg));
    }
    (fg, style.bg.map(hsla))
}

/// `text` split into the pieces shaped on their own: each grapheme that isn't one single-width
/// char (a wide char, a cluster) alone, the rest in stretches. Each is (the cell it starts at,
/// its text, its cells wide, forced to that width as one cell).
fn pieces(text: &str) -> Vec<(usize, &str, usize, bool)> {
    let mut out = Vec::new();
    let mut cell = 0;
    // Where the stretch of plain chars being collected starts: (byte, cell).
    let mut stretch: Option<(usize, usize)> = None;
    for (at, g) in text.grapheme_indices(true) {
        if g.width() == 1 && g.chars().count() == 1 {
            stretch.get_or_insert((at, cell));
            cell += 1;
            continue;
        }
        if let Some((byte, start)) = stretch.take() {
            out.push((start, &text[byte..at], cell - start, true));
        }
        let w = g.width().max(1);
        out.push((cell, g, w, false));
        cell += w;
    }
    if let Some((byte, start)) = stretch {
        out.push((start, &text[byte..], cell - start, true));
    }
    out
}

/// Paints `text` starting at cell `col` of the row at `y`: its background (when it has one), then
/// the glyphs. `text_x` is the x of cell 0.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_text(
    text: &str,
    col: usize,
    style: &Style,
    base: &Style,
    (text_x, y): (Pixels, Pixels),
    m: &Metrics,
    window: &mut Window,
    cx: &mut App,
) {
    let (fg, bg) = colors(style, base);
    let cells = text.width();
    let x = text_x + m.advance * col as f32;
    if let Some(bg) = bg
        && (style.mods.contains(Mods::REVERSED) || style.bg != base.bg)
    {
        let bounds = gpui::Bounds::new(point(x, y), size(m.advance * cells as f32, m.line_height));
        window.paint_quad(fill(bounds, bg));
    }
    let underline = (style.mods.contains(Mods::UNDERLINED) || style.underline.is_some()).then(|| UnderlineStyle {
        thickness: px(1.),
        color: Some(style.underline.map_or(fg, hsla)),
        // A coloured underline is a squiggle (diagnostics, spelling).
        wavy: style.underline.is_some(),
    });
    let strikethrough = style.mods.contains(Mods::CROSSED_OUT).then(|| StrikethroughStyle {
        thickness: px(1.),
        color: Some(fg),
    });
    let mut font = m.font.clone();
    if style.mods.contains(Mods::BOLD) {
        font = font.bold();
    }
    if style.mods.contains(Mods::ITALIC) {
        font = font.italic();
    }
    for (cell, piece, width, one_cell) in pieces(text) {
        if underline.is_none() && piece.trim().is_empty() {
            continue;
        }
        let run = TextRun {
            len: piece.len(),
            font: font.clone(),
            color: fg,
            background_color: None,
            underline,
            strikethrough,
        };
        // One cell of advance per char, or the piece's own width for a single wide grapheme.
        let force = if one_cell { m.advance } else { m.advance * width as f32 };
        let line =
            window
                .text_system()
                .shape_line(SharedString::from(piece.to_string()), m.font_size, &[run], Some(force));
        let at = point(x + m.advance * cell as f32, y);
        // A paint failure is a missing glyph at worst; the frame goes on.
        let _ = line.paint(at, m.line_height, TextAlign::Left, None, window, cx);
    }
}

/// The grapheme of `run` drawn at text column `col`, if it covers it.
fn char_at(run: &Run, col: usize) -> Option<&str> {
    let mut at = run.col;
    for g in run.text.graphemes(true) {
        let w = g.width().max(1);
        if (at..at + w).contains(&col) {
            return Some(g);
        }
        at += w;
    }
    None
}

/// Paints the whole layout: backgrounds, gutter, rulers, runs, then the primary cursor.
fn paint_rows(rows: &EditorRows, area: Bounds<Pixels>, m: &Metrics, laid: &Laid, window: &mut Window, cx: &mut App) {
    let origin = area.origin;
    let width = area.size.width;
    let text_x = origin.x + m.advance * rows.gutter_cols as f32;
    window.paint_quad(fill(area, rows.base.bg.map_or_else(Hsla::default, hsla)));
    let ruler_color = rows.ruler_style.fg.or(rows.ruler_style.bg).map(hsla);
    for (i, row) in rows.rows.iter().enumerate() {
        let y = origin.y + m.line_height * i as f32;
        if row.style.bg.is_some() && row.style.bg != rows.base.bg {
            let bounds = gpui::Bounds::new(point(origin.x, y), size(width, m.line_height));
            window.paint_quad(fill(bounds, row.style.bg.map_or_else(Hsla::default, hsla)));
        }
        if let Some((text, style)) = &row.number {
            paint_text(
                text,
                0,
                &rows.base.patch(*style),
                &rows.base,
                (origin.x, y),
                m,
                window,
                cx,
            );
        }
        if let Some((glyph, style)) = &row.marker {
            let col = rows.gutter_cols.saturating_sub(1);
            paint_text(
                glyph,
                col,
                &rows.base.patch(*style),
                &rows.base,
                (origin.x, y),
                m,
                window,
                cx,
            );
        }
        // Rulers show only where no text is.
        if let Some(color) = ruler_color {
            for &col in &rows.rulers {
                let covered = row.runs.iter().any(|r| r.col <= col && col < r.col + r.text.width());
                if !covered {
                    let bounds =
                        gpui::Bounds::new(point(text_x + m.advance * col as f32, y), size(px(1.), m.line_height));
                    window.paint_quad(fill(bounds, color));
                }
            }
        }
        for run in &row.runs {
            paint_text(&run.text, run.col, &run.style, &rows.base, (text_x, y), m, window, cx);
        }
    }
    if laid.show_cursor
        && let Some((col, row)) = rows.cursor
    {
        let at = point(text_x + m.advance * col as f32, origin.y + m.line_height * row as f32);
        match laid.cursor_style {
            CursorStyle::Line => {
                window.paint_quad(fill(
                    gpui::Bounds::new(at, size(px(2.), m.line_height)),
                    laid.cursor_color,
                ));
            }
            CursorStyle::Underline => {
                window.paint_quad(fill(
                    gpui::Bounds::new(at + point(px(0.), m.line_height - px(2.)), size(m.advance, px(2.))),
                    laid.cursor_color,
                ));
            }
            CursorStyle::Block => {
                window.paint_quad(fill(
                    gpui::Bounds::new(at, size(m.advance, m.line_height)),
                    laid.cursor_color,
                ));
                // The character under it, in the editor's background.
                let under = rows
                    .rows
                    .get(row)
                    .and_then(|r| r.runs.iter().find_map(|run| char_at(run, col)));
                if let Some(g) = under {
                    let inverse = Style {
                        fg: rows.base.bg,
                        ..Style::new()
                    };
                    paint_text(
                        g,
                        col,
                        &inverse,
                        &rows.base,
                        (text_x, origin.y + m.line_height * row as f32),
                        m,
                        window,
                        cx,
                    );
                }
            }
        }
    }
}

/// Paints a diff or hex tab's neutral rows: the base fill, then each row's runs (a diff's header,
/// line numbers, highlights and buttons, a hex tab's offsets, bytes and inspector are all runs of
/// the model), then the caret.
#[allow(clippy::too_many_arguments)]
fn paint_cells(
    base: &Style,
    rows: &[Vec<Run>],
    cursor: Option<(u16, u16)>,
    area: Bounds<Pixels>,
    m: &Metrics,
    laid: &Laid,
    window: &mut Window,
    cx: &mut App,
) {
    paint_cells_with(
        base,
        rows,
        cursor.filter(|_| laid.show_cursor),
        area,
        m,
        laid.cursor_style,
        laid.cursor_color,
        window,
        cx,
    );
}

/// `paint_cells`, with the caret's style and colour given (a panel's task terminal and the editor's
/// diff / hex / shell tabs share it).
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_cells_with(
    base: &Style,
    rows: &[Vec<Run>],
    cursor: Option<(u16, u16)>,
    area: Bounds<Pixels>,
    m: &Metrics,
    cursor_style: CursorStyle,
    cursor_color: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    let origin = area.origin;
    window.paint_quad(fill(area, base.bg.map_or_else(Hsla::default, hsla)));
    for (i, row) in rows.iter().enumerate() {
        let y = origin.y + m.line_height * i as f32;
        for run in row {
            paint_text(&run.text, run.col, &run.style, base, (origin.x, y), m, window, cx);
        }
    }
    if let Some((col, row)) = cursor {
        let at = point(
            origin.x + m.advance * f32::from(col),
            origin.y + m.line_height * f32::from(row),
        );
        let (offset, extent) = match cursor_style {
            CursorStyle::Underline => (point(px(0.), m.line_height - px(2.)), size(m.advance, px(2.))),
            _ => (point(px(0.), px(0.)), size(px(2.), m.line_height)),
        };
        window.paint_quad(fill(gpui::Bounds::new(at + offset, extent), cursor_color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_one_piece_and_wide_chars_stand_alone() {
        assert_eq!(pieces("hello"), vec![(0, "hello", 5, true)]);
        assert_eq!(
            pieces("a世b"),
            vec![(0, "a", 1, true), (1, "世", 2, false), (3, "b", 1, true)]
        );
        assert_eq!(pieces(""), vec![]);
        // A combining mark makes a cluster of its own, one cell wide.
        assert_eq!(pieces("e\u{301}x"), vec![(0, "e\u{301}", 1, false), (1, "x", 1, true)]);
    }

    #[test]
    fn cursor_shapes_map_the_neutral_vocabulary() {
        use gpui::CursorStyle;
        use jed::gui::Pointer;
        for (pointer, want) in [
            (Pointer::Default, CursorStyle::Arrow),
            (Pointer::Text, CursorStyle::IBeam),
            (Pointer::ColResize, CursorStyle::ResizeLeftRight),
            (Pointer::RowResize, CursorStyle::ResizeUpDown),
            (Pointer::Named("pointer"), CursorStyle::PointingHand),
            (Pointer::Named("grab"), CursorStyle::OpenHand),
            (Pointer::Named("grabbing"), CursorStyle::ClosedHand),
            (Pointer::Named("crosshair"), CursorStyle::Crosshair),
            (
                Pointer::Named("vertical-text"),
                CursorStyle::IBeamCursorForVerticalLayout,
            ),
            (Pointer::Named("wait"), CursorStyle::Arrow),
        ] {
            assert_eq!(cursor_style_for(pointer), want, "{pointer:?}");
        }
    }

    #[test]
    fn colours_reverse_with_the_editor_colours_for_open_sides() {
        let base = Style::new().fg(Rgb(1, 1, 1)).bg(Rgb(2, 2, 2));
        let (fg, bg) = colors(&Style::new().fg(Rgb(9, 9, 9)), &base);
        assert_eq!((fg, bg), (hsla(Rgb(9, 9, 9)), None));
        let reversed = Style::new().add_modifier(Mods::REVERSED);
        let (fg, bg) = colors(&reversed, &base);
        assert_eq!((fg, bg), (hsla(Rgb(2, 2, 2)), Some(hsla(Rgb(1, 1, 1)))));
    }
}
