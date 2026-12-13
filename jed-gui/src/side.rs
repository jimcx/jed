//! The activity bar and the side panel, native gpui: flex divs in the system UI font, a gpui
//! mouse handler on each icon, row and the resize sash. The panel's width is the GUI's own in
//! pixels (`side_gui_width`, session key `gui_width`; the editor-font cell count is only the
//! fallback before the first drag). `SideLayout` is the one description of those pixels:
//! `render` builds elements from it and `Root` turns a drag's pointer into targets with it (a
//! drag leaves the element it began on). One function per view (`explorer_view`, `scm_view`)
//! draws the body; a view's rows come from its neutral model in jed. The body is a stack of
//! regions (the tree, the history sections, the Source Control list) counted in `ROW_H` rows, as
//! `side_sections::split` divides them.

use gpui::{
    AnyElement, Context, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point, Size,
    StatefulInteractiveElement, Styled, div, px,
};
use jed::gui::jtui::style::Style;
use jed::gui::{
    App, ExplorerRow, HistoryCells, HistoryRow, MouseTarget, ScmPart, ScmPoint, ScmRow, ScmRowKey, ScmRowKind,
    SearchPart, SearchPoint, SideExplorer, SideHistory, SideHit, SidePanel, SidePoint, SideScm, SideSearch, Theme,
};
use jed::gui::{ReviewPart, ScrollTarget, SideBar};

use crate::editor::hsla;
use crate::field::{FieldColors, FieldElement};
use crate::root::Root;
use crate::side_review::review_view;
use crate::side_search::search_view;
use crate::side_tools::tools_view;

// Every size is in `style.rs`'s side panel block; these are the ones other modules name.
use crate::style::*;
pub use crate::style::{ACTIVITY_W, HEADER_H, ROW_H, ROW_PR, TITLE_H};

/// Where the side panel is, in window pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SideLayout {
    pub left: Pixels,
    pub width: Pixels,
    /// The panel's width as a count of editor-font cells: only what the Explorer, Source Control
    /// and history row models still cut their text by (their rows are otherwise drawn in the UI
    /// font, and they truncate themselves too).
    pub cols: u16,
    /// The top of the Explorer's rows.
    pub body_top: Pixels,
    /// How many rows fit.
    pub rows: usize,
    pub advance: Pixels,
    /// The widest the panel may be, leaving the editor `style::SIDE_MIN_EDITOR_W` px.
    max_width: Pixels,
}

impl SideLayout {
    /// The panel's place in a `viewport` for a font cell `advance` wide; `None` while hidden.
    /// The width is the GUI's own `side_gui_width` in pixels (the session's `gui_width`),
    /// falling back to `side_width` cells of the editor font until the border has been dragged.
    pub fn new(app: &App, advance: Pixels, viewport: Size<Pixels>) -> Option<SideLayout> {
        if !app.ui.side_visible {
            return None;
        }
        let left = px(ACTIVITY_W);
        let min = px(crate::style::SIDE_MIN_W);
        let max = (viewport.width - left - px(crate::style::SIDE_MIN_EDITOR_W)).max(min);
        let width = app
            .ui
            .side_gui_width
            .map_or(advance * f32::from(app.ui.side_width), |w| px(f32::from(w)))
            .clamp(min, max);
        let cols = (f32::from(width) / f32::from(advance)).floor().max(0.) as u16;
        // Search, Tools and Code Review have no section header row: their body starts under the title.
        let header = match app.ui.side_panel {
            SidePanel::Search | SidePanel::Tools | SidePanel::Review => 0.,
            _ => HEADER_H,
        };
        let body_top = px(TITLE_H + header);
        let rows = ((viewport.height - body_top) / px(ROW_H)).floor().max(1.) as usize;
        Some(SideLayout {
            left,
            width,
            cols,
            body_top,
            rows,
            advance,
            max_width: max,
        })
    }

    /// The width in pixels a drag of the border to `x` sets: the pointer's offset from the
    /// panel's left edge, clamped to the panel's room.
    pub fn width_px_at(&self, x: Pixels) -> u16 {
        let w = px((f32::from(x) - f32::from(self.left)).max(0.));
        let w = w.clamp(px(crate::style::SIDE_MIN_W), self.max_width);
        f32::from(w).round().clamp(0., f32::from(u16::MAX)) as u16
    }

    /// The body row (0 at `body_top`) under `y`, if any.
    fn body_row(&self, y: Pixels) -> Option<usize> {
        (y >= self.body_top).then(|| ((y - self.body_top) / px(ROW_H)).floor() as usize)
    }

    /// Where a pointer at `p` is, for `App::side_mouse`: the panel's width a border drag there
    /// sets (in the GUI's pixels), and the body rows a history divider drag there needs.
    pub fn point_at(&self, p: Point<Pixels>, state: &SideState) -> SidePoint {
        let (first, rows) = state
            .regions
            .iter()
            .flatten()
            .find(|r| r.kind == RegionKind::ReviewBody)
            .map_or((0, self.rows), |r| (r.first, r.rows));
        let body = rows.min(usize::from(u16::MAX));
        let row = self.body_row(p.y).unwrap_or(0).saturating_sub(first).min(body) as u16;
        // The row boundary nearest `p`, for a history divider drag (the divider is a line on a
        // boundary, not a row).
        let near = ((f32::from(p.y - self.body_top) / ROW_H).round().max(0.) as usize)
            .saturating_sub(first)
            .min(body) as u16;
        SidePoint {
            width_px: self.width_px_at(p.x),
            to_bottom: body as u16 - row,
            to_bottom_near: body as u16 - near,
            body: body as u16,
            ..SidePoint::default()
        }
    }

    /// What is under `p` for a drag in progress or the wheel: a tree or history row, a section's
    /// divider or header, the panel's empty space, or nothing outside it.
    pub fn target_at(&self, p: Point<Pixels>, state: &SideState) -> MouseTarget {
        if p.x < self.left || p.x >= self.left + self.width {
            return MouseTarget::Nothing;
        }
        let search = |list_row| {
            MouseTarget::SidePanel(SideHit::Search(Some(SearchPoint {
                part: SearchPart::Elsewhere,
                list_row,
                row: None,
            })))
        };
        let blank = || match state.panel {
            SidePanel::SourceControl => MouseTarget::SidePanel(SideHit::Scm(None)),
            SidePanel::Search => search(None),
            SidePanel::Tools => MouseTarget::SidePanel(SideHit::Tools(None)),
            SidePanel::Review => MouseTarget::SidePanel(SideHit::Review(None)),
            _ => MouseTarget::SidePanel(SideHit::Plain),
        };
        // A history section's divider is the line on its header's top edge: the `SASH_GRAB` band
        // straddling it (it reaches into the list above).
        for region in state.regions.iter().flatten() {
            let divider = match region.kind {
                RegionKind::FileHistory { .. } => MouseTarget::FileHistoryDivider,
                RegionKind::GitHistory { .. } => MouseTarget::HistoryDivider,
                _ => continue,
            };
            let edge = self.body_top + px(ROW_H * region.first as f32);
            if p.y >= edge - px(SASH_GRAB / 2.) && p.y < edge + px(SASH_GRAB / 2.) {
                return divider;
            }
        }
        let Some(n) = self.body_row(p.y) else {
            return blank();
        };
        for region in state.regions.iter().flatten() {
            if n < region.first || n >= region.first + region.rows {
                continue;
            }
            let mut k = n - region.first;
            // A pixel-scrolled list's rows sit `shift` px higher than its row grid: the row under
            // `p` counts from where the list's rows start in the region.
            let (skip, shift) = match region.kind {
                RegionKind::Tree { shift, .. } | RegionKind::SearchList { shift } => (0, shift),
                RegionKind::FileHistory { shift, .. } | RegionKind::GitHistory { shift, .. } if k >= 1 => (1, shift),
                _ => (0, 0),
            };
            if shift > 0 {
                let within = f32::from(p.y - self.body_top) - ROW_H * (region.first + skip) as f32 + f32::from(shift);
                k = skip + (within / ROW_H).floor().max(0.) as usize;
            }
            return match region.kind {
                RegionKind::Tree { scroll, count, .. } if scroll + k < count => MouseTarget::ExplorerRow(scroll + k),
                RegionKind::Tree { .. } => blank(),
                RegionKind::Scm | RegionKind::Tools | RegionKind::ReviewBody => blank(),
                RegionKind::ReviewFiles => MouseTarget::SidePanel(SideHit::Review(Some(ReviewPart::Elsewhere))),
                RegionKind::ReviewConv { top, len } if top + k / 2 < len => {
                    MouseTarget::SidePanel(SideHit::Review(Some(ReviewPart::ConvList(Some((top + k / 2, len))))))
                }
                RegionKind::ReviewConv { .. } => blank(),
                RegionKind::SearchList { .. } => search(Some(k)),
                RegionKind::FileHistory { .. } if k == 0 => MouseTarget::FileHistoryHeader,
                RegionKind::GitHistory { .. } if k == 0 => MouseTarget::HistoryHeader,
                RegionKind::FileHistory { top, len, .. } if top + k - 1 < len => {
                    MouseTarget::FileHistoryRow(top + k - 1)
                }
                RegionKind::GitHistory { top, len, .. } if top + k - 1 < len => MouseTarget::HistoryRow(top + k - 1),
                RegionKind::FileHistory { .. } | RegionKind::GitHistory { .. } => blank(),
            };
        }
        blank()
    }
}

/// A pixel-scrolled list's offset in whole pixels, for its `Region`'s hit test.
pub(crate) fn shift_px(frac: f32) -> u16 {
    (frac * ROW_H).round() as u16
}

/// The column a pixel-scrolled list's rows go in: it sits `frac` of a row (`row_h` px) up inside
/// the list's clipped container, and the model gave one more row for the bottom. `frac` 0 leaves
/// it where it is.
pub(crate) fn shifted_rows(frac: f32, row_h: f32) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .relative()
        .top(px(-row_h * frac))
}

/// What a band of body rows holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionKind {
    /// The Explorer's tree: its first visible row, how many rows it has and how many pixels
    /// (whole) a pixel wheel has scrolled it up past that row.
    Tree {
        scroll: usize,
        count: usize,
        shift: u16,
    },
    /// A history section: divider, header, then its list from `top` (of `len` rows).
    FileHistory {
        top: usize,
        len: usize,
        shift: u16,
    },
    GitHistory {
        top: usize,
        len: usize,
        shift: u16,
    },
    /// Source Control's list (and its note).
    Scm,
    /// The Search view's results list (under its header rows).
    SearchList {
        shift: u16,
    },
    /// The Tools view's rows.
    Tools,
    /// The Code Review panel under its summary lines: where its dividers' drags are measured.
    ReviewBody,
    /// FILES' list.
    ReviewFiles,
    /// CONVERSATIONS' list (two rows an item): its first visible item and its length.
    ReviewConv {
        top: usize,
        len: usize,
    },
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
    pub regions: [Option<Region>; 6],
}

/// The side panel's own text and background key: the TUI's `sideBar`.
pub(crate) const SIDE_KEYS: &[&str] = &["sideBar"];

/// Neutral styles of theme `keys` patched over each other, as gpui colours: (text, background).
pub(crate) fn colors(theme: &Theme, keys: &[&str]) -> (Hsla, Option<Hsla>) {
    let style = keys.iter().fold(Style::new(), |s, k| s.patch(theme.neutral(k)));
    (style.fg.map_or_else(Hsla::default, hsla), style.bg.map(hsla))
}

pub(crate) fn painted<E: Styled>(mut el: E, (fg, bg): (Hsla, Option<Hsla>)) -> E {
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
        // The shown view's marker and icon match the status bar's background.
        let marker = match item.active {
            true => root.app.activity_marker().map_or(fg, hsla),
            false => Hsla::transparent_black(),
        };
        let fg = if item.active && item.enabled { marker } else { fg };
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
                .text_size(px(ACTIVITY_ICON_TEXT))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(ACTIVITY_MARKER_W))
                        .bg(marker),
                )
                .child(item.glyph)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
                        root.side_down(
                            MouseTarget::Icon(panel),
                            ev.position,
                            ev.modifiers,
                            ev.click_count as u8,
                            window,
                            cx,
                        );
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_move(cx.listener(move |root, _ev: &gpui::MouseMoveEvent, _window, cx| {
                    root.set_pointer_shape(jed::gui::Pointer::Default, cx);
                })),
        );
    }
    bar
}

/// The side panel for the view shown. Its rows come from `app` (fitted to `layout.rows`).
pub fn side_panel(
    root: &mut Root,
    layout: SideLayout,
    window: &gpui::Window,
    cx: &mut Context<Root>,
) -> (AnyElement, SideState) {
    let panel = root.app.ui.side_panel;
    let explorer = (panel == SidePanel::Explorer).then(|| root.app.side_explorer(layout.rows));
    let scm = (panel == SidePanel::SourceControl).then(|| root.app.side_scm(layout.rows));
    // Search and Code Review lines arrive whole: the GUI clips or truncates them in its UI font.
    let search = (panel == SidePanel::Search).then(|| root.app.side_search(layout.rows));
    let tools = (panel == SidePanel::Tools).then(|| root.app.side_tools(layout.rows));
    // The submit buttons are flowed in pixels here; the core keeps the rows they take.
    let flow = if panel == SidePanel::Review {
        crate::side_review::button_flow(window, layout.width)
    } else {
        Vec::new()
    };
    let review = (panel == SidePanel::Review).then(|| root.app.side_review(layout.rows, flow.len()));
    root.fields.borrow_mut().clear();
    let fields = root.fields.clone();
    let theme = &root.app.theme;
    let base = colors(theme, SIDE_KEYS);
    let mut state = SideState {
        layout,
        panel,
        regions: [None; 6],
    };
    let mut buttons = div().flex().items_center();
    if scm.is_some() {
        // Always there, with or without a repository, so a refresh can find one made since.
        buttons = buttons.child(
            div()
                .id("scm-refresh")
                .px(px(SIDE_ACTION_PAD))
                .text_size(px(SIDE_ACTION_TEXT))
                .text_color(colors(theme, &["sideBar", "scm.action"]).0)
                .child("\u{21bb}")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|root, ev: &gpui::MouseDownEvent, window, cx| {
                        root.side_down(
                            scm_target(ScmPart::Refresh, None),
                            ev.position,
                            ev.modifiers,
                            ev.click_count as u8,
                            window,
                            cx,
                        );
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
        .px(px(SIDE_PAD))
        .text_size(px(SIDE_TEXT_CAPTION))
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
                shift: shift_px(explorer.frac),
            },
        );
        if let Some(h) = &explorer.file_history {
            put(
                h.height,
                RegionKind::FileHistory {
                    top: h.top,
                    len: h.len,
                    shift: shift_px(h.frac),
                },
            );
        }
        if let Some(h) = &explorer.history {
            put(
                h.height,
                RegionKind::GitHistory {
                    top: h.top,
                    len: h.len,
                    shift: shift_px(h.frac),
                },
            );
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
                kind: RegionKind::GitHistory {
                    top: h.top,
                    len: h.len,
                    shift: shift_px(h.frac),
                },
            });
        }
        scm_view(theme, scm, layout.cols, cx)
    } else if let Some(search) = search {
        state.regions[0] = Some(Region {
            first: SideSearch::header_rows(
                search.replacing,
                search.details,
                search.error.is_some(),
                search.summary.is_some(),
                search.warning.is_some(),
            ),
            rows: search.list_rows,
            kind: RegionKind::SearchList {
                shift: shift_px(search.frac),
            },
        });
        search_view(theme, search, &fields, cx)
    } else if let Some(tools) = tools {
        state.regions[0] = Some(Region {
            first: 0,
            rows: layout.rows,
            kind: RegionKind::Tools,
        });
        tools_view(theme, tools, cx)
    } else if let Some(review) = review {
        let top = review.top.len();
        let mut put = |first: usize, rows: usize, kind: RegionKind| {
            if rows > 0
                && let Some(slot) = state.regions.iter_mut().find(|r| r.is_none())
            {
                *slot = Some(Region { first, rows, kind });
            }
        };
        if let Some(c) = &review.conv {
            let first = review.conv_first() + 2 + usize::from(c.error.is_some());
            put(
                first,
                c.height.saturating_sub(2 + usize::from(c.error.is_some())),
                RegionKind::ReviewConv { top: c.top, len: c.len },
            );
        }
        if let Some(f) = &review.files {
            put(review.files_list_first(), f.list_rows, RegionKind::ReviewFiles);
        }
        put(top, layout.rows.saturating_sub(top), RegionKind::ReviewBody);
        review_view(theme, review, &flow, cx)
    } else {
        div().into_any_element()
    };
    let border = colors(theme, &["sideBar.border"]).0;
    let sash = div()
        .id("side-sash")
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .w(px(SASH_W))
        // The rows under it aren't hovered: their move handlers would take the resize arrow away.
        .block_mouse_except_scroll()
        .child(
            div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(px(SIDE_LINE))
                .bg(border),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|root, ev: &gpui::MouseDownEvent, window, cx| {
                root.side_down(
                    MouseTarget::SideBorder,
                    ev.position,
                    ev.modifiers,
                    ev.click_count as u8,
                    window,
                    cx,
                );
                cx.stop_propagation();
            }),
        )
        .on_mouse_move(cx.listener(|root, _ev: &gpui::MouseMoveEvent, _window, cx| {
            root.set_pointer_shape(jed::gui::Pointer::ColResize, cx);
        }));
    let bars = bar_elements(root, &state, cx);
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
    .children(bars)
    .child(sash)
    .on_mouse_down(
        MouseButton::Right,
        cx.listener(|root, ev: &gpui::MouseDownEvent, window, cx| {
            let blank = match root.app.ui.side_panel {
                SidePanel::SourceControl => SideHit::Scm(None),
                SidePanel::Review => SideHit::Review(None),
                _ => SideHit::Plain,
            };
            root.side_context(
                MouseTarget::SidePanel(blank),
                ev.position,
                ev.modifiers,
                ev.click_count as u8,
                window,
                cx,
            );
            cx.stop_propagation();
        }),
    )
    .on_mouse_down(
        MouseButton::Left,
        cx.listener(|root, ev: &gpui::MouseDownEvent, window, cx| {
            let blank = match root.app.ui.side_panel {
                SidePanel::SourceControl => SideHit::Scm(None),
                SidePanel::Review => SideHit::Review(None),
                _ => SideHit::Plain,
            };
            root.side_down(
                MouseTarget::SidePanel(blank),
                ev.position,
                ev.modifiers,
                ev.click_count as u8,
                window,
                cx,
            );
            cx.stop_propagation();
        }),
    )
    .on_mouse_move(cx.listener(|root, _ev: &gpui::MouseMoveEvent, _window, cx| {
        // A move no row took (the branch line, a history section, blank space): no row is hovered.
        if root.app.ui.side_panel == SidePanel::SourceControl && root.app.scm.hover.is_some() {
            root.side_move(MouseTarget::SidePanel(SideHit::Scm(None)), cx);
        } else if root.app.ui.side_panel == SidePanel::Search && root.app.search_hovered().is_some() {
            root.side_move(MouseTarget::SidePanel(SideHit::Search(None)), cx);
        }
    }))
    .on_hover(cx.listener(|root, hovered: &bool, _window, cx| {
        // The pointer leaving the panel takes the hovered Source Control row's buttons away.
        if !*hovered && root.app.ui.side_panel == SidePanel::SourceControl {
            root.side_move(MouseTarget::SidePanel(SideHit::Scm(None)), cx);
        } else if !*hovered && root.app.ui.side_panel == SidePanel::Search && root.app.search_hovered().is_some() {
            root.side_move(MouseTarget::SidePanel(SideHit::Search(None)), cx);
        }
    }))
    .on_scroll(cx.listener(move |root, ev: &gpui::ScrollEvent, _window, cx| {
        // The side rows are `ROW_H` tall.
        let notch = root.app.settings.mouse_wheel_scroll_lines;
        let (dx, dy) = crate::editor::scroll_lines(ev.delta, layout.advance, px(ROW_H), notch);
        root.side_wheel(dx, dy, ev.position, cx);
        cx.stop_propagation();
    }));
    (el.into_any_element(), state)
}

/// A side list's scroll bar track in window pixels: where its target's rows are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarGeom {
    pub target: ScrollTarget,
    /// The track's left edge in window pixels.
    pub x: Pixels,
    pub top: Pixels,
    /// The track's length in pixels.
    pub len: u16,
}

impl Region {
    /// The scroll bar this region's list has: what it scrolls, its first body row and row count.
    fn bar(&self, panel: SidePanel) -> Option<(ScrollTarget, usize, usize)> {
        let (target, skip) = match self.kind {
            RegionKind::Tree { .. } => (ScrollTarget::Side(panel), 0),
            RegionKind::FileHistory { .. } => (ScrollTarget::FileHistory, 1),
            RegionKind::GitHistory { .. } => (ScrollTarget::History, 1),
            RegionKind::Scm => (ScrollTarget::Side(SidePanel::SourceControl), 0),
            RegionKind::SearchList { .. } => (ScrollTarget::Side(SidePanel::Search), 0),
            RegionKind::Tools => (ScrollTarget::Side(SidePanel::Tools), 0),
            RegionKind::ReviewFiles => (ScrollTarget::Side(SidePanel::Review), 0),
            RegionKind::ReviewConv { .. } | RegionKind::ReviewBody => return None,
        };
        (self.rows > skip).then_some((target, self.first + skip, self.rows - skip))
    }
}

impl SideState {
    /// The panel's scroll bar tracks, one per scrolled list.
    pub fn bars(&self) -> Vec<BarGeom> {
        self.regions
            .iter()
            .flatten()
            .filter_map(|r| r.bar(self.panel))
            .map(|(target, first, rows)| BarGeom {
                target,
                x: self.layout.left + self.layout.width - px(SASH_W + BAR_W),
                top: self.layout.body_top + px(ROW_H * first as f32),
                len: (ROW_H * rows as f32) as u16,
            })
            .collect()
    }
}

/// A scroll bar's thumb, in the colour for its state.
pub(crate) fn thumb_element(theme: &Theme, bar: &SideBar) -> gpui::Div {
    let key = if bar.dragged {
        "scrollbarSlider.activeBackground"
    } else if bar.hot {
        "scrollbarSlider.hoverBackground"
    } else {
        "scrollbarSlider.background"
    };
    let (fg, bg) = colors(theme, &[key]);
    div()
        .absolute()
        .left(px(SIDE_THUMB_INSET))
        .right(px(SIDE_THUMB_INSET))
        .top(px(f32::from(bar.start)))
        .h(px(f32::from(bar.len)))
        .rounded(px(SIDE_THUMB_RADIUS))
        .bg(bg.unwrap_or(fg))
}

/// The scroll bars: a track over each scrolled list's right edge with its thumb, the thumb
/// drawn only while there is something to scroll.
fn bar_elements(root: &mut Root, state: &SideState, cx: &mut Context<Root>) -> Vec<AnyElement> {
    let mut out = Vec::new();
    for geom in state.bars() {
        let Some(bar) = root.app.side_bar(geom.target, geom.len) else {
            continue;
        };
        let thumb = thumb_element(&root.app.theme, &bar);
        let top = geom.top;
        let (target, len) = (geom.target, geom.len);
        let down = cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
            root.side_bar_down(target, top, len, ev.position, ev.click_count as u8, window, cx);
            cx.stop_propagation();
        });
        let moved = cx.listener(move |root, ev: &gpui::MouseMoveEvent, _window, cx| {
            root.side_bar_move(target, top, len, ev.position, cx);
            cx.stop_propagation();
        });
        out.push(
            div()
                .id(("side-bar", out.len()))
                .absolute()
                .right(px(SASH_W))
                .top(top)
                .w(px(BAR_W))
                .h(px(f32::from(len)))
                .child(thumb)
                .on_mouse_down(MouseButton::Left, down)
                .on_mouse_move(moved)
                .into_any_element(),
        );
    }
    out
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
    // A pixel wheel's partly scrolled first row: the rows sit that far up (one more is below).
    let mut inner = shifted_rows(explorer.frac, ROW_H);
    for row in &explorer.rows {
        inner = inner.child(explorer_row(theme, row, explorer.focused, cx));
    }
    list = list.child(inner);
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
        .px(px(SIDE_PAD))
        .text_size(px(SIDE_TEXT_CAPTION))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(colors(theme, &["sideBar", "sideBar.header"]).0)
        .child(format!("{marker} {title}"))
}

/// A history section (File History, Git History or the COMMITS pane): the collapsible header and
/// the rows (or the note that replaces an empty list). Its divider is no row of its own: a 1 px
/// line on the header's top edge with a `SASH_GRAB` band straddling it (drawn from the section, so
/// it overflows into the list above) that drags the section's height.
fn history_section(theme: &Theme, h: &SideHistory, file: bool, cols: u16, cx: &mut Context<Root>) -> AnyElement {
    let (divider, header) = if file {
        (MouseTarget::FileHistoryDivider, MouseTarget::FileHistoryHeader)
    } else {
        (MouseTarget::HistoryDivider, MouseTarget::HistoryHeader)
    };
    let border = colors(theme, &["sideBar.border"]).0;
    let line = div().absolute().left_0().right_0().top_0().h(px(SIDE_LINE)).bg(border);
    let band = div()
        .id(("history-divider", usize::from(file)))
        .absolute()
        .left_0()
        .right_0()
        .top(px(-SASH_GRAB / 2.))
        .h(px(SASH_GRAB))
        .cursor_row_resize()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
                root.side_down(
                    divider.clone(),
                    ev.position,
                    ev.modifiers,
                    ev.click_count as u8,
                    window,
                    cx,
                );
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
                .px(px(SIDE_PAD))
                .text_size(px(SIDE_TEXT_CAPTION))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(colors(theme, &["sideBar", "sideBar.header"]).0)
                .child(format!("{marker} {}", h.title)),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
                root.side_down(
                    header.clone(),
                    ev.position,
                    ev.modifiers,
                    ev.click_count as u8,
                    window,
                    cx,
                );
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
                .px(px(SIDE_PAD))
                .h(px(ROW_H))
                .flex()
                .items_center()
                .text_size(px(SIDE_TEXT_SMALL))
                .text_color(colors(theme, &["sideBar", "sideBar.dim"]).0)
                .child(note.clone()),
        );
    }
    let mut rows = shifted_rows(h.frac, ROW_H);
    for row in &h.rows {
        rows = rows.child(history_row(theme, row, h.focused, file, cols, cx));
    }
    list = list.child(rows);
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .h(px(ROW_H * h.height as f32))
        .child(header)
        .child(list)
        .child(line)
        .child(band)
        .into_any_element()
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
        .pl(px(SIDE_PAD))
        .pr(px(ROW_PR))
        .gap(px(SIDE_GAP))
        .text_size(px(SIDE_TEXT_SMALL))
        .text_color(fg);
    if let Some(bg) = bg {
        el = el.bg(bg);
    }
    el = match &row.cells {
        HistoryCells::Commit(c) => {
            let parts = c.parts(usize::from(cols));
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
            root.side_down(
                target.clone(),
                ev.position,
                ev.modifiers,
                ev.click_count as u8,
                window,
                cx,
            );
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
        .px(px(SIDE_PAD))
        .text_size(px(SIDE_TEXT_CAPTION))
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
                .px(px(SIDE_PAD))
                .h(px(ROW_H))
                .flex()
                .items_center()
                .text_size(px(SIDE_TEXT_SMALL))
                .text_color(colors(theme, &["sideBar", "sideBar.dim"]).0)
                .child(note),
        );
    }
    let mut rows = shifted_rows(scm.frac, ROW_H);
    for row in &scm.rows {
        rows = rows.child(scm_row(theme, row, scm.focused, cx));
    }
    list = list.child(rows);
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
        .pl(px(SIDE_PAD))
        .pr(px(ROW_PR))
        .gap(px(SIDE_GAP))
        .text_size(px(SIDE_TEXT))
        .text_color(fg);
    if let Some(bg) = bg {
        el = el.bg(bg);
    }
    let button = |id: &'static str, glyph: &'static str, part: ScmPart, cx: &mut Context<Root>| {
        let key = key.clone();
        div()
            .id((id, row.index))
            .flex_none()
            .w(px(SIDE_BUTTON_W))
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
                    root.side_down(
                        scm_target(part.clone(), Some(key.clone())),
                        ev.position,
                        ev.modifiers,
                        ev.click_count as u8,
                        window,
                        cx,
                    );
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
                .px(px(SIDE_BADGE_PAD))
                .text_size(px(SIDE_TEXT_CAPTION))
                .text_color(badge_fg)
                .child(count.to_string());
            if let Some(b) = badge_bg {
                badge = badge.bg(b);
            }
            let mut el = el
                .child(
                    div()
                        .flex_none()
                        .w(px(SIDE_CHEVRON_W))
                        .text_size(px(SIDE_CHEVRON_TEXT))
                        .child(marker),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_size(px(SIDE_TEXT_CAPTION))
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
            let mut el = el.pl(px(SIDE_SCM_FILE_PL)).child(name_el).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(SIDE_TEXT_CAPTION))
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
                    .w(px(SIDE_CHEVRON_W))
                    .text_size(px(SIDE_TEXT_CAPTION))
                    .text_color(colour)
                    .child(letter.to_string()),
            )
        }
    };
    let down = scm_target(ScmPart::Row(key.clone()), Some(key.clone()));
    let over = scm_target(ScmPart::Elsewhere, Some(key));
    let menu = down.clone();
    el.on_mouse_down(
        MouseButton::Right,
        cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
            root.side_context(
                menu.clone(),
                ev.position,
                ev.modifiers,
                ev.click_count as u8,
                window,
                cx,
            );
            cx.stop_propagation();
        }),
    )
    .on_mouse_down(
        MouseButton::Left,
        cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
            root.side_down(
                down.clone(),
                ev.position,
                ev.modifiers,
                ev.click_count as u8,
                window,
                cx,
            );
            cx.stop_propagation();
        }),
    )
    .on_mouse_move(cx.listener(move |root, _ev: &gpui::MouseMoveEvent, _window, cx| {
        root.side_move(over.clone(), cx);
        cx.stop_propagation();
    }))
}

#[cfg(test)]
thread_local! {
    /// Where the last frame painted each probed element of a side row (tests read it).
    pub(crate) static PAINTED: std::cell::RefCell<std::collections::HashMap<String, gpui::Bounds<Pixels>>> =
        Default::default();
}

/// `el`, recording its painted bounds under `"{what}-{index}"` in `PAINTED` (an absolute child
/// spans it).
#[cfg(test)]
fn probe<E: ParentElement>(el: E, what: &'static str, index: usize) -> E {
    let key = format!("{what}-{index}");
    el.child(
        gpui::canvas(
            move |bounds, _, _| {
                PAINTED.with(|p| p.borrow_mut().insert(key, bounds));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full(),
    )
}

/// `el` as it is: only tests record where side rows were painted.
#[cfg(not(test))]
fn probe<E>(el: E, _what: &'static str, _index: usize) -> E {
    el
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
        Some(field) => div()
            .flex_1()
            .min_w_0()
            .child(FieldElement::new(field.clone(), "", field_colors(theme), focused))
            .into_any_element(),
        None => probe(
            div().flex_1().truncate().child(row.name.clone()),
            "explorer-name",
            index,
        )
        .into_any_element(),
    };
    let mut el = div()
        .id(("explorer-row", index))
        .flex()
        .items_center()
        .flex_none()
        .w_full()
        .h(px(ROW_H))
        .pl(px(SIDE_PAD + SIDE_INDENT * row.depth as f32))
        .pr(px(ROW_PR))
        .gap(px(SIDE_GAP_TIGHT))
        .text_size(px(SIDE_TEXT))
        .text_color(fg)
        .child(
            div()
                .flex_none()
                .w(px(SIDE_CHEVRON_W))
                .text_size(px(SIDE_CHEVRON_TEXT))
                .child(chevron),
        )
        .child(name);
    if let Some(bg) = bg {
        el = el.bg(bg);
    }
    if let Some(letter) = row.letter() {
        el = el.child(probe(
            div()
                .flex_none()
                .text_size(px(SIDE_TEXT_CAPTION))
                .child(letter.to_string()),
            "explorer-letter",
            index,
        ));
    }
    el.on_mouse_down(
        MouseButton::Left,
        cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
            root.side_down(
                MouseTarget::ExplorerRow(index),
                ev.position,
                ev.modifiers,
                ev.click_count as u8,
                window,
                cx,
            );
            cx.stop_propagation();
        }),
    )
    .on_mouse_down(
        MouseButton::Right,
        cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
            root.side_context(
                MouseTarget::ExplorerRow(index),
                ev.position,
                ev.modifiers,
                ev.click_count as u8,
                window,
                cx,
            );
            cx.stop_propagation();
        }),
    )
    .on_mouse_move(cx.listener(move |root, _ev: &gpui::MouseMoveEvent, _window, cx| {
        // No `stop_propagation`: a held drag's moves still reach `Root::pointer`.
        root.side_move(MouseTarget::ExplorerRow(index), cx);
    }))
}

/// The colours of an input field: the side bar's input fill, its selection and its hint.
pub fn field_colors(theme: &Theme) -> FieldColors {
    let (fg, bg) = colors(theme, &["sideBar", "dialog.input"]);
    FieldColors {
        fg,
        bg,
        selection: colors(theme, &["sideBar", "dialog.input", "editor.selection"]).1,
        placeholder: colors(theme, &["sideBar", "dialog.input", "sideBar.dim"]).0,
    }
}

/// The pixel point of the activity bar's icon `index`, centred (tests).
#[cfg(test)]
pub fn icon_point(index: usize) -> Point<Pixels> {
    gpui::point(px(ACTIVITY_W / 2.), px(ACTIVITY_W * (index as f32 + 0.5)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_px_at_takes_the_pointer_offset_and_clamps_it() {
        let layout = SideLayout {
            left: px(48.),
            width: px(240.),
            cols: 30,
            body_top: px(59.),
            rows: 10,
            advance: px(8.),
            max_width: px(1000.),
        };
        assert_eq!(layout.width_px_at(px(48. + 300.)), 300);
        assert_eq!(
            layout.width_px_at(px(0.)),
            crate::style::SIDE_MIN_W as u16,
            "clamped to the panel's minimum"
        );
        assert_eq!(layout.width_px_at(px(5000.)), 1000, "clamped to the window's room");
    }

    fn layout() -> SideLayout {
        SideLayout {
            left: px(48.),
            width: px(240.),
            cols: 30,
            body_top: px(59.),
            rows: 20,
            advance: px(8.),
            max_width: px(1000.),
        }
    }

    #[test]
    fn target_at_counts_a_pixel_scrolled_lists_rows_from_where_they_are_drawn() {
        let layout = layout();
        let region = |first, rows, kind| Some(Region { first, rows, kind });
        let state = SideState {
            layout,
            panel: SidePanel::Explorer,
            regions: [
                region(
                    0,
                    10,
                    RegionKind::Tree {
                        scroll: 5,
                        count: 40,
                        shift: 10,
                    },
                ),
                region(
                    10,
                    6,
                    RegionKind::GitHistory {
                        top: 2,
                        len: 20,
                        shift: 10,
                    },
                ),
                None,
                None,
                None,
                None,
            ],
        };
        let y = |n: f32| px(59. + ROW_H * n);
        let at = |n: f32| layout.target_at(gpui::point(px(100.), y(n)), &state);
        // The first drawn row is 10 px up: row 5's last ROW_H - 10 px are at the top.
        assert_eq!(at(0.), MouseTarget::ExplorerRow(5));
        assert_eq!(
            layout.target_at(gpui::point(px(100.), px(59. + ROW_H - 9.)), &state),
            MouseTarget::ExplorerRow(6)
        );
        // A history's divider line and header don't shift; its rows do.
        assert_eq!(at(10.), MouseTarget::HistoryDivider);
        assert_eq!(at(10.5), MouseTarget::HistoryHeader);
        assert_eq!(at(11.), MouseTarget::HistoryRow(2));
        assert_eq!(
            layout.target_at(gpui::point(px(100.), px(59. + ROW_H * 12. - 9.)), &state),
            MouseTarget::HistoryRow(3)
        );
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
                    kind: RegionKind::Tree {
                        scroll: 0,
                        count: 4,
                        shift: 0,
                    },
                }),
                Some(Region {
                    first: 10,
                    rows: 4,
                    kind: RegionKind::FileHistory {
                        top: 0,
                        len: 1,
                        shift: 0,
                    },
                }),
                Some(Region {
                    first: 14,
                    rows: 6,
                    kind: RegionKind::GitHistory {
                        top: 3,
                        len: 9,
                        shift: 0,
                    },
                }),
                None,
                None,
                None,
            ],
        };
        let at = |n: f32| layout.target_at(gpui::point(px(100.), px(59. + ROW_H * n + 5.)), &state);
        assert_eq!(at(3.), MouseTarget::ExplorerRow(3));
        assert_eq!(
            at(4.),
            MouseTarget::SidePanel(SideHit::Plain),
            "below the tree's last row"
        );
        assert_eq!(at(10.), MouseTarget::FileHistoryHeader);
        assert_eq!(
            at(11.),
            MouseTarget::FileHistoryRow(0),
            "the list starts right under the header"
        );
        assert_eq!(at(12.), MouseTarget::SidePanel(SideHit::Plain), "past the entries");
        assert_eq!(at(14.), MouseTarget::HistoryHeader);
        assert_eq!(at(15.), MouseTarget::HistoryRow(3), "the list's top is added");
        assert_eq!(at(19.), MouseTarget::HistoryRow(7));
        // The divider is the SASH_GRAB band on the header's top edge, half of it above.
        let y = |dy: f32| layout.target_at(gpui::point(px(100.), px(59. + ROW_H * 14. + dy)), &state);
        assert_eq!(y(-2.), MouseTarget::HistoryDivider);
        assert_eq!(y(0.), MouseTarget::HistoryDivider);
        assert_eq!(y(1.9), MouseTarget::HistoryDivider);
        assert_eq!(y(2.), MouseTarget::HistoryHeader);
        assert_eq!(y(-2.1), MouseTarget::SidePanel(SideHit::Plain), "the list above");
        // File History's divider likewise, with its upper half over the tree's last row.
        let f = |dy: f32| layout.target_at(gpui::point(px(100.), px(59. + ROW_H * 10. + dy)), &state);
        assert_eq!(f(-1.), MouseTarget::FileHistoryDivider, "1 px above the top edge");
        assert_eq!(f(0.), MouseTarget::FileHistoryDivider);
        assert_eq!(f(2.), MouseTarget::FileHistoryHeader);
        assert_eq!(y(-1.), MouseTarget::HistoryDivider, "1 px above the top edge");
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
                None,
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
        let state = SideState {
            layout,
            panel: SidePanel::Explorer,
            regions: [None; 6],
        };
        let at = |y: f32| layout.point_at(gpui::point(px(48. + 8. * 4.5), px(y)), &state);
        let p = at(59. + ROW_H * 14. + 3.);
        assert_eq!(
            (p.width_px, p.to_bottom, p.body),
            (crate::style::SIDE_MIN_W as u16, 6, 20)
        );
        assert_eq!(at(10.).to_bottom, 20, "above the body: its whole height");
        assert_eq!(at(59. + ROW_H * 40.).to_bottom, 0, "below it: none");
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
            max_width: px(1000.),
        };
        let state = SideState {
            layout,
            panel: SidePanel::Explorer,
            regions: [
                Some(Region {
                    first: 0,
                    rows: 10,
                    kind: RegionKind::Tree {
                        scroll: 5,
                        count: 7,
                        shift: 0,
                    },
                }),
                None,
                None,
                None,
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

    #[test]
    fn scroll_bars_sit_on_each_lists_rows_and_review_targets_resolve() {
        let layout = layout();
        let state = SideState {
            layout,
            panel: SidePanel::Explorer,
            regions: [
                Some(Region {
                    first: 0,
                    rows: 10,
                    kind: RegionKind::Tree {
                        scroll: 0,
                        count: 40,
                        shift: 0,
                    },
                }),
                Some(Region {
                    first: 10,
                    rows: 4,
                    kind: RegionKind::FileHistory {
                        top: 0,
                        len: 9,
                        shift: 0,
                    },
                }),
                Some(Region {
                    first: 14,
                    rows: 6,
                    kind: RegionKind::ReviewBody,
                }),
                Some(Region {
                    first: 20,
                    rows: 5,
                    kind: RegionKind::GitHistory {
                        top: 0,
                        len: 9,
                        shift: 0,
                    },
                }),
                None,
                None,
            ],
        };
        let bars = state.bars();
        assert_eq!(bars.len(), 3, "the review body has no bar of its own");
        assert_eq!(bars[2].target, ScrollTarget::History);
        assert_eq!(bars[2].top, px(59. + ROW_H * 21.), "under the header row");
        assert_eq!(bars[2].len, (ROW_H * 4.) as u16);
        assert_eq!((bars[0].top, bars[0].len), (px(59.), (ROW_H * 10.) as u16));
        assert_eq!(bars[1].target, ScrollTarget::FileHistory);
        assert_eq!(bars[1].top, px(59. + ROW_H * 11.), "under the header row");
        assert_eq!(bars[1].len, (ROW_H * 3.) as u16);
        // A review divider drag measures from the review body's rows.
        let p = layout.point_at(gpui::point(px(100.), px(59. + ROW_H * 16.5)), &state);
        assert_eq!((p.body, p.to_bottom), (6, 4));
    }

    /// CONVERSATIONS' items are two lines each: a pointer on either line of the last item (where
    /// the line number alone would pass the length) is on that item, and under it on none.
    #[test]
    fn target_at_maps_conversation_lines_to_items_up_to_the_last() {
        let layout = layout();
        let state = SideState {
            layout,
            panel: SidePanel::Review,
            regions: [
                Some(Region {
                    first: 4,
                    rows: 6,
                    kind: RegionKind::ReviewConv { top: 2, len: 4 },
                }),
                None,
                None,
                None,
                None,
                None,
            ],
        };
        let at = |n: f32| layout.target_at(gpui::point(px(100.), px(59. + ROW_H * (4. + n) + 1.)), &state);
        let item = |i: usize| MouseTarget::SidePanel(SideHit::Review(Some(ReviewPart::ConvList(Some((i, 4))))));
        assert_eq!((at(0.), at(1.)), (item(2), item(2)));
        assert_eq!((at(2.), at(3.)), (item(3), item(3)), "the last item's two lines");
        assert_eq!(
            at(4.),
            MouseTarget::SidePanel(SideHit::Review(None)),
            "past the last item"
        );
    }
}
