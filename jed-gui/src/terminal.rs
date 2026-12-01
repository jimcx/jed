//! The terminal area as a gpui `Element`: it fills its parent (the editor column's bottom, at a
//! fixed height the `Root` gives it), asks `App::terminal_frame` for the area's groups (each a tab
//! bar labelled with its `TERMINAL_KEYS` letter and a shell grid), and paints them as cells in the
//! editor font, then reports the geometry (`TerminalState`) back to the `Root` for the mouse. Its
//! top row is the border (drawn as a line, as the TUI's `borders`); the groups fill the rest.

use gpui::{
    App, Bounds, DispatchPhase, Element, ElementId, Entity, GlobalElementId, Hsla, InspectorElementId, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollEvent, Window, fill, relative,
};
use jed::gui::jtui::style::Style;
use jed::gui::{
    Button, CursorStyle, GroupBarViews, GroupContent, PointerKind, Rect, TabOp, TermRows, TerminalFrame, splash_items,
};

use crate::editor::{
    Metrics, cell_bounds, hsla, paint_cells_with, paint_tab_bar, paint_text, resolve_tab_bar, scroll_lines,
};
use crate::root::Root;

/// Where the last terminal-area paint laid the area, kept by the `Root` to turn pixels into cells.
#[derive(Clone)]
pub struct TerminalState {
    pub view: TerminalFrame,
    pub metrics: Metrics,
    /// The area's top left, in window pixels.
    pub origin: Point<Pixels>,
}

impl TerminalState {
    /// The area-local cell under `p` (negative above or left of the area).
    pub fn local_cell(&self, p: Point<Pixels>) -> (i32, i32) {
        let d = p - self.origin;
        (
            (d.x / self.metrics.advance).floor() as i32,
            (d.y / self.metrics.line_height).floor() as i32,
        )
    }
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

/// One group as `prepaint` resolved it for `paint`.
struct LaidGroup {
    editor: Bounds<Pixels>,
    /// The tab bar's operations with their styles resolved.
    bar: Vec<(TabOp, Style)>,
    /// The shell grid (the group always shows a shell while the area is drawn).
    shell: Option<TermRows>,
    /// The splash's pieces (a group with no shell).
    splash: Vec<(u16, u16, String, Style)>,
    /// The tab drop's shade over the editor.
    shade: Option<Bounds<Pixels>>,
    /// The group's scroll bar (gui-k2): shells have no marks column or sideways bar.
    bars: Option<GroupBarViews>,
}

/// What `prepaint` hands to `paint`.
pub struct LaidTerminal {
    metrics: Metrics,
    origin: Point<Pixels>,
    cols: u16,
    groups: Vec<LaidGroup>,
    dividers: Vec<Bounds<Pixels>>,
    divider_color: Hsla,
    shade_color: Hsla,
    cursor_color: Hsla,
    cursor_style: CursorStyle,
    /// The caret's blink's visible half (`cursor_blinking` off: always).
    show_cursor: bool,
    /// The theme's `editor` style: the background of a splash.
    editor: Style,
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
        let (font, font_size) = self
            .root
            .update(cx, |root, _| (root.editor_font(&system), root.app.settings.font_size));
        let metrics = Metrics::measure(window, font, font_size);
        let (cols, rows) = metrics.cells(bounds);
        let origin = bounds.origin;
        let (view, cursor_color, cursor_style, show_cursor, groups, dividers, divider_color, shade_color, editor) =
            self.root.update(cx, |root, _| {
                let mut layout = root.app.terminal_frame(
                    cols.min(usize::from(u16::MAX)) as u16,
                    rows.min(usize::from(u16::MAX)) as u16,
                );
                let theme = &root.app.theme;
                let editor = theme.neutral("editor");
                let cursor_color = theme
                    .neutral("editorCursor.foreground")
                    .fg
                    .or(editor.fg)
                    .map_or_else(Hsla::default, hsla);
                let divider = theme.neutral("editorGroup.border");
                let divider_color = divider.fg.or(divider.bg).map_or_else(Hsla::default, hsla);
                let shade = theme.neutral("editor.dropBackground");
                let shade_color = shade
                    .bg
                    .or(shade.fg)
                    .map_or_else(Hsla::default, |c| hsla(c).opacity(0.4));
                let cursor_style = root.app.settings.cursor_style;
                let mut groups = Vec::new();
                for g in &mut layout.groups {
                    let bar = resolve_tab_bar(&g.tab_bar.ops, theme);
                    let splash = if g.content == GroupContent::Splash {
                        splash_items(g.editor.width, g.editor.height)
                            .into_iter()
                            .map(|i| (i.x, i.y, i.text, editor.patch(theme.neutral(i.key))))
                            .collect()
                    } else {
                        Vec::new()
                    };
                    groups.push(LaidGroup {
                        editor: cell_bounds(origin, &metrics, g.editor),
                        bar,
                        shell: g.shell.clone(),
                        splash,
                        shade: g.shade.map(|r| cell_bounds(origin, &metrics, r)),
                        bars: g.bars.clone(),
                    });
                }
                let dividers = layout
                    .dividers
                    .iter()
                    .map(|d| cell_bounds(origin, &metrics, d.rect))
                    .collect();
                (
                    layout,
                    cursor_color,
                    cursor_style,
                    root.cursor_visible(),
                    groups,
                    dividers,
                    divider_color,
                    shade_color,
                    editor,
                )
            });
        self.root.update(cx, |root, _| {
            root.terminal = Some(TerminalState {
                view: view.clone(),
                metrics: metrics.clone(),
                origin,
            });
        });
        LaidTerminal {
            metrics,
            origin,
            cols: view.size.0,
            groups,
            dividers,
            divider_color,
            shade_color,
            cursor_color,
            cursor_style,
            show_cursor,
            editor,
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
            cell_bounds(laid.origin, &m, Rect::new(0, 0, laid.cols, 1)),
            laid.divider_color,
        ));
        for g in &laid.groups {
            match &g.shell {
                Some(term) => paint_cells_with(
                    &term.base,
                    &term.rows,
                    term.cursor.filter(|_| laid.show_cursor),
                    g.editor,
                    &m,
                    laid.cursor_style,
                    laid.cursor_color,
                    window,
                    cx,
                ),
                None => {
                    window.paint_quad(fill(g.editor, laid.editor.bg.map_or_else(Hsla::default, hsla)));
                    for (x, y, text, style) in &g.splash {
                        let at = (g.editor.origin.x, g.editor.origin.y + m.line_height * f32::from(*y));
                        paint_text(text, usize::from(*x), style, &laid.editor, at, &m, window, cx);
                    }
                }
            }
            if let Some(bars) = &g.bars
                && let Some(bar) = &bars.vertical
            {
                paint_cells_with(
                    &bar.base,
                    &bar.rows,
                    None,
                    cell_bounds(laid.origin, &m, bar.area),
                    &m,
                    laid.cursor_style,
                    laid.cursor_color,
                    window,
                    cx,
                );
            }
            paint_tab_bar(&g.bar, laid.origin, &m, window, cx);
            if let Some(shade) = g.shade {
                window.paint_quad(fill(shade, laid.shade_color));
            }
        }
        for d in &laid.dividers {
            window.paint_quad(fill(*d, laid.divider_color));
        }
        self.listen(m, bounds, window);
    }
}
