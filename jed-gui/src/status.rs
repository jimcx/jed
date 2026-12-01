//! The status bar as a gpui `Element`: it fills the window's bottom row, asks `App::status_view`
//! for the bar's neutral rows (`status_rows`, the same model the TUI paints) and paints them as
//! cells in the editor font, then reports the geometry (`StatusState`) back to the `Root` for the
//! mouse. A press on one of its items resolves to the shared `MouseTarget::Status*` handlers.

use gpui::{
    App, Bounds, DispatchPhase, Element, ElementId, Entity, GlobalElementId, Hsla, InspectorElementId, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, Window, relative,
};
use jed::gui::{Button, CursorStyle, PointerKind, StatusView};

use crate::editor::{Metrics, hsla, paint_cells_with};
use crate::root::Root;

/// Where the last status paint laid the bar, kept by the `Root` to turn pixels into cells.
#[derive(Clone)]
pub struct StatusState {
    pub view: StatusView,
    pub metrics: Metrics,
    /// The bar's top left, in window pixels.
    pub origin: Point<Pixels>,
}

impl StatusState {
    /// The bar-local cell under `p` (negative above or left of the bar).
    pub fn local_cell(&self, p: Point<Pixels>) -> (i32, i32) {
        let d = p - self.origin;
        (
            (d.x / self.metrics.advance).floor() as i32,
            (d.y / self.metrics.line_height).floor() as i32,
        )
    }
}

/// The status bar's element.
pub struct StatusElement {
    root: Entity<Root>,
}

impl StatusElement {
    pub fn new(root: Entity<Root>) -> Self {
        Self { root }
    }

    /// The pointer over the bar: presses and moves inside the bounds.
    fn listen(&self, whole: Bounds<Pixels>, window: &mut Window) {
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
                r.status_event(kind, ev.click_count as u8, ev.position, ev.modifiers, window, cx)
            });
        });
        let root = self.root.clone();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || ev.pressed_button.is_some() || !whole.contains(&ev.position) {
                return;
            }
            root.update(cx, |r, cx| {
                r.status_event(
                    PointerKind::Move { button: None },
                    0,
                    ev.position,
                    ev.modifiers,
                    window,
                    cx,
                )
            });
        });
    }
}

/// What `prepaint` hands to `paint`.
pub struct LaidStatus {
    metrics: Metrics,
    view: Option<StatusView>,
    cursor_color: Hsla,
    cursor_style: CursorStyle,
}

impl Element for StatusElement {
    type RequestLayoutState = ();
    type PrepaintState = LaidStatus;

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
    ) -> LaidStatus {
        let system = window.text_system().clone();
        let (font, font_size) = self
            .root
            .update(cx, |root, _| (root.editor_font(&system), root.app.settings.font_size));
        let metrics = Metrics::measure(window, font, font_size);
        let (cols, _) = metrics.cells(bounds);
        let origin = bounds.origin;
        let (cursor_color, cursor_style, view) = self.root.update(cx, |root, _| {
            let editor = root.app.theme.neutral("editor");
            let cursor_color = root
                .app
                .theme
                .neutral("editorCursor.foreground")
                .fg
                .or(editor.fg)
                .map_or_else(Hsla::default, hsla);
            let cols = cols.min(usize::from(u16::MAX)) as u16;
            (cursor_color, root.app.settings.cursor_style, root.app.status_view(cols))
        });
        self.root.update(cx, |root, _| {
            root.status = Some(StatusState {
                view: view.clone(),
                metrics: metrics.clone(),
                origin,
            });
        });
        LaidStatus {
            metrics,
            view: Some(view),
            cursor_color,
            cursor_style,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        laid: &mut LaidStatus,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(view) = &laid.view {
            paint_cells_with(
                &view.base,
                &view.rows,
                None,
                bounds,
                &laid.metrics,
                laid.cursor_style,
                laid.cursor_color,
                window,
                cx,
            );
        }
        self.listen(bounds, window);
    }
}
