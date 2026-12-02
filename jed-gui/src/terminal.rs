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
    bar_target, splash_items,
};

use crate::editor::{
    AreaGeom, DividerGeom, GroupGeom, LaidMarkdown, Metrics, TabFont, cell_bounds, hsla, layout_tabs, layout_tree,
    paint_cells_with, paint_tab_bar, paint_text, scroll_lines,
};
use crate::root::Root;
use crate::style;

/// Where the last terminal-area paint laid the area, kept by the `Root` to turn pixels into cells.
#[derive(Clone)]
pub struct TerminalState {
    /// The area's groups (their tab bars, content areas and hit data) and dividers.
    pub view: AreaGeom,
    /// The area's size in cells (its border row included; the GUI tests read it).
    #[allow(dead_code)]
    pub size: (u16, u16),
    /// The element's whole bounds (its top row is the border).
    pub bounds: Bounds<Pixels>,
    pub layouts: GroupLayouts,
    pub metrics: Metrics,
    /// The area's top left, in window pixels.
    pub origin: Point<Pixels>,
}

impl TerminalState {
    /// The cell inside `g`'s content area under `p`.
    pub fn content_cell(&self, g: &GroupGeom, p: Point<Pixels>) -> (i32, i32) {
        let d = p - g.rect.origin;
        (
            (d.x / self.metrics.advance).floor() as i32,
            (d.y / self.metrics.line_height).floor() as i32,
        )
    }
}

/// What the pointer is over in the terminal area: the border, a divider, a tab's close / the tab
/// / its bar, a scroll bar, or a shell's screen (through the core's `group_content_target`).
pub(crate) fn target(app: &mut jed::gui::App, state: &TerminalState, p: Point<Pixels>) -> MouseTarget {
    if app.prompt.is_some() {
        return MouseTarget::Nothing;
    }
    if p.y < state.origin.y + px(style::SASH_WIDTH) {
        return MouseTarget::TerminalBorder;
    }
    if let Some(d) = state.view.divider_at(p) {
        return MouseTarget::Divider(d.id.clone());
    }
    let Some(g) = state.view.groups.iter().find(|g| g.bar.contains(&p)) else {
        let Some(g) = state.view.group_at(p) else {
            return MouseTarget::Nothing;
        };
        let (col, row) = state.content_cell(g, p);
        let hit = state.layouts.get(g.id);
        if let Some((x, y)) = (col >= 0 && row >= 0).then_some((col as u16, row as u16))
            && let Some(bars) = hit.and_then(|h| h.bars.as_ref())
        {
            if let Some(v) = bars
                .vertical
                .as_ref()
                .filter(|v| v.hit.track.contains(jed::gui::Position { x, y }))
            {
                return bar_target(v.target, v.hit, x, y);
            }
            if bars
                .marks
                .as_ref()
                .is_some_and(|m| m.area.contains(jed::gui::Position { x, y }))
            {
                return MouseTarget::Nothing;
            }
        }
        return app.group_content_target(g.id, hit, col, row);
    };
    if let Some(t) = g.tabs.iter().find(|t| t.close.is_some_and(|c| c.contains(&p))) {
        return MouseTarget::TabClose(g.id, t.index);
    }
    if let Some(t) = g.tabs.iter().find(|t| t.bounds.contains(&p)) {
        return MouseTarget::Tab(g.id, t.index);
    }
    MouseTarget::TabBar(g.id)
}

/// One group as `prepaint` resolved it for `paint`.
struct LaidGroup {
    geom: GroupGeom,
    splash: Vec<(u16, u16, String, Style)>,
    md: Option<LaidMarkdown>,
}

/// What `prepaint` hands to `paint`.
pub struct LaidTerminal {
    metrics: Metrics,
    origin: Point<Pixels>,
    groups: Vec<LaidGroup>,
    dividers: Vec<DividerGeom>,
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
            let (dx, dy) = scroll_lines(ev.delta, m.advance, m.line_height);
            root.update(cx, |r, cx| r.terminal_wheel(dx, dy, ev.position, cx));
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
        let ui_style = window.text_style();
        let tab_font = TabFont {
            font: ui_style.font(),
            size: ui_style.font_size.to_pixels(window.rem_size()),
        };
        let (font, font_size) = self
            .root
            .update(cx, |root, _| (root.editor_font(&system), root.app.settings.font_size));
        let metrics = Metrics::measure(window, font, font_size);
        let origin = bounds.origin;
        let state = self.root.update(cx, |root, _| {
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
            let mut layouts = GroupLayouts::default();
            for (id, content) in cells {
                let (bar, content) = if root.app.settings.tabs_at_bottom {
                    (
                        Bounds::new(
                            point(
                                content.origin.x,
                                content.origin.y + content.size.height - px(style::TAB_HEIGHT),
                            ),
                            size(content.size.width, px(style::TAB_HEIGHT)),
                        ),
                        Bounds::new(
                            content.origin,
                            size(
                                content.size.width,
                                (content.size.height - px(style::TAB_HEIGHT)).max(px(0.)),
                            ),
                        ),
                    )
                } else {
                    (
                        Bounds::new(content.origin, size(content.size.width, px(style::TAB_HEIGHT))),
                        Bounds::new(
                            point(content.origin.x, content.origin.y + px(style::TAB_HEIGHT)),
                            size(
                                content.size.width,
                                (content.size.height - px(style::TAB_HEIGHT)).max(px(0.)),
                            ),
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
                let frame = root.app.group_content(id, cols, rows, 0);
                let mut shell = None;
                let mut bars = None;
                let mut editor_cells = CellRect::new(0, 0, cols, rows);
                if let Some(frame) = frame {
                    editor_cells = frame.editor;
                    bars = frame.bars;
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
                            ((content.origin.x - origin.x) / metrics.advance).floor().max(0.) as u16 + editor_cells.x,
                            ((content.origin.y - origin.y) / metrics.line_height).floor().max(0.) as u16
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
                        shell: shell.clone(),
                        banner: None,
                        banner_view: None,
                        bars,
                    },
                    splash,
                    md,
                });
            }
            let state = TerminalState {
                view: AreaGeom {
                    groups: laid_groups.iter().map(|g| g.geom.clone()).collect(),
                    dividers: dividers.clone(),
                },
                size: (
                    (bounds.size.width / metrics.advance).floor() as u16,
                    (bounds.size.height / metrics.line_height).floor() as u16,
                ),
                bounds,
                layouts: layouts.clone(),
                metrics: metrics.clone(),
                origin,
            };
            (
                state,
                laid_groups,
                dividers,
                cursor_color,
                cursor_style,
                show_cursor,
                divider_color,
                shade_color,
                editor,
            )
        });
        let (state, groups, dividers, cursor_color, cursor_style, show_cursor, divider_color, shade_color, editor) =
            state;
        self.root.update(cx, |root, _| root.terminal = Some(state));
        LaidTerminal {
            metrics,
            origin,
            groups,
            dividers,
            divider_color,
            shade_color,
            cursor_color,
            cursor_style,
            show_cursor,
            editor,
            tab_font,
        }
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
        // The top row is the border (as the TUI's `borders`).
        window.paint_quad(fill(
            Bounds::new(laid.origin, size(bounds.size.width, px(style::SASH_WIDTH))),
            laid.divider_color,
        ));
        for g in &laid.groups {
            let geom = &g.geom;
            match (&g.md, &g.geom.shell) {
                (Some(md), _) => md
                    .layout
                    .paint(geom.rect, md.sx, md.sy, md.selection, md.colors, window, cx),
                (None, Some(term)) => paint_cells_with(
                    &term.base,
                    &term.rows,
                    term.cursor.filter(|_| laid.show_cursor),
                    geom.rect,
                    &m,
                    laid.cursor_style,
                    laid.cursor_color,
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
            if let Some(bars) = &geom.bars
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
        for d in &laid.dividers {
            window.paint_quad(fill(d.line, laid.divider_color));
        }
        self.root.update(cx, |root, cx| {
            for g in &laid.groups {
                paint_tab_bar(
                    &g.geom,
                    &root.app.theme,
                    &laid.tab_font,
                    root.tab_bar_hover == Some(g.geom.id),
                    window,
                    cx,
                );
            }
        });
        self.listen(m, bounds, window);
    }
}
