//! The bottom panel as a gpui `Element`: it fills its parent (the editor column's bottom, at a
//! fixed height the `Root` gives it), asks `App::panel_view` for the panel's neutral rows (the
//! tab strip, the Problems / Locations list, or a task tab's frame, whose terminal is its own
//! `TermRows`) and paints them as cells in the editor font, then reports the geometry
//! (`PanelState`) back to the `Root` for the mouse. The panel is monospace (it holds a terminal
//! grid), unlike the side panel.

use gpui::{
    App, Bounds, DispatchPhase, Element, ElementId, Entity, GlobalElementId, Hsla, InspectorElementId, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollEvent, Window, relative,
};
use jed::gui::{Button, CellRect, CursorStyle, PanelView, PointerKind};

use crate::editor::{CellShift, Metrics, cell_bounds, hsla, paint_cells_shifted, paint_cells_with, scroll_lines};
use crate::root::Root;

/// Where the last panel paint laid the panel, kept by the `Root` to turn pixels into cells.
#[derive(Clone)]
pub struct PanelState {
    pub view: PanelView,
    pub metrics: Metrics,
    /// The panel's top left, in window pixels.
    pub origin: Point<Pixels>,
    /// The panel's top left, in window cells.
    pub origin_cell: (i32, i32),
    /// The window's rows (the panel's bottom edge, a border drag's `terminal_top`).
    pub bottom: u16,
}

impl PanelState {
    /// The panel-local cell under `p` (negative above or left of the panel). Over a task
    /// terminal scrolled back by a fraction of a row, the row is the one drawn there.
    pub fn local_cell(&self, p: Point<Pixels>) -> (i32, i32) {
        let d = p - self.origin;
        let (x, mut y) = (d.x / self.metrics.advance, d.y / self.metrics.line_height);
        if let Some(term) = self.view.term.as_ref().filter(|t| t.top_frac > 0.)
            && y >= f32::from(term.area.y)
            && y < f32::from(term.area.y + term.area.height)
        {
            y += term.top_frac;
        }
        // The same over a list a pixel wheel has partly scrolled (the area and one row more).
        if let Some(list) = self.view.list_shift.as_ref()
            && y >= f32::from(list.area.y)
            && y < f32::from(list.area.y + list.area.height)
        {
            y += list.frac;
        }
        (x.floor() as i32, y.floor() as i32)
    }
}

/// The panel's element.
pub struct PanelElement {
    root: Entity<Root>,
}

impl PanelElement {
    pub fn new(root: Entity<Root>) -> Self {
        Self { root }
    }

    /// The pointer over the panel: presses and the wheel inside the bounds, a move for the scroll
    /// bar's hover. A drag's moves and release arrive through the editor element's `Root::pointer`.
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
                r.panel_event(kind, ev.click_count as u8, ev.position, ev.modifiers, window, cx)
            });
        });
        let root = self.root.clone();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || ev.pressed_button.is_some() || !whole.contains(&ev.position) {
                return;
            }
            root.update(cx, |r, cx| {
                r.panel_event(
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
                r.panel_wheel(dx, dy, ev.position, cx)
            });
        });
    }
}

/// What `prepaint` hands to `paint`.
pub struct LaidPanel {
    metrics: Metrics,
    origin: Point<Pixels>,
    /// The panel's rows (the frame), and a task tab's terminal.
    view: Option<PanelView>,
    cursor_color: Hsla,
    cursor_style: CursorStyle,
    /// The caret's blink's visible half (`cursor_blinking` off: always).
    show_cursor: bool,
}

impl Element for PanelElement {
    type RequestLayoutState = ();
    type PrepaintState = LaidPanel;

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
    ) -> LaidPanel {
        let system = window.text_system().clone();
        let (font, font_size) = self
            .root
            .update(cx, |root, _| (root.editor_font(&system), root.app.settings.font_size));
        let metrics = Metrics::measure(window, font, font_size);
        let (cols, rows) = metrics.cells(bounds);
        let origin = bounds.origin;
        let (cursor_color, cursor_style, show_cursor, view) = self.root.update(cx, |root, _| {
            let editor = root.app.theme.neutral("editor");
            let cursor_color = root
                .app
                .theme
                .neutral("editorCursor.foreground")
                .fg
                .or(editor.fg)
                .map_or_else(Hsla::default, hsla);
            let area = CellRect::new(
                0,
                0,
                cols.min(usize::from(u16::MAX)) as u16,
                rows.min(usize::from(u16::MAX)) as u16,
            );
            let view = root.app.panel_view(area);
            (
                cursor_color,
                root.app.settings.cursor_style,
                root.cursor_visible(),
                view.clone(),
            )
        });
        let origin_cell = (
            (origin.x / metrics.advance).floor() as i32,
            (origin.y / metrics.line_height).floor() as i32,
        );
        self.root.update(cx, |root, _| {
            root.panel = view.as_ref().map(|view| PanelState {
                view: view.clone(),
                metrics: metrics.clone(),
                origin,
                origin_cell,
                bottom: (origin_cell.1 + rows as i32).max(0) as u16,
            });
        });
        LaidPanel {
            metrics,
            origin,
            view,
            cursor_color,
            cursor_style,
            show_cursor,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        laid: &mut LaidPanel,
        window: &mut Window,
        cx: &mut App,
    ) {
        let m = laid.metrics.clone();
        if let Some(view) = &laid.view {
            paint_cells_with(
                &view.base,
                &view.rows,
                None,
                bounds,
                &m,
                laid.cursor_style,
                laid.cursor_color,
                window,
                cx,
            );
            if let Some(list) = &view.list_shift {
                paint_cells_shifted(
                    &list.base,
                    &list.rows,
                    None,
                    cell_bounds(laid.origin, &m, list.area),
                    &m,
                    laid.cursor_style,
                    laid.cursor_color,
                    CellShift {
                        frac: list.frac,
                        ..CellShift::default()
                    },
                    window,
                    cx,
                );
            }
            if let Some(term) = &view.term {
                let area = cell_bounds(laid.origin, &m, term.area);
                paint_cells_shifted(
                    &term.base,
                    &term.rows,
                    term.cursor.filter(|_| laid.show_cursor),
                    area,
                    &m,
                    laid.cursor_style,
                    laid.cursor_color,
                    CellShift {
                        frac: term.top_frac,
                        ..CellShift::default()
                    },
                    window,
                    cx,
                );
            }
        }
        self.listen(m, bounds, window);
    }
}
