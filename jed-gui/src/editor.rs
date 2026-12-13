//! The editor as a gpui `Element`: it lays the split tree out in pixels, paints each group's tab
//! bar in the UI font and its rows (`group_content`, the same row model the terminal UI paints)
//! as quads and shaped text on a fixed grid, then reports what it drew (`Frame`) back to the
//! `Root` for the mouse and the input method. Each run is shaped at its cell with a forced
//! advance, so proportional fallback glyphs and wide characters can't drift the grid.

use gpui::{
    App, Bounds, ContentMask, DispatchPhase, Element, ElementId, Entity, Font, GlobalElementId, Hsla,
    InspectorElementId, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollDelta, ScrollEvent, ShapedLine, SharedString, StrikethroughStyle, TextAlign, TextRun, UnderlineStyle, Window,
    fill, point, px, relative, size,
};
use jed::gui::jtui::style::{Mods, Rgb, Style};
use jed::gui::{
    CellRect, CursorStyle, DiffRows, DividerId, EditorGrid, EditorPopups, EditorRows, GroupContent, GroupContentFrame,
    GroupLayout, GroupLayouts, GroupRows, HexRows, MIN_THUMB_PX, MouseTarget, NodeView, PopupArea, PxThumb, Run,
    SIDE_STEP, ScrollTarget, SplitDir, TabBarModel, TabKind, TermRows,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::cell_glyphs;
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

    /// The cell `p` is in, counted from window `origin`: floored (the one conversion paint and
    /// hit-testing share), negative clamped to 0.
    pub(crate) fn cell_offset(&self, origin: Point<Pixels>, p: Point<Pixels>) -> (u16, u16) {
        (
            ((p.x - origin.x) / self.advance).floor().max(0.) as u16,
            ((p.y - origin.y) / self.line_height).floor().max(0.) as u16,
        )
    }
}

/// A gpui scroll delta as the core's fractional lines, `(columns, rows)`: a line delta is whole
/// notches (`notch` rows, the `mouse_wheel_scroll_lines` setting every wheel handler reads;
/// `SIDE_STEP` columns), pixels divide by the cell.
pub fn scroll_lines(delta: ScrollDelta, advance: Pixels, line_height: Pixels, notch: usize) -> (f32, f32) {
    match delta {
        ScrollDelta::Lines(l) => (l.x * SIDE_STEP as f32, l.y * notch as f32),
        ScrollDelta::Pixels(p) => (p.x / advance, p.y / line_height),
    }
}

/// One tab as the bar laid it out in pixels.
#[derive(Clone)]
pub struct TabGeom {
    pub index: usize,
    /// The tab's bounds, clipped to the bar.
    pub bounds: Bounds<Pixels>,
    /// The tab's whole x range in window pixels, before the bar clips it (a drop's gap is decided
    /// on its true midpoint).
    pub x0: Pixels,
    pub x1: Pixels,
    /// The close button's box, where its button or the dirty dot is painted.
    pub button: Bounds<Pixels>,
    /// The close button, when it is shown: on the hovered tab, and on the active tab unless it is
    /// dirty (a dirty tab shows its dot until hovered).
    pub close: Option<Bounds<Pixels>>,
    /// The label, clipped to the tab's room.
    pub label: String,
    /// The clipped label's width, for the description's x.
    pub label_w: Pixels,
    pub description: Option<String>,
    pub kind: TabKind,
    pub dirty: bool,
    /// The file is gone from disk: its label carries " (deleted)" in `tab.deleted`.
    pub deleted: bool,
    /// A shell tab's state glyph's theme key (the label's last character).
    pub mark: Option<&'static str>,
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
    /// How many rows the drawn text is below the cells the core mapped popup anchors and the
    /// lightbulb to (the model's target, from the row's `top_frac` up): negative, the offset
    /// and an animation's remaining distance.
    pub row_shift: f32,
    pub model: TabBarModel,
    pub tabs: Vec<TabGeom>,
    /// How far the tab strip is scrolled, and how far it may.
    pub scroll: f32,
    pub max_scroll: f32,
    /// The strip's scroll bar thumb, while the pointer is over an overflowing bar.
    pub thumb: Option<Bounds<Pixels>>,
    /// The gap a dragged tab would land in, on the bar's pixels.
    pub drop_x: Option<f32>,
    /// The zone a dragged tab would drop on in this content (the whole of it, or a half), as
    /// painted this frame: easing towards a new zone over `style::DROP_ANIM_MS`.
    pub shade: Option<Bounds<Pixels>>,
    /// The shell grid, for a terminal-area group (the element keeps the rows).
    pub shell: Option<TermRows>,
    /// A changed-on-disk banner: its row (local cells), resolved colours and parts.
    pub banner: Option<LaidBanner>,
    /// The banner view the frontend hit-tests (cells local to the group).
    pub banner_view: Option<jed::gui::BannerView>,
    /// The breadcrumbs row (below the banner): resolved colours and crumbs.
    pub crumbs: Option<LaidCrumbs>,
    /// Its symbol crumbs the frontend hit-tests (cells local to the group).
    pub crumbs_hit: Option<jed::gui::BreadcrumbsHit>,
}

impl GroupGeom {
    /// A group laid out from its chrome (`lay_group_chrome`), what its content shows and the
    /// editor cells `group_content` gave (relative to its content area); `origin` is the element's
    /// top left (the cells are the element's).
    pub(crate) fn new(
        id: jed::gui::GroupId,
        chrome: GroupChrome,
        content: GroupContent,
        editor_cells: CellRect,
        m: &Metrics,
        origin: Point<Pixels>,
    ) -> GroupGeom {
        let (x, y) = m.cell_offset(origin, chrome.content.origin);
        GroupGeom {
            id,
            bar: chrome.bar,
            rect: chrome.content,
            content,
            editor: CellRect::new(
                x.saturating_add(editor_cells.x),
                y.saturating_add(editor_cells.y),
                editor_cells.width,
                editor_cells.height,
            ),
            editor_origin: chrome.content.origin
                + point(
                    m.advance * f32::from(editor_cells.x),
                    m.line_height * f32::from(editor_cells.y),
                ),
            row_shift: 0.,
            model: chrome.model,
            tabs: chrome.tabs,
            scroll: chrome.scroll,
            max_scroll: chrome.max_scroll,
            thumb: chrome.thumb,
            drop_x: chrome.drop_x,
            shade: chrome.shade,
            shell: None,
            banner: None,
            banner_view: None,
            crumbs: None,
            crumbs_hit: None,
        }
    }

    /// The editor-local cell under `p` (negative above or left of the rows).
    pub(crate) fn content_cell(&self, m: &Metrics, p: Point<Pixels>) -> (i32, i32) {
        let d = p - self.editor_origin;
        ((d.x / m.advance).floor() as i32, (d.y / m.line_height).floor() as i32)
    }

    /// `content_cell` for a drag's point: the row is the one drawn under `p` when the group's
    /// rows are scrolled by a fraction (`hits.top_frac`). A diff's header row stays put; a drag
    /// point is clamped by the core, so a hex tab's inspector side needs no care.
    pub(crate) fn drag_cell(&self, m: &Metrics, p: Point<Pixels>, hits: Option<&jed::gui::GroupHits>) -> (i32, i32) {
        let (col, mut row) = self.content_cell(m, p);
        if let Some(h) = hits.filter(|h| h.top_frac > 0.) {
            let y = (p.y - self.editor_origin.y) / m.line_height;
            if h.diff.is_none() || y >= 1. {
                row = (y + h.top_frac).floor() as i32;
            }
        }
        (col, row)
    }

    /// The gap a tab dropped at window x `x` lands in: after every laid-out tab whose whole
    /// (unclipped) midpoint is left of `x`, counted from the first laid-out tab's index (a
    /// scrolled strip's earlier tabs are before it); the bar's empty end is after the last tab.
    pub(crate) fn gap_at(&self, x: Pixels) -> usize {
        let first = self.tabs.first().map_or(0, |t| t.index);
        first + self.tabs.iter().filter(|t| (t.x0 + t.x1) / 2. < x).count()
    }
}

/// The colours every area's chrome paints with, from the theme.
#[derive(Clone, Copy)]
pub(crate) struct ChromeColors {
    pub divider: Hsla,
    /// `editorGroup.dropBackground` at `style::DROP_SHADE_ALPHA`.
    pub shade: Hsla,
    pub cursor: Hsla,
}

impl ChromeColors {
    pub(crate) fn of(theme: &jed::gui::Theme) -> ChromeColors {
        let editor = theme.neutral("editor");
        let divider = theme.neutral("editorGroup.border");
        ChromeColors {
            divider: divider.fg.or(divider.bg).map_or_else(Hsla::default, hsla),
            shade: drop_shade_color(theme),
            cursor: theme
                .neutral("editorCursor.foreground")
                .fg
                .or(editor.fg)
                .map_or_else(Hsla::default, hsla),
        }
    }
}

/// `editorGroup.dropBackground` at `style::DROP_SHADE_ALPHA` (a group's zone and the hidden
/// terminal area's strip).
pub(crate) fn drop_shade_color(theme: &jed::gui::Theme) -> Hsla {
    let shade = theme.neutral("editorGroup.dropBackground");
    shade
        .bg
        .or(shade.fg)
        .map_or_else(Hsla::default, |c| hsla(c).opacity(style::DROP_SHADE_ALPHA))
}

/// A group's chrome in pixels: its tab bar and the content area under it (and the cells that
/// fit there), the laid-out tab strip with its scroll, thumb and drop gap, and the drop shade.
pub(crate) struct GroupChrome {
    pub bar: Bounds<Pixels>,
    pub content: Bounds<Pixels>,
    pub cols: u16,
    pub rows: u16,
    pub model: TabBarModel,
    pub tabs: Vec<TabGeom>,
    pub scroll: f32,
    pub max_scroll: f32,
    pub thumb: Option<Bounds<Pixels>>,
    pub drop_x: Option<f32>,
    pub shade: Option<Bounds<Pixels>>,
    /// The shade is still easing between zones: the element asks for another frame.
    pub animating: bool,
}

/// Lays group `id`'s chrome out in `area` (either area's groups): the bar on its side, the tab
/// strip from the root's hover / reveal / pixel scroll (which it keeps), the scroll bar thumb
/// on hover, and the drop shade eased towards the core's zone (`Root::ease_shade`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn lay_group_chrome(
    root: &mut Root,
    id: jed::gui::GroupId,
    area: Bounds<Pixels>,
    f: &TabFont,
    system: &gpui::WindowTextSystem,
    m: &Metrics,
    now: std::time::Instant,
    reduce_motion: bool,
) -> GroupChrome {
    let (bar, content) = split_bar(area, root.app.settings.tabs_at_bottom);
    let (cols, rows) = m.cells(content);
    let (cols, rows) = (
        cols.min(usize::from(u16::MAX)) as u16,
        rows.min(usize::from(u16::MAX)) as u16,
    );
    let model = root.app.tab_bar_model(id).unwrap_or_default();
    let hovered = root.tab_hover.filter(|(g, _)| *g == id).map(|(_, i)| i);
    let reveal = root.tab_reveal.remove(&id);
    let scroll = root.tab_scroll.get(&id).copied().unwrap_or(0.);
    let (tabs, scroll, max_scroll, drop_x) = layout_tabs(&model, bar, f, system, hovered, scroll, reveal);
    root.tab_scroll.insert(id, scroll);
    let thumb = (root.tab_bar_hover == Some(id))
        .then(|| strip_thumb(bar, scroll, max_scroll))
        .flatten();
    let target = root.app.tab_drop_zone(id).map(|side| drop_shade(content, side));
    let (shade, animating) = root.ease_shade(id, target, now, reduce_motion);
    GroupChrome {
        bar,
        content,
        cols,
        rows,
        model,
        tabs,
        scroll,
        max_scroll,
        thumb,
        drop_x,
        shade,
        animating,
    }
}

/// The tab strip's scroll bar thumb at `bar`'s bottom edge for a strip scrolled `scroll` of
/// `max_scroll` (`None` when it doesn't overflow): the bar's share of the strip wide (at least
/// `style::TAB_SCROLLBAR_MIN_THUMB`), as far along as the strip is scrolled.
pub(crate) fn strip_thumb(bar: Bounds<Pixels>, scroll: f32, max_scroll: f32) -> Option<Bounds<Pixels>> {
    if max_scroll <= 0.5 {
        return None;
    }
    let bar_w = f32::from(bar.size.width);
    let total = max_scroll + bar_w;
    let width = (bar_w * bar_w / total).max(style::TAB_SCROLLBAR_MIN_THUMB).min(bar_w);
    let x = f32::from(bar.origin.x) + scroll.clamp(0., max_scroll) / max_scroll * (bar_w - width);
    let y = f32::from(bar.origin.y + bar.size.height) - style::TAB_SCROLLBAR_INSET - style::TAB_SCROLLBAR;
    Some(Bounds::new(
        point(px(x), px(y)),
        size(px(width), px(style::TAB_SCROLLBAR)),
    ))
}

/// A drop shade easing from one zone to the next (`Root::ease_shade`): from `from` to `to` over
/// `style::DROP_ANIM_MS`, starting at `start`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ShadeAnim {
    pub from: Bounds<Pixels>,
    pub to: Bounds<Pixels>,
    pub start: std::time::Instant,
}

impl ShadeAnim {
    /// The shade at `now` (an ease-out cubic), and whether it is still moving.
    pub(crate) fn at(&self, now: std::time::Instant) -> (Bounds<Pixels>, bool) {
        let total = std::time::Duration::from_millis(style::DROP_ANIM_MS);
        let elapsed = now.saturating_duration_since(self.start);
        if elapsed >= total {
            return (self.to, false);
        }
        let t = elapsed.as_secs_f32() / total.as_secs_f32();
        let e = 1. - (1. - t).powi(3);
        let mix = |a: Pixels, b: Pixels| a + (b - a) * e;
        (
            Bounds::new(
                point(
                    mix(self.from.origin.x, self.to.origin.x),
                    mix(self.from.origin.y, self.to.origin.y),
                ),
                size(
                    mix(self.from.size.width, self.to.size.width),
                    mix(self.from.size.height, self.to.size.height),
                ),
            ),
            true,
        )
    }
}

/// A group's text scroll easing from where it was drawn to the model's target (an absolute row,
/// `View::top_rows`; `Root::ease_scroll`), over `style::SCROLL_ANIM_MS`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScrollAnim {
    /// What the scroll belongs to (`EditorRows::scroll_key`): a different one jumps.
    pub key: u64,
    pub from: f64,
    pub to: f64,
    pub start: std::time::Instant,
}

impl ScrollAnim {
    /// The row drawn at `now` (an ease-out cubic), and whether it is still moving.
    pub(crate) fn at(&self, now: std::time::Instant) -> (f64, bool) {
        let total = std::time::Duration::from_millis(style::SCROLL_ANIM_MS);
        let elapsed = now.saturating_duration_since(self.start);
        if elapsed >= total {
            return (self.to, false);
        }
        let t = elapsed.as_secs_f64() / total.as_secs_f64();
        let e = 1. - (1. - t).powi(3);
        (self.from + (self.to - self.from) * e, true)
    }
}

/// A group's content split into its tab bar and the area left for its rows (`at_bottom` picks
/// the side; the rows' height never goes negative).
pub(crate) fn split_bar(content: Bounds<Pixels>, at_bottom: bool) -> (Bounds<Pixels>, Bounds<Pixels>) {
    let bar = px(style::TAB_HEIGHT);
    let rest = (content.size.height - bar).max(px(0.));
    if at_bottom {
        (
            Bounds::new(
                point(content.origin.x, content.origin.y + rest),
                size(content.size.width, bar),
            ),
            Bounds::new(content.origin, size(content.size.width, rest)),
        )
    } else {
        (
            Bounds::new(content.origin, size(content.size.width, bar)),
            Bounds::new(
                point(content.origin.x, content.origin.y + bar),
                size(content.size.width, rest),
            ),
        )
    }
}

/// The half of `content` a tab drop would take, or all of it for a move into the group.
pub(crate) fn drop_shade(content: Bounds<Pixels>, side: Option<jed::gui::DropSide>) -> Bounds<Pixels> {
    use jed::gui::DropSide;
    match side {
        None => content,
        Some(DropSide::Left) => Bounds::new(content.origin, size(content.size.width / 2., content.size.height)),
        Some(DropSide::Right) => Bounds::new(
            point(content.origin.x + content.size.width / 2., content.origin.y),
            size(content.size.width / 2., content.size.height),
        ),
        Some(DropSide::Up) => Bounds::new(content.origin, size(content.size.width, content.size.height / 2.)),
        Some(DropSide::Down) => Bounds::new(
            point(content.origin.x, content.origin.y + content.size.height / 2.),
            size(content.size.width, content.size.height / 2.),
        ),
    }
}

/// What a press at `p` hits on a group's tab bar: its close button, the tab, or the bar itself.
pub(crate) fn bar_target_at(g: &GroupGeom, p: Point<Pixels>) -> Option<MouseTarget> {
    if !g.bar.contains(&p) {
        return None;
    }
    if let Some(t) = g.tabs.iter().find(|t| t.close.is_some_and(|c| c.contains(&p))) {
        return Some(MouseTarget::TabClose(g.id, t.index));
    }
    if let Some(t) = g.tabs.iter().find(|t| t.bounds.contains(&p)) {
        return Some(MouseTarget::Tab(g.id, t.index));
    }
    Some(MouseTarget::TabBar(g.id))
}

/// A splash group's lines and cells (the neutral `splash_items` in the editor's style).
pub(crate) fn splash_rows(app: &jed::gui::App, cols: u16, rows: u16, editor: &Style) -> Vec<(u16, u16, String, Style)> {
    jed::gui::splash_items(cols, rows)
        .into_iter()
        .map(|i| (i.x, i.y, i.text, editor.patch(app.theme.neutral(i.key))))
        .collect()
}

/// One split divider as the pixel layout placed it: its 1 px line, 4 px grab band and the split's
/// whole area (for a drag's ratio).
#[derive(Clone)]
pub struct DividerGeom {
    pub id: DividerId,
    pub line: Bounds<Pixels>,
    pub grip: Bounds<Pixels>,
    pub parent: Bounds<Pixels>,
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
    /// The focused group's rows (below the changed-on-disk banner and the find widget's pad).
    pub bounds: Bounds<Pixels>,
    pub metrics: Metrics,
    /// The focused group's editor grid.
    pub grid: EditorGrid,
    /// The primary cursor's cell in the text area.
    pub cursor: Option<(usize, usize)>,
    /// The workspace's top left (the whole element) and its groups and dividers.
    pub origin: Point<Pixels>,
    /// The element's size in cells (the GUI tests' cell math reads it).
    #[cfg(test)]
    pub window_cells: (u16, u16),
    /// The element's bounds: the editor area the cheat sheet and the Keyboard Shortcuts view sit
    /// over (the tests check `Root`'s layout of them against it).
    #[allow(dead_code)]
    pub workspace: Bounds<Pixels>,
    pub area: AreaGeom,
    /// Every group's small hit data, for the app's pointer entries.
    pub layouts: GroupLayouts,
    /// The editor popups' content and anchors (the boxes are the element's own).
    pub popups: EditorPopups,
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

    /// The top, length (pixels) and thumb of `target`'s pixel bar in group `g` (the GUI's vertical
    /// text bar, `App::bar_in_pixels`): `None` for any other bar.
    pub(crate) fn px_track(&self, g: &GroupGeom, target: ScrollTarget) -> Option<(Pixels, f32, PxThumb)> {
        let ScrollTarget::Group(id) = target else {
            return None;
        };
        let bar = self.layouts.get(id)?.bars.as_ref()?.vertical.as_ref()?;
        let px = bar.px?;
        let track = cell_bounds(g.editor_origin, &self.metrics, bar.track);
        Some((track.origin.y, f32::from(track.size.height), px))
    }

    /// The cell inside `g`'s content area under `p` (negative above or left of it).
    pub fn content_cell(&self, g: &GroupGeom, p: Point<Pixels>) -> (i32, i32) {
        g.content_cell(&self.metrics, p)
    }

    /// `content_cell` for a drag's point (`GroupGeom::drag_cell`).
    pub fn drag_cell(&self, g: &GroupGeom, p: Point<Pixels>) -> (i32, i32) {
        g.drag_cell(&self.metrics, p, self.layouts.get(g.id))
    }

    /// What the pointer at `p` is over: a divider, a tab's close / the tab / its bar, a banner's
    /// action, a scroll bar, or a group's content (through the core's `group_content_target`).
    /// The find widget and the popups are their own elements and resolve their own presses.
    pub fn target(&self, app: &mut jed::gui::App, p: Point<Pixels>) -> MouseTarget {
        use jed::gui::{MouseTarget, Special};
        if app.prompt.is_some() {
            return MouseTarget::Nothing;
        }
        if let Some(d) = self.area.divider_at(p) {
            return MouseTarget::Divider(d.id.clone());
        }
        if let Some(target) = self.area.groups.iter().find_map(|g| bar_target_at(g, p)) {
            return target;
        }
        let Some(g) = self.area.group_at(p) else {
            return MouseTarget::Nothing;
        };
        let (col, row) = self.content_cell(g, p);
        // The banner is painted at its exact pixels (from the content's origin): hit-test it
        // there, not through a cell, so its buttons don't miss by a cell's fraction.
        if let Some(b) = &g.banner_view
            && cell_bounds(g.rect.origin, &self.metrics, b.hit.row).contains(&p)
        {
            let action = b
                .hit
                .actions
                .iter()
                .find(|(r, _)| cell_bounds(g.rect.origin, &self.metrics, *r).contains(&p))
                .map(|(_, action)| *action);
            return MouseTarget::Banner(g.id, action);
        }
        // The breadcrumbs row likewise.
        if let Some(b) = &g.crumbs_hit
            && cell_bounds(g.rect.origin, &self.metrics, b.row).contains(&p)
        {
            let depth = b
                .symbols
                .iter()
                .find(|(r, _)| cell_bounds(g.rect.origin, &self.metrics, *r).contains(&p))
                .map(|(_, d)| *d);
            return MouseTarget::Breadcrumbs(g.id, depth);
        }
        let hits = self.layouts.get(g.id);
        let mut target = app.group_content_target(g.id, hits, col, row);
        // A partly scrolled text region is hit `top_frac` of a row further down (the bars and
        // banner are not scrolled).
        if let Some(h) = hits
            && h.top_frac > 0.
            && matches!(target, MouseTarget::Editor(_))
        {
            let y = (p.y - g.editor_origin.y) / self.metrics.line_height;
            // A diff's header row and a hex tab's inspector (right of the rows) are not scrolled.
            let pinned = h.diff.is_some() && y < 1.;
            let aside = h
                .hex
                .as_ref()
                .is_some_and(|(text, _)| col >= i32::from(text.x + text.width));
            if !pinned && !aside {
                target = app.group_content_target(g.id, hits, col, (y + h.top_frac).floor() as i32);
            }
        }
        // The pixel bar: the pointer along the track in pixels, and whether the pixel thumb is under it.
        if let MouseTarget::ScrollBar(bar) = &mut target
            && let Some((top, len, px)) = self.px_track(g, bar.target)
        {
            let along = f32::from(p.y - top).clamp(0., len);
            bar.along = along as u16;
            bar.len = len as u16;
            bar.thumb = px
                .scroll
                .thumb_px(px.frac, len, MIN_THUMB_PX)
                .map(|(start, l)| along >= start && along <= start + l)
                .filter(|_| px.scroll.shown);
        }
        // The lightbulb is hit in the pixels its gutter cells are painted at: its cells are the
        // group's editor-local ones, from where its rows start (below the banner and find pad).
        if let MouseTarget::Editor(hit) = &mut target
            && let Some((group, rect)) = self.popups.bulb
            && group == g.id
            && {
                let mut b = cell_bounds(g.editor_origin, &self.metrics, rect);
                b.origin.y += self.metrics.line_height * g.row_shift;
                b.contains(&p)
            }
        {
            hit.special = Special::Bulb(group);
        }
        target
    }
}

/// The pixel bounds of cells `r` counted from `origin`.
pub(crate) fn cell_bounds(origin: Point<Pixels>, m: &Metrics, r: CellRect) -> Bounds<Pixels> {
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

impl TabFont {
    /// The window's UI font at `style::TAB_TEXT`.
    pub(crate) fn of(window: &Window) -> TabFont {
        TabFont {
            font: window.text_style().font(),
            size: px(style::TAB_TEXT),
        }
    }
}

/// Shapes `text` in the tab font once.
fn shape_ui(system: &gpui::WindowTextSystem, f: &TabFont, text: &str) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: f.font.clone(),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    system.shape_line(SharedString::from(text.to_string()), f.size, &[run], None)
}

/// Measures `text` in the tab font.
fn ui_width(system: &gpui::WindowTextSystem, f: &TabFont, text: &str) -> Pixels {
    if text.is_empty() {
        return px(0.);
    }
    shape_ui(system, f, text).width()
}

/// `text` cut with an ellipsis to fit `max` pixels, from its line shaped once: the cut is the
/// last grapheme whose x plus the ellipsis still fits.
fn fit_shaped(
    system: &gpui::WindowTextSystem,
    f: &TabFont,
    line: &ShapedLine,
    text: &str,
    max: Pixels,
) -> (String, Pixels) {
    if line.width() <= max || text.is_empty() {
        return (text.to_string(), line.width());
    }
    let ellipsis = shape_ui(system, f, "…");
    let room = (max - ellipsis.width()).max(px(0.));
    let mut cuts: Vec<usize> = text.grapheme_indices(true).map(|(at, _)| at).collect();
    cuts.push(text.len());
    let i = cuts.partition_point(|&at| line.x_for_index(at) <= room);
    let end = cuts[i.saturating_sub(1)];
    let mut out = text[..end].to_string();
    out.push('…');
    (out, line.x_for_index(end) + ellipsis.width())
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
    // The files a tab shows, with "(deleted)" after a file gone from disk (as the TUI's tab bar).
    let titles: Vec<String> = model
        .tabs
        .iter()
        .map(|t| {
            if t.deleted {
                format!("{} (deleted)", t.title)
            } else {
                t.title.clone()
            }
        })
        .collect();
    // Each title and description shaped once, for its width and its clipped form.
    let labels: Vec<ShapedLine> = titles.iter().map(|t| shape_ui(system, f, t)).collect();
    let descs: Vec<Option<ShapedLine>> = model
        .tabs
        .iter()
        .map(|t| t.description.as_ref().map(|d| shape_ui(system, f, d)))
        .collect();
    // Each tab's width first, from its whole label and description.
    let widths: Vec<f32> = model
        .tabs
        .iter()
        .enumerate()
        .map(|(i, _)| {
            let desc = descs[i].as_ref().map_or(px(0.), |d| d.width() + px(style::TAB_GAP));
            (f32::from(labels[i].width()) + f32::from(desc) + fixed).clamp(style::TAB_MIN_WIDTH, style::TAB_MAX_WIDTH)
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
        let label_max = px(room).min(labels[i].width());
        let (label, lw) = fit_shaped(system, f, &labels[i], &titles[i], label_max);
        // A shell's state glyph (its label's last character) keeps its own colour when the
        // fitted label still ends with it (not clipped away by the ellipsis).
        let mark = item.mark.filter(|_| {
            let last = titles[i].graphemes(true).next_back().unwrap_or("");
            label.ends_with(last)
        });
        let mut description = None;
        if let (Some(line), Some(desc)) = (&descs[i], &item.description) {
            let left = room - f32::from(lw) - style::TAB_GAP;
            if left > style::TAB_DESC_MIN {
                let (d, _) = fit_shaped(system, f, line, desc, px(left));
                if !d.is_empty() {
                    description = Some(d);
                }
            }
        }
        let bounds = Bounds::new(
            point(bar.origin.x + px(left), bar.origin.y),
            size(px(right - left), bar.size.height),
        );
        let button = Bounds::new(
            point(
                bar.origin.x + px(right.max(left) - style::TAB_PAD - style::TAB_CLOSE),
                bar.origin.y + (bar.size.height - px(style::TAB_CLOSE)) / 2.,
            ),
            size(px(style::TAB_CLOSE), px(style::TAB_CLOSE)),
        );
        // VS Code: the close button on the hovered tab, and on the active one unless it is dirty
        // (its dot stays until the pointer is on it).
        let shown_close = hovered == Some(i) || (item.active && !item.dirty);
        tabs.push(TabGeom {
            index: i,
            bounds,
            x0: bar.origin.x + px(x0),
            x1: bar.origin.x + px(x1),
            button,
            close: shown_close.then_some(button),
            label,
            label_w: lw,
            description,
            kind: item.kind,
            dirty: item.dirty,
            deleted: item.deleted,
            mark,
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

/// Paints a group's tab bar: its background, the tabs (in the UI font), the separators, the
/// close buttons / dirty dots, the drag gap, and the thin scroll bar on hover. `origin` is the
/// editor element's top left.
pub(crate) fn paint_tab_bar(g: &GroupGeom, theme: &jed::gui::Theme, f: &TabFont, window: &mut Window, cx: &mut App) {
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
        let name_style = if tab.deleted {
            style.patch(theme.neutral("tab.deleted"))
        } else {
            style
        };
        let bg = style.bg.map_or(bar_bg, hsla);
        let fg = name_style.fg.map_or_else(Hsla::default, hsla);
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
        // The icon, label and description sit on the tab's unclipped x and are masked to its
        // clipped bounds, so a tab cut off at either edge of the strip shows only its visible part.
        window.with_content_mask(Some(ContentMask { bounds: tab.bounds }), |window| {
            let icon = style::kind_glyph(tab.kind);
            paint_ui(icon, tab.x0 + px(style::TAB_PAD), y, f, dim, window, cx);
            let label_x = tab.x0 + px(style::TAB_PAD + style::TAB_ICON + style::TAB_GAP);
            paint_ui(&tab.label, label_x, y, f, fg, window, cx);
            // A shell's last character (its state glyph) in the state's own colour.
            if let Some(mark) = tab.mark
                && let Some(glyph) = tab.label.graphemes(true).next_back()
            {
                let prefix = &tab.label[..tab.label.len() - glyph.len()];
                let at = label_x + ui_width(window.text_system(), f, prefix);
                let color = theme.neutral(mark).fg.map_or(fg, hsla);
                paint_ui(glyph, at, y, f, color, window, cx);
            }
            if let Some(desc) = &tab.description {
                paint_ui(desc, label_x + tab.label_w + px(style::TAB_GAP), y, f, dim, window, cx);
            }
        });
        if tab.close.is_some() {
            paint_ui_centred("×", tab.button, f, fg, window, cx);
        } else if tab.dirty {
            // A dirty tab shows a dot in the close button's place until the pointer is on it.
            paint_ui_centred("●", tab.button, f, fg, window, cx);
        }
    }
    if let Some(drop) = g.drop_x {
        let x = g.bar.origin.x + px(drop);
        let line = Bounds::new(
            point(
                x - px(style::DROP_MARKER_W / 2.),
                g.bar.origin.y + px(style::DROP_MARKER_INSET),
            ),
            size(
                px(style::DROP_MARKER_W),
                (g.bar.size.height - px(2. * style::DROP_MARKER_INSET)).max(px(0.)),
            ),
        );
        let color = theme
            .neutral("tab.dropMarker")
            .bg
            .or(theme.neutral("tab.dropMarker").fg)
            .map_or_else(Hsla::default, hsla);
        window.paint_quad(fill(line, color));
    }
    // The strip's thin scroll bar, laid out while the pointer is over an overflowing bar.
    if let Some(thumb) = g.thumb {
        let color = theme
            .neutral("scrollbarSlider.hoverBackground")
            .bg
            .or(theme.neutral("scrollbarSlider.hoverBackground").fg)
            .map_or_else(Hsla::default, hsla);
        window.paint_quad(fill(thumb, color));
    }
    // The group's number / terminal key at the bar's right end.
    if let Some(number) = &g.model.number {
        let w = ui_width(window.text_system(), f, number);
        let x = g.bar.origin.x + g.bar.size.width - w - px(style::TAB_NUMBER_PAD);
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
    let _ = line.paint(
        point(x, y),
        f.size * style::UI_LINE_HEIGHT,
        TextAlign::Left,
        None,
        window,
        cx,
    );
}

/// Paints `text` in the UI font centred in `bounds` (a tab's close button or dirty dot).
pub(crate) fn paint_ui_centred(
    text: &str,
    bounds: Bounds<Pixels>,
    f: &TabFont,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    let w = ui_width(window.text_system(), f, text);
    let line_h = f.size * style::UI_LINE_HEIGHT;
    let x = bounds.origin.x + (bounds.size.width - w) / 2.;
    let y = bounds.origin.y + (bounds.size.height - line_h) / 2.;
    paint_ui(text, x, y, f, color, window, cx);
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
    /// moves with the button held (or while a tab press is held) and the release anywhere (a drag
    /// leaves the window's edge).
    fn listen(&self, metrics: &Metrics, whole: Bounds<Pixels>, window: &mut Window) {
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
        // Every buttonless move, wherever it is: a surface that sets no shape of its own gets the
        // normal arrow (`Root::watch_pointer`). A drag keeps the shape it set.
        let root = self.root.clone();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _window, cx| {
            if phase == DispatchPhase::Capture && ev.pressed_button.is_none() {
                root.update(cx, |r, cx| r.watch_pointer(cx));
            }
        });
        let root = self.root.clone();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            let dragging = ev.pressed_button == Some(MouseButton::Left);
            // While a tab press is held, every move is the drag's (over the status bar or the side
            // panel too): a move with no button means its release went unseen.
            if dragging || whole.contains(&ev.position) || root.read(cx).tab_pressed() {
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
        let root = self.root.clone();
        window.on_mouse_event(move |ev: &gpui::PinchEvent, phase, _window, cx| {
            if phase == DispatchPhase::Bubble && whole.contains(&ev.position) {
                root.update(cx, |r, cx| r.pinch(ev.delta, ev.position, cx));
            }
        });
        let (root, advance, line_height) = (self.root.clone(), metrics.advance, metrics.line_height);
        window.on_mouse_event(move |ev: &ScrollEvent, phase, _window, cx| {
            if phase == DispatchPhase::Bubble && whole.contains(&ev.position) {
                // Positive is content moving down (scrolling up).
                root.update(cx, |r, cx| {
                    let notch = r.app.settings.mouse_wheel_scroll_lines;
                    let (dx, dy) = scroll_lines(ev.delta, advance, line_height, notch);
                    r.wheel(dx, dy, ev.position, ev.modifiers, cx)
                });
            }
        });
    }
}

/// A changed-on-disk banner's row: its local cells, resolved colours and parts.
#[derive(Clone)]
pub struct LaidBanner {
    pub row: CellRect,
    pub base: Style,
    pub icon: Style,
    pub button: Style,
    pub message: String,
    /// Each button's start column in the row and its label (padded as in the TUI).
    pub buttons: Vec<(u16, String)>,
}

/// A breadcrumbs row: its local cells and each crumb's resolved text and colours.
#[derive(Clone)]
pub struct LaidCrumbs {
    pub row: CellRect,
    pub base: Style,
    pub trimmed: bool,
    pub parts: Vec<LaidCrumb>,
}

/// One crumb of a `LaidCrumbs`: its column in the row, an optional icon, the text cut to its
/// room and whether a ` › ` follows.
#[derive(Clone)]
pub struct LaidCrumb {
    pub x: u16,
    pub width: u16,
    pub icon: Option<(char, Style)>,
    pub text: String,
    pub style: Style,
    pub separator: bool,
}

/// One group as `prepaint` resolved it for `paint` (its geometry is in the `Frame`).
struct LaidGroup {
    id: jed::gui::GroupId,
    rows: Option<EditorRows>,
    diff: Option<DiffRows>,
    hex: Option<HexRows>,
    shell: Option<TermRows>,
    md: Option<LaidMarkdown>,
    image: Option<crate::image::LaidImage>,
    splash: Vec<(u16, u16, String, Style)>,
}

impl LaidGroup {
    /// The background of the cells this group paints (`None` for the theme's editor colour):
    /// it also fills the strip past the last whole cell, as a content area is rarely a whole
    /// number of cells.
    fn cells_bg(&self) -> Option<Rgb> {
        match (&self.rows, &self.diff, &self.hex, &self.shell) {
            (Some(rows), ..) => rows.base.bg,
            (None, Some(diff), ..) => diff.base.bg,
            (None, None, Some(hex), _) => hex.base.bg,
            (None, None, None, Some(term)) => term.base.bg,
            (None, None, None, None) => None,
        }
    }
}

/// A Markdown preview ready to paint.
pub(crate) struct LaidMarkdown {
    pub(crate) layout: std::rc::Rc<crate::markdown::MdLayout>,
    pub(crate) sx: Pixels,
    pub(crate) sy: Pixels,
    pub(crate) selection: Option<(usize, usize)>,
    pub(crate) colors: crate::markdown::PageColors,
}

/// What `prepaint` hands to `paint` (the frame moves into the `Root` once painted).
pub struct Laid {
    frame: Option<Frame>,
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
    /// The find widget and the popups, as native elements over the workspace.
    overlays: Vec<gpui::AnyElement>,
    /// The tab font (`gui_k3`).
    tab_font: TabFont,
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
        let tab_font = TabFont::of(window);
        let (font, font_size) = self
            .root
            .update(cx, |root, _| (root.editor_font(&system), root.app.settings.font_size));
        let metrics = Metrics::measure(window, font, font_size);
        let (window_cols, window_rows) = metrics.cells(bounds);
        let origin = bounds.origin;
        let ui = crate::overlay::Ui::of(window);
        let popup_ui = ui.popup();
        let this = self.root.clone();
        let (now, reduce_motion) = (cx.background_executor().now(), cx.reduce_motion());
        let laid = self.root.update(cx, |root, rcx| {
            let editor = root.app.theme.neutral("editor");
            let colors = ChromeColors::of(&root.app.theme);
            let cursor_style = root.app.settings.cursor_style;
            let show_cursor = root.cursor_visible();
            let window_cursor = (!root.app.mouse_taken()).then(|| cursor_style_for(root.pointer));

            // The find widget's height in editor rows: the element lays it out in the UI font,
            // but the text under it starts below the rows it covers.
            let find_content = root.app.find_view();
            let find_pad = find_content
                .as_ref()
                .map_or(0, |v| (crate::find::height(v) / metrics.line_height).ceil() as u16);

            // The split tree in pixels: groups meet at each 1 px divider.
            let tree = root.app.tree_view(false);
            let mut cells = Vec::new();
            let mut dividers = Vec::new();
            layout_tree(&tree, bounds, false, &mut cells, &mut dividers);

            let mut laid_groups = Vec::new();
            let mut geoms = Vec::new();
            let mut layouts = GroupLayouts::default();
            let mut popup_areas = Vec::new();
            let mut find = None;
            let mut focused = None;
            let mut markdown = Vec::new();
            let mut animating = false;
            for (id, area) in cells {
                let active = id == root.app.groups.active;
                let chrome = lay_group_chrome(root, id, area, &tab_font, &system, &metrics, now, reduce_motion);
                animating |= chrome.animating;
                let (content, cols, rows) = (chrome.content, chrome.cols, chrome.rows);
                let kind = root.app.group_content_kind(id).unwrap_or(GroupContent::Splash);
                let mut content_frame = root.app.group_content(id, cols, rows, find_pad);
                // A scroll the model already made eases here: the rows are laid out again at the
                // row drawn now (the model keeps its target), and the popups' anchors, mapped
                // against the target, shift by `row_shift` rows.
                let mut row_shift = 0f32;
                if let Some(r) = content_frame
                    .as_ref()
                    .and_then(|f| f.layout.as_ref())
                    .and_then(|l| l.text_rows())
                {
                    let (target, key, pointer) = (r.target_rows, r.scroll_key, r.target_by_pointer);
                    let (drawn, moving) = root.ease_scroll(id, key, target, pointer, now, reduce_motion);
                    animating |= moving;
                    row_shift = (target.floor() - drawn.unwrap_or(target)) as f32;
                    if drawn.is_some() {
                        root.app.draw_scroll_at(id, drawn);
                        content_frame = root.app.group_content(id, cols, rows, find_pad);
                        root.app.draw_scroll_at(id, None);
                    }
                }
                let (mut text_rows, mut diff, mut hex, mut shell) = (None, None, None, None);
                let mut editor_cells = CellRect::new(0, 0, cols, rows);
                let mut banner = None;
                let mut banner_view = None;
                let mut crumbs = None;
                let mut crumbs_hit = None;
                if let Some(GroupContentFrame {
                    banner: b,
                    breadcrumbs: bc,
                    find: f,
                    layout,
                    editor: cells,
                    ..
                }) = content_frame
                {
                    editor_cells = cells;
                    if let Some(f) = f {
                        // The find widget sits at the group's content top (its pad pushes the
                        // rows below it); its element lays it out in pixels, relative to the
                        // editor element's origin.
                        find = Some((f, Bounds::new(content.origin - origin, content.size)));
                    }
                    if let Some(b) = b {
                        let base = root.app.theme.neutral("banner");
                        // The hit data stays in content cells: the pointer tests it at the
                        // banner's painted pixels (`Frame::target`).
                        banner_view = Some(b.clone());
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
                    if let Some(bc) = bc {
                        crumbs = Some(lay_crumbs(&root.app.theme, &bc));
                        crumbs_hit = Some(bc.hit);
                    }
                    if let Some(GroupLayout { rows: lrows, hit, .. }) = layout {
                        let grid = hit.grid;
                        popup_areas.push(PopupArea {
                            group: id,
                            content: kind,
                        });
                        layouts.push(hit);
                        match lrows {
                            GroupRows::Text(r) => {
                                if active {
                                    // The input method and `cell_at` want the rows, not the whole
                                    // content: they start below the banner and the find pad.
                                    let rows_bounds = Bounds::new(
                                        content.origin
                                            + point(
                                                metrics.advance * f32::from(editor_cells.x),
                                                metrics.line_height * f32::from(editor_cells.y),
                                            ),
                                        size(
                                            metrics.advance * f32::from(editor_cells.width),
                                            metrics.line_height * f32::from(editor_cells.height),
                                        ),
                                    );
                                    focused = Some((rows_bounds, grid, r.cursor));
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
                let image = if kind == GroupContent::Image {
                    root.typeset_image(id, content, window, &tab_font, &metrics, rcx)
                } else {
                    None
                };
                let splash = if kind == GroupContent::Splash {
                    splash_rows(&root.app, cols, rows, &editor)
                } else {
                    Vec::new()
                };
                let mut geom = GroupGeom::new(id, chrome, kind, editor_cells, &metrics, origin);
                geom.row_shift = row_shift;
                geom.banner = banner;
                geom.banner_view = banner_view;
                geom.crumbs = crumbs;
                geom.crumbs_hit = crumbs_hit;
                geoms.push(geom);
                laid_groups.push(LaidGroup {
                    id,
                    rows: text_rows,
                    diff,
                    hex,
                    shell,
                    md,
                    image,
                    splash,
                });
            }
            root.forget_markdown(&markdown);
            root.img.sweep();
            // The hover's lines wrap at its box's width in each group, in the editor's font.
            let popups = root
                .app
                .fill_popups(&popup_areas, &layouts, &mut |group, text, heading| {
                    let width = geoms
                        .iter()
                        .find(|g| g.id == group)
                        .map_or(px(style::HOVER_MAX_W), |g| {
                            crate::popups::hover_text_width(g.rect.size.width)
                        });
                    crate::popups::hover_rows(&system, &popup_ui, &metrics.font, text, heading, width)
                });

            let (area, grid, cursor) = focused.unwrap_or((
                bounds,
                EditorGrid {
                    gutter_cols: 0,
                    text_cols: window_cols,
                    rows: window_rows,
                },
                None,
            ));
            let has_keys = root.app.ui.focus == jed::gui::Focus::Find;
            let mut overlays = Vec::new();
            if let Some((v, content)) = find.as_ref() {
                overlays.push(crate::find::find_widget(
                    &root.app.theme,
                    v,
                    has_keys,
                    &ui,
                    &root.fields,
                    &root.pieces,
                    *content,
                    this.clone(),
                    root.app.prompt.is_none(),
                ));
            }
            let geoms_ref: Vec<&GroupGeom> = geoms.iter().collect();
            overlays.extend(crate::popups::elements(
                &root.app.theme,
                &popups,
                &geoms_ref,
                &popup_ui,
                &metrics,
                this.clone(),
                &root.pieces,
                origin,
                bounds,
                root.app.settings.tabs_at_bottom,
            ));
            let frame = Frame {
                bounds: area,
                metrics: metrics.clone(),
                grid,
                cursor,
                origin,
                #[cfg(test)]
                window_cells: (window_cols as u16, window_rows as u16),
                workspace: bounds,
                area: AreaGeom {
                    groups: geoms,
                    dividers,
                },
                layouts,
                popups,
            };
            (
                Laid {
                    frame: Some(frame),
                    groups: laid_groups,
                    divider_color: colors.divider,
                    shade_color: colors.shade,
                    cursor_color: colors.cursor,
                    editor,
                    cursor_style,
                    show_cursor,
                    cursor: window_cursor,
                    overlays,
                    tab_font,
                },
                animating,
            )
        });
        let (laid, animating) = laid;
        if animating {
            // The drop shade is easing to a new zone: draw the next frame too.
            window.request_animation_frame();
        }
        laid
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
        self.root.update(cx, |root, _| root.img.release(window));
        // The pointer's shape over the whole window (the side, panel, status and terminal
        // elements only report where the pointer is; this element paints every frame).
        if let Some(cursor) = laid.cursor {
            window.set_window_cursor_style(cursor);
        }
        let focus = self.root.read(cx).focus.clone();
        let frame = laid.frame.as_ref().expect("prepaint laid the frame");
        window.handle_input(
            &focus,
            gpui::ElementInputHandler::new(frame.bounds, self.root.clone()),
            cx,
        );
        self.listen(&frame.metrics, bounds, window);

        let m = &frame.metrics;
        let editor_bg = laid.editor.bg.map_or_else(Hsla::default, hsla);
        // The pixel thumb's colour per look (`Look` as an index: normal, hover, active).
        let slider = {
            let theme = &self.root.read(cx).app.theme;
            [
                "scrollbarSlider.background",
                "scrollbarSlider.hoverBackground",
                "scrollbarSlider.activeBackground",
            ]
            .map(|k| {
                let s = theme.neutral(k);
                s.bg.or(s.fg).map_or_else(Hsla::default, hsla)
            })
        };
        for g in &laid.groups {
            let Some(geom) = frame.area.group(g.id) else {
                continue;
            };
            // The rows start below the banner and the find widget's pad (the content area), not
            // at its top; the banner and the widget are then painted above them.
            let editor = cell_bounds(
                geom.editor_origin,
                m,
                CellRect::new(0, 0, geom.editor.width, geom.editor.height),
            );
            // The rows fill whole cells only: the strip of the content area past the last one
            // (the area is rarely a whole number of cells) takes the cells' background, not the
            // window's black.
            if g.md.is_none() {
                window.paint_quad(fill(geom.rect, g.cells_bg().map_or(editor_bg, hsla)));
            }
            match (&g.md, &g.rows, &g.diff, &g.hex, &g.shell) {
                _ if g.image.is_some() => g.image.as_ref().expect("checked").paint(window, cx),
                (Some(md), ..) => md
                    .layout
                    .paint(geom.rect, md.sx, md.sy, md.selection, md.colors, window, cx),
                (None, Some(rows), ..) => paint_rows(rows, editor, m, laid, window, cx),
                (None, None, Some(diff), _, _) => {
                    let shift = CellShift {
                        frac: diff.top_frac,
                        pinned: 1,
                        cols: None,
                    };
                    paint_cells(&diff.base, &diff.rows, diff.cursor, editor, m, laid, shift, window, cx)
                }
                (None, None, None, Some(hex), _) => {
                    let shift = CellShift {
                        frac: hex.top_frac,
                        pinned: 0,
                        cols: Some(hex.text.x + hex.text.width),
                    };
                    paint_cells(&hex.base, &hex.rows, hex.cursor, editor, m, laid, shift, window, cx)
                }
                (None, None, None, None, Some(term)) => {
                    let shift = CellShift {
                        frac: term.top_frac,
                        ..CellShift::default()
                    };
                    paint_cells(&term.base, &term.rows, term.cursor, editor, m, laid, shift, window, cx)
                }
                // No text: the splash for an empty group.
                (None, None, None, None, None) => {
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
            if let Some(c) = &geom.crumbs {
                let at = (
                    geom.rect.origin.x,
                    geom.rect.origin.y + m.line_height * f32::from(c.row.y),
                );
                window.paint_quad(fill(
                    cell_bounds(geom.rect.origin, m, c.row),
                    colors(&c.base, &c.base).1.unwrap_or_default(),
                ));
                let none = Style::new();
                let x0 = usize::from(c.row.x);
                if c.trimmed {
                    paint_text("… ›", x0 + 1, &c.base, &c.base, at, m, window, cx);
                }
                for p in &c.parts {
                    let col = x0 + usize::from(p.x);
                    let mut text_at = col;
                    if let Some((glyph, style)) = &p.icon {
                        paint_text(&glyph.to_string(), col, style, &none, at, m, window, cx);
                        text_at += 2;
                    }
                    paint_text(&p.text, text_at, &p.style, &c.base, at, m, window, cx);
                    if p.separator {
                        let sep = col + usize::from(p.width) + 1;
                        paint_text("›", sep, &c.base, &c.base, at, m, window, cx);
                    }
                }
            }
            // The scroll bars and marks column, over the cells the rows left for them (in the
            // editor area, below the banner and the find pad).
            if let Some(bars) = frame.layouts.get(g.id).and_then(|h| h.bars.as_ref()) {
                if let Some(bar) = &bars.vertical {
                    let area = cell_bounds(geom.editor_origin, m, bar.area);
                    paint_cells(
                        &bar.base,
                        &bar.rows,
                        None,
                        area,
                        m,
                        laid,
                        CellShift::default(),
                        window,
                        cx,
                    );
                    // A text tab's thumb is placed in pixels (the cells above are its track).
                    if let Some(pt) = &bar.px {
                        let track = cell_bounds(geom.editor_origin, m, bar.track);
                        let len = f32::from(track.size.height);
                        if let Some((start, l)) = pt.scroll.thumb_px(pt.frac, len, MIN_THUMB_PX) {
                            let thumb =
                                Bounds::new(track.origin + point(px(0.), px(start)), size(track.size.width, px(l)));
                            window.paint_quad(fill(thumb, slider[pt.look as usize]));
                        }
                    }
                }
                if let Some(marks) = &bars.marks {
                    let area = cell_bounds(geom.editor_origin, m, marks.area);
                    paint_cells(
                        &marks.base,
                        &marks.rows,
                        None,
                        area,
                        m,
                        laid,
                        CellShift::default(),
                        window,
                        cx,
                    );
                }
                if let Some(bar) = &bars.horizontal {
                    let area = cell_bounds(geom.editor_origin, m, bar.area);
                    paint_cells(
                        &bar.base,
                        &bar.rows,
                        None,
                        area,
                        m,
                        laid,
                        CellShift::default(),
                        window,
                        cx,
                    );
                }
            }
        }
        self.root.update(cx, |root, cx| {
            for g in &laid.groups {
                let Some(geom) = frame.area.group(g.id) else {
                    continue;
                };
                paint_tab_bar(geom, &root.app.theme, &laid.tab_font, window, cx);
            }
        });
        for d in &frame.area.dividers {
            window.paint_quad(fill(d.line, laid.divider_color));
        }
        for g in &laid.groups {
            if let Some(shade) = frame.area.group(g.id).and_then(|g| g.shade) {
                window.paint_quad(fill(shade, laid.shade_color));
            }
        }
        // The find widget and the editor popups: their own elements, at the pixels the core's
        // model anchors mapped to (over the rows, under the dialog and the overlays).
        if !laid.overlays.is_empty() {
            use gpui::{ParentElement as _, Styled as _};
            let mut wrapper = gpui::div()
                .absolute()
                .left_0()
                .top_0()
                .w(bounds.size.width)
                .h(bounds.size.height);
            for el in laid.overlays.drain(..) {
                wrapper = wrapper.child(el);
            }
            let mut whole = gpui::IntoElement::into_any_element(wrapper);
            let space = bounds.size.map(gpui::AvailableSpace::Definite);
            whole.prepaint_as_root(bounds.origin, space, window, cx);
            whole.paint(window, cx);
        }
        // The frame is last paint's truth for the mouse: move it into the root (no clone).
        self.root.update(cx, |root, _| root.frame = laid.frame.take());
        self.root.update(cx, |root, _| root.app.after_frame());
    }
}
/// A row's crumbs with the theme's colours: the last in `breadcrumb.focusForeground`, an icon
/// in its kind's colour, text cut to the cells the layout gave it.
fn lay_crumbs(theme: &jed::gui::Theme, row: &jed::gui::BreadcrumbsRow) -> LaidCrumbs {
    let base = theme.neutral("breadcrumb");
    let focus = base.patch(theme.neutral("breadcrumb.focusForeground"));
    let last = row.view.parts.len().saturating_sub(1);
    let parts = row
        .view
        .parts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let icon_cells = if p.item.icon.is_some() { 2 } else { 0 };
            LaidCrumb {
                x: p.x,
                width: p.width,
                icon: p.item.icon.map(|(g, key)| (g, base.patch(theme.neutral(key)))),
                text: clip_cells(&p.item.text, usize::from(p.width).saturating_sub(icon_cells)),
                style: if i == last { focus } else { base },
                separator: i < last && p.x + p.width + jed::gui::BREADCRUMB_SEP <= row.view.width,
            }
        })
        .collect();
    LaidCrumbs {
        row: row.row,
        base,
        trimmed: row.view.trimmed,
        parts,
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
/// char (a wide char, a cluster) or is a `cell_glyphs::drawn` block or line alone, the rest in
/// stretches. Each is (the cell it starts at,
/// its text, its cells wide, forced to that width as one cell).
fn pieces(text: &str) -> Vec<(usize, &str, usize, bool)> {
    let mut out = Vec::new();
    let mut cell = 0;
    // Where the stretch of plain chars being collected starts: (byte, cell).
    let mut stretch: Option<(usize, usize)> = None;
    for (at, g) in text.grapheme_indices(true) {
        let mut chars = g.chars();
        let single = chars.next().filter(|_| chars.next().is_none());
        if g.width() == 1 && single.is_some_and(|c| !cell_glyphs::drawn(c)) {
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
        let drawn = drawn_char(piece);
        if let Some(c) = drawn {
            paint_drawn(c, (text_x, col + cell, y), fg, m, window);
            if underline.is_none() && strikethrough.is_none() {
                continue;
            }
        }
        let run = TextRun {
            len: piece.len(),
            font: font.clone(),
            // A drawn char's glyph is hidden: only its underline or strikethrough shows.
            color: if drawn.is_some() { gpui::transparent_black() } else { fg },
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

/// The char `piece` is when it is exactly one `cell_glyphs::drawn` char (a cluster with a
/// combining mark stays with the font).
fn drawn_char(piece: &str) -> Option<char> {
    let mut chars = piece.chars();
    chars
        .next()
        .filter(|&c| chars.next().is_none() && cell_glyphs::drawn(c))
}

/// The device-pixel left and right edges of text cell `index`; each is `text_x + advance * n`
/// rounded, so a cell's right edge is exactly the next cell's left edge.
fn drawn_x_edges(text_x: Pixels, advance: Pixels, index: usize, scale: f32) -> (i32, i32) {
    let device = |v: Pixels| (f32::from(v) * scale).round() as i32;
    (
        device(text_x + advance * index as f32),
        device(text_x + advance * (index + 1) as f32),
    )
}

/// Paints a `cell_glyphs::drawn` char in text cell `index` (`text_x` is cell 0's x) of the row at
/// `top`: its rectangles snapped to device pixels, so a block or line meets the next cell's with
/// no seam. Both x edges come from `text_x + advance * n`, the sum the neighbour rounds too.
fn paint_drawn(c: char, (text_x, index, top): (Pixels, usize, Pixels), fg: Hsla, m: &Metrics, window: &mut Window) {
    let scale = window.scale_factor();
    let device = |v: Pixels| (f32::from(v) * scale).round() as i32;
    let (x0, x1) = drawn_x_edges(text_x, m.advance, index, scale);
    let cell = cell_glyphs::Cell {
        x0,
        y0: device(top),
        x1,
        y1: device(top + m.line_height),
    };
    let logical = |v: i32| px(v as f32 / scale);
    let t = cell_glyphs::thickness(f32::from(m.font_size) * scale);
    for r in cell_glyphs::rects(c, cell, t) {
        let bounds = gpui::Bounds::new(
            point(logical(r.x0), logical(r.y0)),
            size(logical(r.x1 - r.x0), logical(r.y1 - r.y0)),
        );
        window.paint_quad(fill(bounds, fg.opacity(r.alpha)));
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
    window.paint_quad(fill(area, rows.base.bg.map_or_else(Hsla::default, hsla)));
    // A partly scrolled view draws every row `top_frac` of a row up: the first row is clipped at
    // the area's top, the extra one at its bottom (`View::draw_rows`).
    window.with_content_mask(Some(gpui::ContentMask { bounds: area }), |window| {
        paint_rows_in(rows, area, m, laid, window, cx);
    });
}

/// Where the first laid-out row is painted: `top_frac` of a row above the area's top, which the
/// content mask clips (and `Frame::target` hit-tests the same shift).
fn rows_origin(area: Bounds<Pixels>, line_height: Pixels, top_frac: f32) -> Point<Pixels> {
    point(area.origin.x, area.origin.y - line_height * top_frac)
}

fn paint_rows_in(rows: &EditorRows, area: Bounds<Pixels>, m: &Metrics, laid: &Laid, window: &mut Window, cx: &mut App) {
    let origin = rows_origin(area, m.line_height, rows.top_frac);
    let width = area.size.width;
    let text_x = origin.x + m.advance * rows.gutter_cols as f32;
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
    // Sticky scroll's pinned lines over the top rows, at whole row positions (the rows above are
    // shifted by `top_frac`; these are not), opaque over them.
    for (i, row) in rows.sticky.iter().enumerate() {
        let y = area.origin.y + m.line_height * i as f32;
        let bounds = gpui::Bounds::new(point(area.origin.x, y), size(width, m.line_height));
        window.paint_quad(fill(
            bounds,
            row.style.bg.or(rows.base.bg).map_or_else(Hsla::default, hsla),
        ));
        if let Some((text, style)) = &row.number {
            let style = rows.base.patch(*style);
            paint_text(text, 0, &style, &rows.base, (area.origin.x, y), m, window, cx);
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
    shift: CellShift,
    window: &mut Window,
    cx: &mut App,
) {
    paint_cells_shifted(
        base,
        rows,
        cursor.filter(|_| laid.show_cursor),
        area,
        m,
        laid.cursor_style,
        laid.cursor_color,
        shift,
        window,
        cx,
    );
}

/// How a cell grid is scrolled by a fraction of a row (a diff, hex or shell tab under a pixel
/// wheel): the body rows are painted `frac` of a row up and clipped to the area, so the extra row
/// the model laid out shows at the bottom.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct CellShift {
    /// The scrolled-up fraction of a row, in `[0, 1)`.
    pub frac: f32,
    /// The rows at the top that stay put (a diff's header).
    pub pinned: usize,
    /// Only the columns left of this are scrolled (a hex tab's rows beside its inspector).
    pub cols: Option<u16>,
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
    paint_cells_shifted(
        base,
        rows,
        cursor,
        area,
        m,
        cursor_style,
        cursor_color,
        CellShift::default(),
        window,
        cx,
    );
}

/// `paint_cells_with` with the body rows scrolled up by `shift` (the caret moves with them).
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_cells_shifted(
    base: &Style,
    rows: &[Vec<Run>],
    cursor: Option<(u16, u16)>,
    area: Bounds<Pixels>,
    m: &Metrics,
    cursor_style: CursorStyle,
    cursor_color: Hsla,
    shift: CellShift,
    window: &mut Window,
    cx: &mut App,
) {
    let origin = area.origin;
    window.paint_quad(fill(area, base.bg.map_or_else(Hsla::default, hsla)));
    let up = m.line_height * shift.frac;
    // Rows `from..to` painted `dy` above their place, in the part of the area `mask` covers.
    let mut paint = |window: &mut Window, from: usize, to: usize, dy: Pixels, mask: Bounds<Pixels>| {
        window.with_content_mask(Some(gpui::ContentMask { bounds: mask }), |window| {
            for (i, row) in rows.iter().enumerate().take(to).skip(from) {
                let y = origin.y + m.line_height * i as f32 - dy;
                for run in row {
                    paint_text(&run.text, run.col, &run.style, base, (origin.x, y), m, window, cx);
                }
            }
        });
    };
    if shift.frac <= 0.0 {
        paint(window, 0, rows.len(), px(0.), area);
    } else {
        let head = m.line_height * shift.pinned as f32;
        let split = shift
            .cols
            .map_or(area.size.width, |c| (m.advance * f32::from(c)).min(area.size.width));
        let body = |x: Pixels, w: Pixels| {
            Bounds::new(
                point(x, area.origin.y + head),
                size(w, (area.size.height - head).max(px(0.))),
            )
        };
        paint(window, 0, shift.pinned, px(0.), area);
        paint(window, shift.pinned, rows.len(), up, body(origin.x, split));
        if split < area.size.width {
            // Beside the scrolled columns (the inspector): the rows as laid out.
            paint(
                window,
                shift.pinned,
                rows.len(),
                px(0.),
                body(origin.x + split, area.size.width - split),
            );
        }
    }
    if let Some((col, row)) = cursor {
        let moved = if usize::from(row) >= shift.pinned && shift.cols.is_none_or(|c| col < c) {
            up
        } else {
            px(0.)
        };
        let at = point(
            origin.x + m.advance * f32::from(col),
            origin.y + m.line_height * f32::from(row) - moved,
        );
        let (offset, extent) = match cursor_style {
            CursorStyle::Underline => (point(px(0.), m.line_height - px(2.)), size(m.advance, px(2.))),
            _ => (point(px(0.), px(0.)), size(px(2.), m.line_height)),
        };
        window.with_content_mask(Some(gpui::ContentMask { bounds: area }), |window| {
            window.paint_quad(fill(gpui::Bounds::new(at + offset, extent), cursor_color));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #125: `drawn_x_edges` must give cell n's right edge on the same device pixel as
    /// cell n+1's left edge (x1 was once rounded from `left + advance`), or adjacent drawn
    /// cells leave a 1 px seam or overlap.
    #[test]
    fn drawn_cells_share_their_edges_with_the_next_cell() {
        let mut bad = vec![];
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            for advance in (0..200).map(|i| 7.0 + i as f32 * 0.0137) {
                for text_x in [0.0_f32, 41.3, 52.7] {
                    for col in 0..300usize {
                        let (advance, text_x) = (px(advance), px(text_x));
                        // This cell's x1 and the next cell's x0 must agree.
                        let x1 = drawn_x_edges(text_x, advance, col, scale).1;
                        let next_x0 = drawn_x_edges(text_x, advance, col + 1, scale).0;
                        if x1 != next_x0 {
                            bad.push((f32::from(advance), f32::from(text_x), col));
                        }
                    }
                }
            }
        }
        assert!(
            bad.is_empty(),
            "{} mismatched edges, e.g. {:?}",
            bad.len(),
            &bad[..bad.len().min(3)]
        );
    }

    #[test]
    fn a_partly_scrolled_view_paints_its_rows_up_by_the_fraction() {
        let area = Bounds::new(point(px(10.), px(100.)), size(px(300.), px(200.)));
        assert_eq!(rows_origin(area, px(20.), 0.0), point(px(10.), px(100.)));
        assert_eq!(rows_origin(area, px(20.), 0.25), point(px(10.), px(95.)));
    }

    #[test]
    fn plain_text_is_one_piece_and_wide_chars_stand_alone() {
        assert_eq!(pieces("hello"), vec![(0, "hello", 5, true)]);
        assert_eq!(
            pieces("a世b"),
            vec![(0, "a", 1, true), (1, "世", 2, false), (3, "b", 1, true)]
        );
        assert_eq!(pieces(""), vec![]);
        // A block or box-drawing char is painted on its own, as rectangles.
        assert_eq!(
            pieces("a█─b"),
            vec![
                (0, "a", 1, true),
                (1, "█", 1, false),
                (2, "─", 1, false),
                (3, "b", 1, true)
            ]
        );
        assert_eq!(drawn_char("█"), Some('█'));
        // With a combining mark it is a cluster, shaped by the font so the mark shows.
        assert_eq!(pieces("─\u{301}x"), vec![(0, "─\u{301}", 1, false), (1, "x", 1, true)]);
        assert_eq!(drawn_char("─\u{301}"), None);
        assert_eq!(drawn_char("a"), None);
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
