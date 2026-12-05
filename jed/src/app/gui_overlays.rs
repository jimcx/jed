//! The palette, the cheat sheet and the Keyboard Shortcuts view for jed-gui (gui-h4): their
//! content (`overlay_rows`: rows, pieces, the selected row, the fields and the scroll) for a
//! frontend that lays the boxes out itself, and the pointer on them. An open overlay takes every
//! mouse event, as in the TUI: `workspace_mouse` and `side_mouse` return at once, and the
//! frontend sends what its overlay elements are pressed on through `overlay_pointer`.

use super::App;
use super::mouse::{Drag, FieldTarget, ListSurface};
use crate::cheatsheet;
use crate::layout::ScrollTarget;
use crate::mouse_target::{Button, DragPoint, MouseAction, MouseTarget, PointerKind};
use crate::overlay_rows::{self, CheatView, KeysPane, PaletteView};

use super::gui::SidePoint;

impl App {
    /// The palette, the cheat sheet or the Keyboard Shortcuts view is open: it takes the mouse.
    pub fn overlay_open(&self) -> bool {
        self.palette.is_some() || self.cheat_sheet.is_some() || self.keys.is_some()
    }

    /// The mouse is taken: by a prompt or an overlay.
    pub fn mouse_taken(&self) -> bool {
        self.prompt.is_some() || self.overlay_open()
    }

    /// The open palette's content with room for `max_rows` list rows, its list fitted.
    pub fn palette_view(&mut self, max_rows: u16) -> Option<PaletteView> {
        let frac = self.list_frac(ListSurface::Palette);
        let p = self.palette.as_mut()?;
        let frac = if frac > 0.0 && p.rows.len() > usize::from(max_rows) {
            frac
        } else {
            0.0
        };
        Some(overlay_rows::palette_view(p, max_rows, frac))
    }

    /// The open cheat sheet's content in at most `max_columns` columns with room for
    /// `visible_rows` lines, its scroll fitted. The frontend picks the column count its pixel
    /// width holds.
    pub fn cheat_sheet_view(&mut self, max_columns: usize, visible_rows: usize) -> Option<CheatView> {
        let context = self.cheat_sheet.as_ref()?.context;
        let sections = cheatsheet::sections(&self.keymap, context);
        let cols = cheatsheet::flow(&sections, max_columns.max(1));
        let rows = cols.iter().map(|c| c.lines.len()).max().unwrap_or(0);
        let sheet = self.cheat_sheet.as_mut()?;
        sheet.fit(visible_rows, rows);
        let top = sheet.top;
        // A pixel wheel's partly scrolled first line: one more line below it.
        let frac = self.list_frac(ListSurface::CheatSheet);
        Some(CheatView {
            title: overlay_rows::CHEAT_TITLE,
            frac,
            columns: overlay_rows::cheat_columns(&cols, top, visible_rows + usize::from(frac > 0.0)),
        })
    }

    /// The open Keyboard Shortcuts view's content with room for `visible_rows` rows, fitted.
    pub fn keys_pane(&mut self, visible_rows: usize) -> Option<KeysPane> {
        let frac = self.list_frac(ListSurface::Keys);
        Some(overlay_rows::keys_pane(self.keys.as_mut()?, visible_rows, frac))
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
        if self.prompt.is_some() {
            return;
        }
        if !action.is_move() {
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
                PointerKind::Move {
                    button: Some(Button::Left),
                } if app.overlay_dragging() => app.drag_move(&target, point, action),
                PointerKind::Up(Button::Left) if app.overlay_dragging() => app.drag_end(&target, point, action),
                _ => app.mouse_on(target, action),
            }
        });
    }
}
