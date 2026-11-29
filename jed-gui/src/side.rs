//! The activity bar and the side panel, native gpui: flex divs in the system UI font, a gpui
//! mouse handler on each icon, row and the resize sash. The panel's width is `side_width` cells of
//! the editor font (so the terminal's border drag keeps its unit); everything else is in pixels.
//! `SideLayout` is the one description of those pixels: `render` builds elements from it and
//! `Root` turns a drag's pointer into targets with it (a drag leaves the element it began on).
//! One function per view (`explorer` for now) draws the body; a view's rows come from its neutral
//! model in jed.

use gpui::{
    AnyElement, Context, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point, ScrollDelta,
    Size, Styled, div, px,
};
use jed::gui::jtui::style::Style;
use jed::gui::{
    App, ExplorerRow, MIN_EDITOR_WIDTH, MIN_SIDE_WIDTH, MouseTarget, RenameField, SideExplorer, SideHit, SidePanel,
    Theme,
};

use crate::editor::hsla;
use crate::root::Root;

/// The activity bar's width and each icon's height.
pub const ACTIVITY_W: f32 = 48.;
/// The side panel's title row.
pub const TITLE_H: f32 = 35.;
/// The Explorer's section header row.
pub const HEADER_H: f32 = 24.;
/// Each list row.
pub const ROW_H: f32 = 22.;
/// The indent per tree level.
const INDENT: f32 = 12.;
/// The grab area of the panel's right edge.
const SASH_W: f32 = 5.;

/// Where the side panel is, in window pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SideLayout {
    pub left: Pixels,
    pub width: Pixels,
    /// The panel's width in cells (`side_width` after the window's clamp).
    pub cols: u16,
    /// The top of the Explorer's rows.
    pub body_top: Pixels,
    /// How many rows fit.
    pub rows: usize,
    pub advance: Pixels,
}

impl SideLayout {
    /// The panel's place in a `viewport` for a font cell `advance` wide; `None` while hidden.
    pub fn new(app: &App, advance: Pixels, viewport: Size<Pixels>) -> Option<SideLayout> {
        if !app.ui.side_visible {
            return None;
        }
        let left = px(ACTIVITY_W);
        let room = ((viewport.width - left) / advance).floor().max(0.) as i32;
        let max = (room - i32::from(MIN_EDITOR_WIDTH)).max(i32::from(MIN_SIDE_WIDTH));
        let cols = i32::from(app.ui.side_width).clamp(i32::from(MIN_SIDE_WIDTH), max) as u16;
        let body_top = px(TITLE_H + HEADER_H);
        let rows = ((viewport.height - body_top) / px(ROW_H)).floor().max(1.) as usize;
        Some(SideLayout {
            left,
            width: advance * f32::from(cols),
            cols,
            body_top,
            rows,
            advance,
        })
    }

    /// The width in cells a drag of the border to `x` sets: the pointer's column from the
    /// panel's left edge, plus one (the border is the last column).
    pub fn width_at(&self, x: Pixels) -> u16 {
        (((x - self.left) / self.advance).floor() as i32 + 1).clamp(0, i32::from(u16::MAX)) as u16
    }

    /// What is under `p` for a drag in progress: an Explorer row, the panel's empty space, or
    /// nothing outside it.
    pub fn target_at(&self, p: Point<Pixels>, state: &SideState) -> MouseTarget {
        if p.x < self.left || p.x >= self.left + self.width {
            return MouseTarget::Nothing;
        }
        if state.panel == SidePanel::Explorer && p.y >= self.body_top {
            let n = ((p.y - self.body_top) / px(ROW_H)).floor() as usize;
            if n < self.rows && state.scroll + n < state.count {
                return MouseTarget::ExplorerRow(state.scroll + n);
            }
        }
        MouseTarget::SidePanel(SideHit::Plain)
    }
}

/// What the last render showed in the panel, kept by `Root` for its drags.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SideState {
    pub layout: SideLayout,
    pub panel: SidePanel,
    pub scroll: usize,
    pub count: usize,
}

/// Neutral styles of theme `keys` patched over each other, as gpui colours: (text, background).
fn colors(theme: &Theme, keys: &[&str]) -> (Hsla, Option<Hsla>) {
    let style = keys.iter().fold(Style::new(), |s, k| s.patch(theme.neutral(k)));
    (style.fg.map_or_else(Hsla::default, hsla), style.bg.map(hsla))
}

fn painted<E: Styled>(mut el: E, (fg, bg): (Hsla, Option<Hsla>)) -> E {
    el = el.text_color(fg);
    if let Some(bg) = bg {
        el = el.bg(bg);
    }
    el
}

/// The activity bar: one icon per view, the shown one marked, the unavailable ones greyed.
pub fn activity_bar(root: &Root, cx: &mut Context<Root>) -> impl IntoElement {
    let theme = &root.app.theme;
    let base = colors(theme, &["activityBar"]);
    let mut bar = painted(div().flex().flex_col().flex_none().w(px(ACTIVITY_W)).h_full(), base);
    for item in root.app.activity_items() {
        let keys: &[&str] = if !item.enabled {
            &["activityBar", "activityBar.disabled"]
        } else if item.active {
            &["activityBar", "activityBar.active"]
        } else {
            &["activityBar"]
        };
        let (fg, _) = colors(theme, keys);
        let marker = if item.active { fg } else { Hsla::transparent_black() };
        let panel = item.panel;
        bar = bar.child(
            div()
                .id(("activity", panel as usize))
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .size(px(ACTIVITY_W))
                .text_color(fg)
                .text_size(px(22.))
                .child(div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(marker))
                .child(item.glyph)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
                        root.side_down(MouseTarget::Icon(panel), ev.position, window, cx);
                        cx.stop_propagation();
                    }),
                ),
        );
    }
    bar
}

/// The side panel for the view shown. Its rows come from `app` (fitted to `layout.rows`).
pub fn side_panel(root: &mut Root, layout: SideLayout, cx: &mut Context<Root>) -> (AnyElement, SideState) {
    let panel = root.app.ui.side_panel;
    let explorer = (panel == SidePanel::Explorer).then(|| root.app.side_explorer(layout.rows));
    let theme = &root.app.theme;
    let base = colors(theme, &["sideBar"]);
    let mut state = SideState {
        layout,
        panel,
        scroll: 0,
        count: 0,
    };
    let title = div()
        .flex()
        .items_center()
        .justify_between()
        .flex_none()
        .h(px(TITLE_H))
        .px(px(16.))
        .text_size(px(11.))
        .child(
            div()
                .text_color(colors(theme, &["sideBar", "sideBar.title"]).0)
                .child(panel.title()),
        )
        // The view's title buttons (Source Control's refresh) join here.
        .child(div().flex().items_center());
    let body = match explorer {
        Some(explorer) => {
            state.scroll = explorer.scroll;
            state.count = explorer.count;
            explorer_view(theme, explorer, cx)
        }
        None => div()
            .p(px(16.))
            .text_size(px(12.))
            .text_color(colors(theme, &["sideBar.dim"]).0)
            .child("Not drawn in the GUI yet.")
            .into_any_element(),
    };
    let border = colors(theme, &["sideBar.border"]).0;
    let sash = div()
        .id("side-sash")
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .w(px(SASH_W))
        .cursor_col_resize()
        .child(div().absolute().right_0().top_0().bottom_0().w(px(1.)).bg(border))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|root, ev: &gpui::MouseDownEvent, window, cx| {
                root.side_down(MouseTarget::SideBorder, ev.position, window, cx);
                cx.stop_propagation();
            }),
        );
    let el = painted(
        div()
            .id("side-panel")
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(layout.width)
            .h_full()
            .overflow_hidden(),
        base,
    )
    .child(title)
    .child(body)
    .child(sash)
    .on_mouse_down(
        MouseButton::Left,
        cx.listener(|root, ev: &gpui::MouseDownEvent, window, cx| {
            root.side_down(MouseTarget::SidePanel(SideHit::Plain), ev.position, window, cx);
            cx.stop_propagation();
        }),
    )
    .on_scroll(cx.listener(|root, ev: &gpui::ScrollEvent, _window, cx| {
        let notches = match ev.delta {
            ScrollDelta::Lines(l) => l.y,
            ScrollDelta::Pixels(p) => p.y / px(ROW_H),
        };
        root.side_wheel(notches, ev.position, cx);
        cx.stop_propagation();
    }));
    (el.into_any_element(), state)
}

/// The Explorer: the section header and the visible rows.
fn explorer_view(theme: &Theme, explorer: SideExplorer, cx: &mut Context<Root>) -> AnyElement {
    let header = div()
        .flex()
        .items_center()
        .flex_none()
        .h(px(HEADER_H))
        .px(px(8.))
        .text_size(px(11.))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(colors(theme, &["sideBar", "sideBar.header"]).0)
        .child(format!("\u{25be} {}", explorer.header));
    let mut list = div().flex().flex_col().flex_none().w_full().overflow_hidden();
    for row in &explorer.rows {
        list = list.child(explorer_row(theme, row, explorer.focused, cx));
    }
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .child(header)
        .child(list)
        .into_any_element()
}

/// One row: indent, chevron, name (or the rename field) and a changed file's git letter.
fn explorer_row(theme: &Theme, row: &ExplorerRow, focused: bool, cx: &mut Context<Root>) -> impl IntoElement {
    let fill: &[&str] = if row.dropping {
        &["sideBar", "list.dropBackground"]
    } else if row.selected && focused {
        &["list.active"]
    } else if row.selected {
        &["sideBar", "list.inactive"]
    } else {
        &["sideBar"]
    };
    let mut keys = fill.to_vec();
    keys.extend(row.text_key());
    let (fg, bg) = colors(theme, &keys);
    let index = row.index;
    let chevron = match (row.is_dir, row.expanded) {
        (true, true) => "\u{25be}",
        (true, false) => "\u{25b8}",
        (false, _) => "",
    };
    let name = match &row.rename {
        Some(field) => rename_field(theme, field, focused).into_any_element(),
        None => div().flex_1().truncate().child(row.name.clone()).into_any_element(),
    };
    let mut el = div()
        .id(("explorer-row", index))
        .flex()
        .items_center()
        .flex_none()
        .w_full()
        .h(px(ROW_H))
        .pl(px(8. + INDENT * row.depth as f32))
        .pr(px(8.))
        .gap(px(4.))
        .text_size(px(13.))
        .text_color(fg)
        .child(div().flex_none().w(px(12.)).text_size(px(10.)).child(chevron))
        .child(name);
    if let Some(bg) = bg {
        el = el.bg(bg);
    }
    if let Some(letter) = row.letter() {
        el = el.child(div().flex_none().text_size(px(11.)).child(letter.to_string()));
    }
    el.on_mouse_down(
        MouseButton::Left,
        cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
            root.side_down(MouseTarget::ExplorerRow(index), ev.position, window, cx);
            cx.stop_propagation();
        }),
    )
}

/// The text of a rename field cut at its selection, with where the caret sits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segments<'a> {
    pub before: &'a str,
    pub selected: &'a str,
    pub after: &'a str,
    /// The caret stands before the selection (else after it, or at the end).
    pub caret_first: bool,
}

pub fn segments(field: &RenameField) -> Segments<'_> {
    let t = field.text.as_str();
    match &field.selection {
        Some(sel) => Segments {
            before: &t[..sel.start],
            selected: &t[sel.clone()],
            after: &t[sel.end..],
            caret_first: field.cursor <= sel.start,
        },
        None => Segments {
            before: &t[..field.cursor],
            selected: "",
            after: &t[field.cursor..],
            caret_first: false,
        },
    }
}

/// The inline rename input: text, a selection quad and a caret, drawn natively.
fn rename_field(theme: &Theme, field: &RenameField, focused: bool) -> impl IntoElement {
    let (fg, bg) = colors(theme, &["sideBar", "dialog.input"]);
    let (_, sel_bg) = colors(theme, &["sideBar", "dialog.input", "editor.selection"]);
    let seg = segments(field);
    let caret = || {
        div()
            .flex_none()
            .w(px(1.))
            .h(px(15.))
            .bg(if focused { fg } else { Hsla::transparent_black() })
    };
    let mut el = div()
        .flex()
        .items_center()
        .flex_1()
        .h(px(18.))
        .px(px(2.))
        .text_color(fg)
        .overflow_hidden();
    if let Some(bg) = bg {
        el = el.bg(bg);
    }
    if seg.caret_first {
        el = el.child(div().flex_none().child(seg.before.to_string())).child(caret());
    } else {
        el = el.child(div().flex_none().child(seg.before.to_string()));
    }
    if !seg.selected.is_empty() {
        let mut s = div().flex_none().child(seg.selected.to_string());
        if let Some(b) = sel_bg {
            s = s.bg(b);
        }
        el = el.child(s);
    }
    if !seg.caret_first {
        el = el.child(caret());
    }
    el.child(div().flex_none().child(seg.after.to_string()))
}

/// The pixel point of the activity bar's icon `index`, centred (tests).
#[cfg(test)]
pub fn icon_point(index: usize) -> Point<Pixels> {
    gpui::point(px(ACTIVITY_W / 2.), px(ACTIVITY_W * (index as f32 + 0.5)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(text: &str, cursor: usize, selection: Option<std::ops::Range<usize>>) -> RenameField {
        RenameField {
            text: text.into(),
            cursor,
            selection,
        }
    }

    #[test]
    fn rename_segments_split_at_the_selection_and_the_caret() {
        let f = field("main.rs", 4, Some(0..4));
        let s = segments(&f);
        assert_eq!(
            (s.before, s.selected, s.after, s.caret_first),
            ("", "main", ".rs", false)
        );
        let f = field("main.rs", 0, Some(0..4));
        assert!(segments(&f).caret_first);
        let f = field("main.rs", 2, None);
        let s = segments(&f);
        assert_eq!((s.before, s.selected, s.after), ("ma", "", "in.rs"));
    }

    #[test]
    fn width_at_counts_the_pointer_column_plus_one() {
        let layout = SideLayout {
            left: px(48.),
            width: px(240.),
            cols: 30,
            body_top: px(59.),
            rows: 10,
            advance: px(8.),
        };
        assert_eq!(layout.width_at(px(48.)), 1);
        assert_eq!(layout.width_at(px(48. + 8. * 29.5)), 30);
        assert_eq!(layout.width_at(px(0.)), 0);
    }

    #[test]
    fn target_at_finds_rows_the_empty_panel_and_outside() {
        let layout = SideLayout {
            left: px(48.),
            width: px(240.),
            cols: 30,
            body_top: px(59.),
            rows: 10,
            advance: px(8.),
        };
        let state = SideState {
            layout,
            panel: SidePanel::Explorer,
            scroll: 5,
            count: 7,
        };
        let at = |x: f32, y: f32| layout.target_at(gpui::point(px(x), px(y)), &state);
        let row = |n: f32| 59. + ROW_H * n + 1.;
        assert_eq!(at(100., row(0.)), MouseTarget::ExplorerRow(5));
        assert_eq!(at(100., row(1.)), MouseTarget::ExplorerRow(6));
        // Below the last row (scroll + n == count) is the panel's empty space.
        assert_eq!(at(100., row(2.)), MouseTarget::SidePanel(SideHit::Plain));
        assert_eq!(at(100., 10.), MouseTarget::SidePanel(SideHit::Plain), "above the rows");
        assert_eq!(at(10., row(0.)), MouseTarget::Nothing, "left of the panel");
        assert_eq!(at(48. + 240., row(0.)), MouseTarget::Nothing, "right of the panel");
    }
}
