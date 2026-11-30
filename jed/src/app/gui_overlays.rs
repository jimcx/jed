//! The palette, the cheat sheet and the Keyboard Shortcuts view for jed-gui (gui-h4): their
//! neutral views in window cells (`overlay_rows`; the TUI's `ui::palette` / `cheatsheet` / `keys`
//! share the geometry) and the pointer on them. An open overlay takes every mouse event, as in
//! the TUI: `workspace_mouse` and `side_mouse` return at once, and the frontend sends what its
//! overlay elements are pressed on through `overlay_pointer`.

use ratatui::layout::Rect;

use super::App;
use super::mouse::{Drag, FieldTarget};
use crate::cheatsheet;
use crate::layout::ScrollTarget;
use crate::mouse_target::{DragPoint, MouseAction, MouseTarget};
use crate::overlay_rows::{self, CheatView, KeysPane, PaletteView};

use super::gui::SidePoint;

impl App {
    /// The palette, the cheat sheet or the Keyboard Shortcuts view is open: it takes the mouse.
    pub fn overlay_open(&self) -> bool {
        self.palette.is_some() || self.cheat_sheet.is_some() || self.keys.is_some()
    }

    /// The mouse is taken: by a prompt or an overlay.
    pub(super) fn mouse_taken(&self) -> bool {
        self.prompt.is_some() || self.overlay_open()
    }

    /// The open palette laid out in `area` (window cells), its list fitted.
    pub fn palette_view(&mut self, area: Rect) -> Option<PaletteView> {
        let p = self.palette.as_mut()?;
        Some(overlay_rows::palette_view(p, area))
    }

    /// The open cheat sheet laid out in `area`, its scroll fitted; `None` when it's too small.
    pub fn cheat_sheet_view(&mut self, area: Rect) -> Option<CheatView> {
        let context = self.cheat_sheet.as_ref()?.context;
        if area.width < 12 || area.height < 4 {
            return None;
        }
        let sections = cheatsheet::sections(&self.keymap, context);
        let cols = cheatsheet::layout(&sections, (area.width - 5) as usize);
        let (rect, rows) = overlay_rows::cheat_rect(area, &cols);
        let (inner, track) = overlay_rows::bordered_track(rect);
        let sheet = self.cheat_sheet.as_mut()?;
        sheet.fit(inner.height as usize, rows);
        Some(CheatView {
            rect,
            columns: overlay_rows::cheat_columns(&cols, sheet.top, inner.height as usize),
            track,
        })
    }

    /// The open Keyboard Shortcuts view laid out over `area`, its scroll fitted; `None` when
    /// it's too small.
    pub fn keys_pane(&mut self, area: Rect) -> Option<KeysPane> {
        if area.width < 12 || area.height < 4 {
            return None;
        }
        Some(overlay_rows::keys_pane(self.keys.as_mut()?, area))
    }

    /// A pointer drag that began on an overlay (its input's selection, a bar's thumb) is in
    /// progress: the frontend sends the moves and the release to `overlay_pointer`.
    pub fn overlay_dragging(&self) -> bool {
        matches!(
            self.drag,
            Some(
                Drag::Field(FieldTarget::Palette)
                    | Drag::ScrollBar {
                        target: ScrollTarget::CheatSheet | ScrollTarget::Keys,
                        ..
                    }
            )
        )
    }

    /// Forget a drag that began on an overlay: its release went unseen (outside the window).
    pub fn overlay_drag_cancel(&mut self) {
        if self.overlay_dragging() {
            self.drag = None;
        }
    }

    /// The overlay that is open as a target over `part`'s kind (the part `Inside`): what a drag's
    /// moves and release are sent as.
    pub fn overlay_drag_target(&self) -> Option<MouseTarget> {
        use crate::mouse_target::{OverlayPart, PalettePart};
        if self.palette.is_some() {
            Some(MouseTarget::Palette(PalettePart::Inside))
        } else if self.cheat_sheet.is_some() {
            Some(MouseTarget::CheatSheet(OverlayPart::Inside))
        } else if self.keys.is_some() {
            Some(MouseTarget::Keys(OverlayPart::Inside))
        } else {
            None
        }
    }

    /// A pointer event over `target` (a `Palette`, `CheatSheet` or `Keys` one); `at` carries a
    /// drag's field offset or the scroll bar's pointer and length. A drag in progress takes its
    /// moves and release; everything else goes to `mouse_on`. Nothing while a prompt is up.
    pub fn overlay_pointer(&mut self, target: MouseTarget, at: SidePoint, action: MouseAction) {
        use crossterm::event::{MouseButton, MouseEventKind};
        if self.prompt.is_some() {
            return;
        }
        if action.kind != MouseEventKind::Moved {
            self.needs_redraw = true;
        }
        self.note_input();
        self.input_turn(|app| {
            let point = match app.drag {
                Some(Drag::ScrollBar { .. }) => DragPoint::ScrollBar {
                    along: at.bar_along,
                    len: at.bar_len,
                },
                Some(Drag::Field(_)) => DragPoint::Field(at.field),
                _ => DragPoint::None,
            };
            match action.kind {
                MouseEventKind::Drag(MouseButton::Left) if app.overlay_dragging() => {
                    app.drag_move(&target, point, action)
                }
                MouseEventKind::Up(MouseButton::Left) if app.overlay_dragging() => app.drag_end(&target, point, action),
                _ => app.mouse_on(target, action),
            }
        });
    }
}
