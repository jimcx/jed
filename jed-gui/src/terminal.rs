//! The terminal area as a gpui `Element`: it fills its parent (the editor column's bottom, at a
//! fixed height the `Root` gives it), lays the terminal area's split tree out in pixels, and
//! paints each group's tab bar in the UI font and its shell grid as cells in the editor font,
//! then reports the geometry (`TerminalState`) back to the `Root` for the mouse. Its top row is
//! the border (a 1 px line, as the TUI's `borders`); the groups fill the rest.

use gpui::{
    App, Bounds, DispatchPhase, Element, ElementId, Entity, GlobalElementId, Hsla, InspectorElementId, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollEvent, Window, fill, point, px, relative, size,
};
use jed::gui::jtui::style::Style;
use jed::gui::{
    Button, CellRect, CursorStyle, GroupContent, GroupLayout, GroupLayouts, GroupRows, MouseTarget, PointerKind,
};

use crate::editor::{
    AreaGeom, CellShift, ChromeColors, GroupGeom, LaidMarkdown, Metrics, TabFont, bar_target_at, cell_bounds, hsla,
    lay_group_chrome, layout_tree, paint_cells_shifted, paint_cells_with, paint_tab_bar, paint_text, scroll_lines,
    splash_rows,
};
use crate::root::Root;
use crate::style;

/// Where the last terminal-area paint laid the area, kept by the `Root` to turn pixels into cells.
#[derive(Clone)]
pub struct TerminalState {
    /// The area's groups (their tab bars, content areas and hit data) and dividers.
    pub view: AreaGeom,
    /// The element's whole bounds (its top 1 px line is the border).
    pub bounds: Bounds<Pixels>,
    /// The border's grab band: `style::SASH_GRAB` tall, centred on the 1 px line, so it reaches
    /// into the element above (the editor or the bottom panel) as a divider's band does.
    pub border: Bounds<Pixels>,
    pub layouts: GroupLayouts,
    pub metrics: Metrics,
}

/// What the pointer is over in the terminal area: the border, a divider, a tab's close / the tab
/// / its bar, a scroll bar, or a shell's screen (through the core's `group_content_target`).
pub(crate) fn target(app: &mut jed::gui::App, state: &TerminalState, p: Point<Pixels>) -> MouseTarget {
    if app.prompt.is_some() {
        return MouseTarget::Nothing;
    }
    if state.border.contains(&p) {
        return MouseTarget::TerminalBorder;
    }
    if let Some(d) = state.view.divider_at(p) {
        return MouseTarget::Divider(d.id.clone());
    }
    if let Some(target) = state.view.groups.iter().find_map(|g| bar_target_at(g, p)) {
        return target;
    }
    let Some(g) = state.view.group_at(p) else {
        return MouseTarget::Nothing;
    };
    let (col, row) = g.content_cell(&state.metrics, p);
    let hits = state.layouts.get(g.id);
    let target = app.group_content_target(g.id, hits, col, row);
    // A shell scrolled back by a fraction of a row is hit where it is drawn (its scroll bars
    // are not scrolled).
    match hits.filter(|h| h.top_frac > 0.) {
        Some(h) if matches!(target, MouseTarget::Editor(_)) => {
            let y = (p.y - g.editor_origin.y) / state.metrics.line_height;
            app.group_content_target(g.id, hits, col, (y + h.top_frac).floor() as i32)
        }
        _ => target,
    }
}

/// One group as `prepaint` resolved it for `paint`.
struct LaidGroup {
    id: jed::gui::GroupId,
    splash: Vec<(u16, u16, String, Style)>,
    md: Option<LaidMarkdown>,
    image: Option<crate::image::LaidImage>,
}

/// What `prepaint` hands to `paint`.
pub struct LaidTerminal {
    metrics: Metrics,
    origin: Point<Pixels>,
    groups: Vec<LaidGroup>,
    /// The area's state (geometry, hits, layout), moved into the `Root` once painted.
    state: Option<TerminalState>,
    divider_color: Hsla,
    shade_color: Hsla,
    cursor_color: Hsla,
    cursor_style: CursorStyle,
    /// The caret's blink's visible half (`cursor_blinking` off: always).
    show_cursor: bool,
    /// The theme's `editor` style: the background of a splash.
    editor: Style,
    tab_font: TabFont,
}

/// The terminal area's element.
pub struct TerminalElement {
    root: Entity<Root>,
}

impl TerminalElement {
    pub fn new(root: Entity<Root>) -> Self {
        Self { root }
    }

    /// The pointer over the terminal area: presses and the wheel inside the bounds, a move for the
    /// hover. A drag's moves and release arrive through the editor element's `Root::pointer`.
    fn listen(&self, metrics: Metrics, whole: Bounds<Pixels>, window: &mut Window) {
        let root = self.root.clone();
        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !whole.contains(&ev.position) {
                return;
            }
            let kind = match ev.button {
                MouseButton::Left => PointerKind::Down(Button::Left),
                MouseButton::Middle => PointerKind::Down(Button::Middle),
                _ => return,
            };
            root.update(cx, |r, cx| {
                r.terminal_event(kind, ev.click_count as u8, ev.position, ev.modifiers, window, cx)
            });
        });
        let root = self.root.clone();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || ev.pressed_button.is_some() || !whole.contains(&ev.position) {
                return;
            }
            root.update(cx, |r, cx| {
                r.terminal_event(
                    PointerKind::Move { button: None },
                    0,
                    ev.position,
                    ev.modifiers,
                    window,
                    cx,
                )
            });
        });
        let (root, m) = (self.root.clone(), metrics);
        window.on_mouse_event(move |ev: &ScrollEvent, phase, _window, cx| {
            if phase != DispatchPhase::Bubble || !whole.contains(&ev.position) {
                return;
            }
            root.update(cx, |r, cx| {
                let notch = r.app.settings.mouse_wheel_scroll_lines;
                let (dx, dy) = scroll_lines(ev.delta, m.advance, m.line_height, notch);
                r.terminal_wheel(dx, dy, ev.position, cx)
            });
        });
    }
}

impl Element for TerminalElement {
    type RequestLayoutState = ();
    type PrepaintState = LaidTerminal;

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
    ) -> LaidTerminal {
        let system = window.text_system().clone();
        let tab_font = TabFont::of(window);
        let (font, font_size) = self
            .root
            .update(cx, |root, _| (root.editor_font(&system), root.app.settings.font_size));
        let metrics = Metrics::measure(window, font, font_size);
        let origin = bounds.origin;
        let (now, reduce_motion) = (cx.background_executor().now(), cx.reduce_motion());
        let state = self.root.update(cx, |root, rcx| {
            let editor = root.app.theme.neutral("editor");
            let colors = ChromeColors::of(&root.app.theme);
            let cursor_style = root.app.settings.cursor_style;
            let show_cursor = root.cursor_visible();
            // The top row is the border; the groups lay out below it.
            let groups_area = Bounds::new(
                point(origin.x, origin.y + px(style::SASH_WIDTH)),
                size(
                    bounds.size.width,
                    (bounds.size.height - px(style::SASH_WIDTH)).max(px(0.)),
                ),
            );
            let tree = root.app.tree_view(true);
            let mut cells = Vec::new();
            let mut dividers = Vec::new();
            layout_tree(&tree, groups_area, true, &mut cells, &mut dividers);
            let mut laid_groups = Vec::new();
            let mut geoms = Vec::new();
            let mut layouts = GroupLayouts::default();
            let mut animating = false;
            for (id, area) in cells {
                let chrome = lay_group_chrome(root, id, area, &tab_font, &system, &metrics, now, reduce_motion);
                animating |= chrome.animating;
                let (content, cols, rows) = (chrome.content, chrome.cols, chrome.rows);
                let kind = root.app.group_content_kind(id).unwrap_or(GroupContent::Splash);
                let frame = root.app.group_content(id, cols, rows, 0);
                let mut shell = None;
                let mut editor_cells = CellRect::new(0, 0, cols, rows);
                if let Some(frame) = frame {
                    editor_cells = frame.editor;
                    if let Some(GroupLayout { rows: lrows, hit, .. }) = frame.layout {
                        layouts.push(hit);
                        if let GroupRows::Shell(r) = lrows {
                            shell = Some(r);
                        }
                    }
                }
                let md = if kind == GroupContent::Markdown {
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
                geom.shell = shell;
                geoms.push(geom);
                laid_groups.push(LaidGroup { id, splash, md, image });
            }
            let grab = (style::SASH_GRAB - style::SASH_WIDTH) / 2.;
            let state = TerminalState {
                view: AreaGeom {
                    groups: geoms,
                    dividers,
                },
                bounds,
                border: Bounds::new(
                    point(origin.x, origin.y - px(grab)),
                    size(bounds.size.width, px(style::SASH_GRAB)),
                ),
                layouts,
                metrics: metrics.clone(),
            };
            (
                LaidTerminal {
                    metrics: metrics.clone(),
                    origin,
                    groups: laid_groups,
                    state: Some(state),
                    divider_color: colors.divider,
                    shade_color: colors.shade,
                    cursor_color: colors.cursor,
                    cursor_style,
                    show_cursor,
                    editor,
                    tab_font,
                },
                animating,
            )
        });
        let (laid, animating) = state;
        if animating {
            // A drop shade is easing to a new zone: draw the next frame too.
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
        laid: &mut LaidTerminal,
        window: &mut Window,
        cx: &mut App,
    ) {
        let m = laid.metrics.clone();
        let state = laid.state.as_ref().expect("prepaint laid the terminal state");
        // The top row is the border (as the TUI's `borders`).
        window.paint_quad(fill(
            Bounds::new(laid.origin, size(bounds.size.width, px(style::SASH_WIDTH))),
            laid.divider_color,
        ));
        for g in &laid.groups {
            let Some(geom) = state.view.groups.iter().find(|geom| geom.id == g.id) else {
                continue;
            };
            match (&g.md, &geom.shell) {
                _ if g.image.is_some() => g.image.as_ref().expect("checked").paint(window, cx),
                (Some(md), _) => md
                    .layout
                    .paint(geom.rect, md.sx, md.sy, md.selection, md.colors, window, cx),
                (None, Some(term)) => paint_cells_shifted(
                    &term.base,
                    &term.rows,
                    term.cursor.filter(|_| laid.show_cursor),
                    geom.rect,
                    &m,
                    laid.cursor_style,
                    laid.cursor_color,
                    CellShift {
                        frac: term.top_frac,
                        ..CellShift::default()
                    },
                    window,
                    cx,
                ),
                (None, None) => {
                    window.paint_quad(fill(geom.rect, laid.editor.bg.map_or_else(Hsla::default, hsla)));
                    for (x, y, text, style) in &g.splash {
                        let at = (geom.rect.origin.x, geom.rect.origin.y + m.line_height * f32::from(*y));
                        paint_text(text, usize::from(*x), style, &laid.editor, at, &m, window, cx);
                    }
                }
            }
            if let Some(bars) = state.layouts.get(g.id).and_then(|h| h.bars.as_ref())
                && let Some(bar) = &bars.vertical
            {
                paint_cells_with(
                    &bar.base,
                    &bar.rows,
                    None,
                    cell_bounds(geom.rect.origin, &m, bar.area),
                    &m,
                    laid.cursor_style,
                    laid.cursor_color,
                    window,
                    cx,
                );
            }
            if let Some(shade) = geom.shade {
                window.paint_quad(fill(shade, laid.shade_color));
            }
        }
        for d in &state.view.dividers {
            window.paint_quad(fill(d.line, laid.divider_color));
        }
        self.root.update(cx, |root, cx| {
            for geom in &state.view.groups {
                paint_tab_bar(geom, &root.app.theme, &laid.tab_font, window, cx);
            }
        });
        // The state is last paint's truth for the mouse: move it into the root (no clone).
        self.root.update(cx, |root, _| root.terminal = laid.state.take());
        self.listen(m, bounds, window);
    }
}
