//! The activity bar and the side panel, native gpui: flex divs in the system UI font, a gpui
//! mouse handler on each icon, row and the resize sash. The panel's width is `side_width` cells of
//! the editor font (so the terminal's border drag keeps its unit); everything else is in pixels.
//! `SideLayout` is the one description of those pixels: `render` builds elements from it and
//! `Root` turns a drag's pointer into targets with it (a drag leaves the element it began on).
//! One function per view (`explorer_view`, `scm_view`) draws the body; a view's rows come from its
//! neutral model in jed. The body is a stack of regions (the tree, the history sections, the
//! Source Control list) counted in `ROW_H` rows, as `side_sections::split` divides them.

use gpui::{
    AnyElement, Context, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point, ScrollDelta,
    Size, StatefulInteractiveElement, Styled, div, px,
};
use jed::gui::jtui::style::Style;
use jed::gui::{
    App, CommitText, ExplorerRow, HistoryCells, HistoryRow, MIN_EDITOR_WIDTH, MIN_SIDE_WIDTH, MouseTarget, RenameField,
    ScmPart, ScmPoint, ScmRow, ScmRowKey, ScmRowKind, SideExplorer, SideHistory, SideHit, SidePanel, SidePoint,
    SideScm, Theme,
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

    /// The body row (0 at `body_top`) under `y`, if any.
    fn body_row(&self, y: Pixels) -> Option<usize> {
        (y >= self.body_top).then(|| ((y - self.body_top) / px(ROW_H)).floor() as usize)
    }

    /// Where a pointer at `p` is, for `App::side_mouse`: the panel's width a border drag there
    /// sets, and the body rows a history divider drag there needs.
    pub fn point_at(&self, p: Point<Pixels>) -> SidePoint {
        let body = self.rows.min(usize::from(u16::MAX)) as u16;
        let row = self.body_row(p.y).unwrap_or(0).min(usize::from(body)) as u16;
        SidePoint {
            width: self.width_at(p.x),
            to_bottom: body - row,
            body,
        }
    }

    /// What is under `p` for a drag in progress or the wheel: a tree or history row, a section's
    /// divider or header, the panel's empty space, or nothing outside it.
    pub fn target_at(&self, p: Point<Pixels>, state: &SideState) -> MouseTarget {
        if p.x < self.left || p.x >= self.left + self.width {
            return MouseTarget::Nothing;
        }
        let blank = || match state.panel {
            SidePanel::SourceControl => MouseTarget::SidePanel(SideHit::Scm(None)),
            _ => MouseTarget::SidePanel(SideHit::Plain),
        };
        let Some(n) = self.body_row(p.y) else {
            return blank();
        };
        for region in state.regions.iter().flatten() {
            if n < region.first || n >= region.first + region.rows {
                continue;
            }
            let k = n - region.first;
            return match region.kind {
                RegionKind::Tree { scroll, count } if scroll + k < count => MouseTarget::ExplorerRow(scroll + k),
                RegionKind::Tree { .. } => blank(),
                RegionKind::Scm => blank(),
                RegionKind::FileHistory { .. } | RegionKind::GitHistory { .. } if k == 0 => {
                    if matches!(region.kind, RegionKind::FileHistory { .. }) {
                        MouseTarget::FileHistoryDivider
                    } else {
                        MouseTarget::HistoryDivider
                    }
                }
                RegionKind::FileHistory { .. } if k == 1 => MouseTarget::FileHistoryHeader,
                RegionKind::GitHistory { .. } if k == 1 => MouseTarget::HistoryHeader,
                RegionKind::FileHistory { top, len } if top + k - 2 < len => MouseTarget::FileHistoryRow(top + k - 2),
                RegionKind::GitHistory { top, len } if top + k - 2 < len => MouseTarget::HistoryRow(top + k - 2),
                RegionKind::FileHistory { .. } | RegionKind::GitHistory { .. } => blank(),
            };
        }
        blank()
    }
}

/// What a band of body rows holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionKind {
    /// The Explorer's tree: its first visible row and how many rows it has.
    Tree {
        scroll: usize,
        count: usize,
    },
    /// A history section: divider, header, then its list from `top` (of `len` rows).
    FileHistory {
        top: usize,
        len: usize,
    },
    GitHistory {
        top: usize,
        len: usize,
    },
    /// Source Control's list (and its note).
    Scm,
}

/// `rows` body rows from body row `first`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub first: usize,
    pub rows: usize,
    pub kind: RegionKind,
}

/// What the last render showed in the panel, kept by `Root` for its drags.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SideState {
    pub layout: SideLayout,
    pub panel: SidePanel,
    pub regions: [Option<Region>; 3],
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
    let scm = (panel == SidePanel::SourceControl).then(|| root.app.side_scm(layout.rows));
    let theme = &root.app.theme;
    let base = colors(theme, &["sideBar"]);
    let mut state = SideState {
        layout,
        panel,
        regions: [None; 3],
    };
    let mut buttons = div().flex().items_center();
    if scm.is_some() {
        // Always there, with or without a repository, so a refresh can find one made since.
        buttons = buttons.child(
            div()
                .id("scm-refresh")
                .px(px(4.))
                .text_size(px(14.))
                .text_color(colors(theme, &["sideBar", "scm.action"]).0)
                .child("\u{21bb}")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|root, ev: &gpui::MouseDownEvent, window, cx| {
                        root.side_down(scm_target(ScmPart::Refresh, None), ev.position, window, cx);
                        cx.stop_propagation();
                    }),
                ),
        );
    }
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
        .child(buttons);
    let body = if let Some(explorer) = explorer {
        let mut at = 0;
        let mut put = |rows: usize, kind: RegionKind| {
            if let Some(slot) = state.regions.iter_mut().find(|r| r.is_none()) {
                *slot = Some(Region { first: at, rows, kind });
            }
            at += rows;
        };
        put(
            explorer.tree_rows,
            RegionKind::Tree {
                scroll: explorer.scroll,
                count: explorer.count,
            },
        );
        if let Some(h) = &explorer.file_history {
            put(h.height, RegionKind::FileHistory { top: h.top, len: h.len });
        }
        if let Some(h) = &explorer.history {
            put(h.height, RegionKind::GitHistory { top: h.top, len: h.len });
        }
        explorer_view(theme, explorer, layout.cols, cx)
    } else if let Some(scm) = scm {
        state.regions[0] = Some(Region {
            first: 0,
            rows: scm.list_rows,
            kind: RegionKind::Scm,
        });
        if let Some(h) = &scm.history {
            state.regions[1] = Some(Region {
                first: scm.list_rows,
                rows: h.height,
                kind: RegionKind::GitHistory { top: h.top, len: h.len },
            });
        }
        scm_view(theme, scm, layout.cols, cx)
    } else {
        div()
            .p(px(16.))
            .text_size(px(12.))
            .text_color(colors(theme, &["sideBar.dim"]).0)
            .child("Not drawn in the GUI yet.")
            .into_any_element()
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
            let blank = match root.app.ui.side_panel {
                SidePanel::SourceControl => SideHit::Scm(None),
                _ => SideHit::Plain,
            };
            root.side_down(MouseTarget::SidePanel(blank), ev.position, window, cx);
            cx.stop_propagation();
        }),
    )
    .on_mouse_move(cx.listener(|root, _ev: &gpui::MouseMoveEvent, _window, cx| {
        // A move no row took (the branch line, a history section, blank space): no row is hovered.
        if root.app.ui.side_panel == SidePanel::SourceControl && root.app.scm.hover.is_some() {
            root.side_move(MouseTarget::SidePanel(SideHit::Scm(None)), cx);
        }
    }))
    .on_hover(cx.listener(|root, hovered: &bool, _window, cx| {
        // The pointer leaving the panel takes the hovered Source Control row's buttons away.
        if !*hovered && root.app.ui.side_panel == SidePanel::SourceControl {
            root.side_move(MouseTarget::SidePanel(SideHit::Scm(None)), cx);
        }
    }))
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

/// The Explorer: the section header, the visible rows and the history sections under them.
fn explorer_view(theme: &Theme, explorer: SideExplorer, cols: u16, cx: &mut Context<Root>) -> AnyElement {
    let header = section_header(theme, &explorer.header, "\u{25be}");
    let mut list = div()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .h(px(ROW_H * explorer.tree_rows as f32))
        .overflow_hidden();
    for row in &explorer.rows {
        list = list.child(explorer_row(theme, row, explorer.focused, cx));
    }
    let mut body = div().flex().flex_col().flex_1().min_h_0().child(header).child(list);
    if let Some(h) = &explorer.file_history {
        body = body.child(history_section(theme, h, true, cols, cx));
    }
    if let Some(h) = &explorer.history {
        body = body.child(history_section(theme, h, false, cols, cx));
    }
    body.into_any_element()
}

/// A section's header row: `marker` and `title`.
fn section_header(theme: &Theme, title: &str, marker: &str) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .flex_none()
        .h(px(HEADER_H))
        .px(px(8.))
        .text_size(px(11.))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(colors(theme, &["sideBar", "sideBar.header"]).0)
        .child(format!("{marker} {title}"))
}

/// A history section (File History, Git History or the COMMITS pane): a draggable divider row, the
/// collapsible header and the rows (or the note that replaces an empty list).
fn history_section(theme: &Theme, h: &SideHistory, file: bool, cols: u16, cx: &mut Context<Root>) -> AnyElement {
    let (divider, header) = if file {
        (MouseTarget::FileHistoryDivider, MouseTarget::FileHistoryHeader)
    } else {
        (MouseTarget::HistoryDivider, MouseTarget::HistoryHeader)
    };
    let border = colors(theme, &["sideBar.border"]).0;
    let divider = div()
        .id(("history-divider", usize::from(file)))
        .relative()
        .flex_none()
        .w_full()
        .h(px(ROW_H))
        .cursor_row_resize()
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(ROW_H / 2.))
                .h(px(1.))
                .bg(border),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
                root.side_down(divider.clone(), ev.position, window, cx);
                cx.stop_propagation();
            }),
        );
    let marker = if h.collapsed { "\u{25b8}" } else { "\u{25be}" };
    let header = div()
        .id(("history-header", usize::from(file)))
        .flex_none()
        .w_full()
        .h(px(ROW_H))
        .child(
            div()
                .flex()
                .items_center()
                .h_full()
                .px(px(8.))
                .text_size(px(11.))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(colors(theme, &["sideBar", "sideBar.header"]).0)
                .child(format!("{marker} {}", h.title)),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
                root.side_down(header.clone(), ev.position, window, cx);
                cx.stop_propagation();
            }),
        );
    let mut list = div()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .h(px(ROW_H * h.list_rows() as f32))
        .overflow_hidden();
    if let Some(note) = &h.note {
        list = list.child(
            div()
                .px(px(12.))
                .h(px(ROW_H))
                .flex()
                .items_center()
                .text_size(px(12.))
                .text_color(colors(theme, &["sideBar", "sideBar.dim"]).0)
                .child(note.clone()),
        );
    }
    for row in &h.rows {
        list = list.child(history_row(theme, row, h.focused, file, cols, cx));
    }
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .h(px(ROW_H * h.height as f32))
        .overflow_hidden()
        .child(divider)
        .child(header)
        .child(list)
        .into_any_element()
}

/// The pieces of a commit row's right-hand text that fit `cols` cells (the TUI's rule: the author
/// goes first, then the date, then the whole suffix; the summary keeps at least 8 cells).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommitParts {
    pub author: bool,
    pub ago: bool,
    pub short: bool,
}

pub fn commit_parts(cols: u16, c: &CommitText) -> CommitParts {
    const MIN_SUMMARY: usize = 8;
    let cols = usize::from(cols);
    let n = |s: &str| s.chars().count();
    let full = n(&c.author) + 2 + n(&c.ago) + 2 + n(&c.short);
    let no_author = n(&c.ago) + 2 + n(&c.short);
    let (author, ago, short) = if cols >= full + MIN_SUMMARY + 2 {
        (true, true, true)
    } else if cols >= no_author + MIN_SUMMARY + 2 {
        (false, true, true)
    } else if cols >= n(&c.short) + 4 {
        (false, false, true)
    } else {
        (false, false, false)
    };
    CommitParts { author, ago, short }
}

/// One history row: a commit (summary, then `author, ago  short` as the width allows), a File
/// History entry (` ago  size  date`) or the "Reading history…" row.
fn history_row(
    theme: &Theme,
    row: &HistoryRow,
    focused: bool,
    file: bool,
    cols: u16,
    cx: &mut Context<Root>,
) -> impl IntoElement {
    let fill: &[&str] = if row.selected && focused {
        &["list.active"]
    } else if row.selected {
        &["sideBar", "list.inactive"]
    } else {
        &["sideBar"]
    };
    let with = |extra: &str| {
        let mut keys = fill.to_vec();
        keys.push(extra);
        colors(theme, &keys).0
    };
    let (fg, bg) = colors(theme, fill);
    let index = row.index;
    let mut el = div()
        .id((if file { "file-history-row" } else { "history-row" }, index))
        .flex()
        .items_center()
        .flex_none()
        .w_full()
        .h(px(ROW_H))
        .px(px(8.))
        .gap(px(6.))
        .text_size(px(12.))
        .text_color(fg);
    if let Some(bg) = bg {
        el = el.bg(bg);
    }
    el = match &row.cells {
        HistoryCells::Commit(c) => {
            let parts = commit_parts(cols, c);
            let mut el = el.child(div().flex_1().min_w_0().truncate().child(c.summary.clone()));
            if parts.author {
                el = el.child(
                    div()
                        .flex_none()
                        .text_color(with("gitHistory.author"))
                        .child(c.author.clone()),
                );
            }
            if parts.ago {
                el = el.child(
                    div()
                        .flex_none()
                        .text_color(with("gitHistory.date"))
                        .child(c.ago.clone()),
                );
            }
            if parts.short {
                el = el.child(
                    div()
                        .flex_none()
                        .text_color(with("gitHistory.hash"))
                        .child(c.short.clone()),
                );
            }
            el
        }
        HistoryCells::Entry(e) => el
            .child(div().flex_none().child(e.ago.clone()))
            .child(
                div()
                    .flex_none()
                    .text_color(with("fileHistory.size"))
                    .child(e.size.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(with("fileHistory.date"))
                    .child(e.date.clone()),
            ),
        HistoryCells::Reading => el.child(div().text_color(with("sideBar.dim")).child("Reading history\u{2026}")),
    };
    let target = if file {
        MouseTarget::FileHistoryRow(index)
    } else {
        MouseTarget::HistoryRow(index)
    };
    el.on_mouse_down(
        MouseButton::Left,
        cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
            root.side_down(target.clone(), ev.position, window, cx);
            cx.stop_propagation();
        }),
    )
}

/// The target of a press or move on Source Control's list: `part` with the row under the pointer.
fn scm_target(part: ScmPart, row: Option<ScmRowKey>) -> MouseTarget {
    MouseTarget::SidePanel(SideHit::Scm(Some(ScmPoint { part, row })))
}

/// Source Control: the branch line, then the sections' headers and files (or a note), then the
/// COMMITS pane.
fn scm_view(theme: &Theme, scm: SideScm, cols: u16, cx: &mut Context<Root>) -> AnyElement {
    let branch = div()
        .flex()
        .items_center()
        .flex_none()
        .h(px(HEADER_H))
        .px(px(8.))
        .text_size(px(11.))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(colors(theme, &["sideBar", "sideBar.header"]).0)
        .child(scm.branch.as_ref().map(|b| format!("\u{2387} {b}")).unwrap_or_default());
    let mut list = div()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .h(px(ROW_H * scm.list_rows as f32))
        .overflow_hidden();
    if let Some(note) = scm.note {
        list = list.child(
            div()
                .px(px(12.))
                .py(px(4.))
                .text_size(px(12.))
                .text_color(colors(theme, &["sideBar", "sideBar.dim"]).0)
                .child(note),
        );
    }
    for row in &scm.rows {
        list = list.child(scm_row(theme, row, scm.focused, cx));
    }
    let mut body = div().flex().flex_col().flex_1().min_h_0().child(branch).child(list);
    if let Some(h) = &scm.history {
        body = body.child(history_section(theme, h, false, cols, cx));
    }
    body.into_any_element()
}

/// One Source Control row: a section header (chevron, title, count badge) or a file (name in its
/// change's colour, folder, letter), the hovered or selected one with its `+` / `\u{2212}` and `\u{21b6}` buttons.
fn scm_row(theme: &Theme, row: &ScmRow, focused: bool, cx: &mut Context<Root>) -> impl IntoElement {
    let fill: &[&str] = if row.selected && focused {
        &["list.active"]
    } else if row.selected {
        &["sideBar", "list.inactive"]
    } else {
        &["sideBar"]
    };
    let (fg, bg) = colors(theme, fill);
    let key = row.key.clone();
    let mut el = div()
        .id(("scm-row", row.index))
        .flex()
        .items_center()
        .flex_none()
        .w_full()
        .h(px(ROW_H))
        .px(px(8.))
        .gap(px(6.))
        .text_size(px(13.))
        .text_color(fg);
    if let Some(bg) = bg {
        el = el.bg(bg);
    }
    let button = |id: &'static str, glyph: &'static str, part: ScmPart, cx: &mut Context<Root>| {
        let key = key.clone();
        div()
            .id((id, row.index))
            .flex_none()
            .w(px(16.))
            .text_center()
            .text_color(
                colors(
                    theme,
                    fill.iter()
                        .copied()
                        .chain(["scm.action"])
                        .collect::<Vec<_>>()
                        .as_slice(),
                )
                .0,
            )
            .child(glyph)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
                    root.side_down(scm_target(part.clone(), Some(key.clone())), ev.position, window, cx);
                    cx.stop_propagation();
                }),
            )
    };
    let mut buttons = Vec::new();
    if let Some(unstage) = row.button {
        let (glyph, part) = if unstage {
            ("\u{2212}", ScmPart::Button(key.clone(), true))
        } else {
            ("+", ScmPart::Button(key.clone(), false))
        };
        if row.discard {
            buttons.push(button("scm-discard", "\u{21b6}", ScmPart::Discard(key.clone()), cx));
        }
        buttons.push(button("scm-button", glyph, part, cx));
    }
    el = match &row.kind {
        ScmRowKind::Header {
            title,
            count,
            collapsed,
        } => {
            let marker = if *collapsed { "\u{25b8}" } else { "\u{25be}" };
            let (badge_fg, badge_bg) = colors(theme, &["sideBar", "scm.count"]);
            let mut badge = div()
                .flex_none()
                .px(px(6.))
                .text_size(px(11.))
                .text_color(badge_fg)
                .child(count.to_string());
            if let Some(b) = badge_bg {
                badge = badge.bg(b);
            }
            let mut el = el
                .child(div().flex_none().w(px(12.)).text_size(px(10.)).child(marker))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_size(px(11.))
                        .text_color(
                            colors(
                                theme,
                                fill.iter()
                                    .copied()
                                    .chain(["sideBar.header"])
                                    .collect::<Vec<_>>()
                                    .as_slice(),
                            )
                            .0,
                        )
                        .child(title.to_string()),
                );
            for b in buttons {
                el = el.child(b);
            }
            el.child(badge)
        }
        ScmRowKind::File {
            name,
            dir,
            letter,
            theme_key,
            deleted,
        } => {
            let (colour, _) = colors(
                theme,
                fill.iter().copied().chain([*theme_key]).collect::<Vec<_>>().as_slice(),
            );
            let mut name_el = div()
                .flex_none()
                .max_w_full()
                .truncate()
                .text_color(colour)
                .child(name.clone());
            if *deleted {
                name_el = name_el.line_through();
            }
            let mut el = el.pl(px(26.)).child(name_el).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.))
                    .text_color(
                        colors(
                            theme,
                            fill.iter()
                                .copied()
                                .chain(["sideBar.dim"])
                                .collect::<Vec<_>>()
                                .as_slice(),
                        )
                        .0,
                    )
                    .child(dir.clone()),
            );
            for b in buttons {
                el = el.child(b);
            }
            el.child(
                div()
                    .flex_none()
                    .w(px(12.))
                    .text_size(px(11.))
                    .text_color(colour)
                    .child(letter.to_string()),
            )
        }
    };
    let down = scm_target(ScmPart::Row(key.clone()), Some(key.clone()));
    let over = scm_target(ScmPart::Elsewhere, Some(key));
    el.on_mouse_down(
        MouseButton::Left,
        cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
            root.side_down(down.clone(), ev.position, window, cx);
            cx.stop_propagation();
        }),
    )
    .on_mouse_move(cx.listener(move |root, _ev: &gpui::MouseMoveEvent, _window, cx| {
        root.side_move(over.clone(), cx);
        cx.stop_propagation();
    }))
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

    fn layout() -> SideLayout {
        SideLayout {
            left: px(48.),
            width: px(240.),
            cols: 30,
            body_top: px(59.),
            rows: 20,
            advance: px(8.),
        }
    }

    #[test]
    fn target_at_finds_history_dividers_headers_and_rows() {
        let layout = layout();
        let state = SideState {
            layout,
            panel: SidePanel::Explorer,
            regions: [
                Some(Region {
                    first: 0,
                    rows: 10,
                    kind: RegionKind::Tree { scroll: 0, count: 4 },
                }),
                Some(Region {
                    first: 10,
                    rows: 4,
                    kind: RegionKind::FileHistory { top: 0, len: 1 },
                }),
                Some(Region {
                    first: 14,
                    rows: 6,
                    kind: RegionKind::GitHistory { top: 3, len: 9 },
                }),
            ],
        };
        let at = |n: f32| layout.target_at(gpui::point(px(100.), px(59. + ROW_H * n + 1.)), &state);
        assert_eq!(at(3.), MouseTarget::ExplorerRow(3));
        assert_eq!(
            at(4.),
            MouseTarget::SidePanel(SideHit::Plain),
            "below the tree's last row"
        );
        assert_eq!(at(10.), MouseTarget::FileHistoryDivider);
        assert_eq!(at(11.), MouseTarget::FileHistoryHeader);
        assert_eq!(at(12.), MouseTarget::FileHistoryRow(0));
        assert_eq!(at(13.), MouseTarget::SidePanel(SideHit::Plain), "past the entries");
        assert_eq!(at(14.), MouseTarget::HistoryDivider);
        assert_eq!(at(15.), MouseTarget::HistoryHeader);
        assert_eq!(at(16.), MouseTarget::HistoryRow(3), "the list's top is added");
        assert_eq!(at(19.), MouseTarget::HistoryRow(6));
    }

    #[test]
    fn source_control_regions_resolve_to_the_blank_list_point() {
        let layout = layout();
        let state = SideState {
            layout,
            panel: SidePanel::SourceControl,
            regions: [
                Some(Region {
                    first: 0,
                    rows: 12,
                    kind: RegionKind::Scm,
                }),
                None,
                None,
            ],
        };
        let p = gpui::point(px(100.), px(59. + 5.));
        assert_eq!(layout.target_at(p, &state), MouseTarget::SidePanel(SideHit::Scm(None)));
        let above = gpui::point(px(100.), px(40.));
        assert_eq!(
            layout.target_at(above, &state),
            MouseTarget::SidePanel(SideHit::Scm(None))
        );
    }

    #[test]
    fn point_at_counts_rows_up_from_the_bodys_bottom() {
        let layout = layout();
        let at = |y: f32| layout.point_at(gpui::point(px(48. + 8. * 4.5), px(y)));
        let p = at(59. + ROW_H * 14. + 3.);
        assert_eq!((p.width, p.to_bottom, p.body), (5, 6, 20));
        assert_eq!(at(10.).to_bottom, 20, "above the body: its whole height");
        assert_eq!(at(59. + ROW_H * 40.).to_bottom, 0, "below it: none");
    }

    #[test]
    fn commit_text_sheds_the_author_then_the_date_as_the_panel_narrows() {
        let c = CommitText {
            summary: "Fix".into(),
            author: "Alice".into(),
            ago: "3d ago".into(),
            short: "abcdef0".into(),
        };
        let parts = |cols| {
            let p = commit_parts(cols, &c);
            (p.author, p.ago, p.short)
        };
        // "Alice, 3d ago  abcdef0" is 5 + 2 + 6 + 2 + 7 = 22 cells, plus 8 for the summary and 2.
        assert_eq!(parts(32), (true, true, true));
        assert_eq!(parts(31), (false, true, true));
        assert_eq!(parts(25), (false, true, true));
        assert_eq!(parts(24), (false, false, true));
        assert_eq!(parts(11), (false, false, true));
        assert_eq!(parts(10), (false, false, false));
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
            regions: [
                Some(Region {
                    first: 0,
                    rows: 10,
                    kind: RegionKind::Tree { scroll: 5, count: 7 },
                }),
                None,
                None,
            ],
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
