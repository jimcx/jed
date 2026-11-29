//! The keyboard shortcuts view (`app.keys`, model in `crate::keys`): opening and closing it, its
//! search and selection while it's open, record-keys mode, Enter's `keybindings.toml` stub, and
//! its mouse events.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind};

use super::config::ConfigEvent;
use super::mouse::WHEEL_LINES;
use super::{App, AppEvent};
use crate::config::keymap::KeyCombo;
use crate::keys::KeysView;
use crate::mouse_target::{MouseAction, MouseTarget, OverlayPart};
use crate::terminal::Pointer;

impl App {
    /// "Preferences: Keyboard Shortcuts": opens the view, or closes it.
    pub(super) fn toggle_keyboard_shortcuts(&mut self) {
        if self.keys.take().is_none() {
            self.keys = Some(KeysView::new(&self.keymap));
        }
    }

    /// A key while it's open: Esc closes it (or cancels recording), Alt+K records the next combo,
    /// a typed character edits the search, Backspace deletes, Enter writes the selected row's
    /// `keybindings.toml` stub, the arrows / pages / Home / End move the selection, anything else
    /// is swallowed.
    pub(super) fn keyboard_shortcuts_key(&mut self, key: KeyEvent) {
        let Some(view) = &mut self.keys else { return };
        // Esc cancels recording first; only otherwise does it close the view.
        if key.code == KeyCode::Esc && key.modifiers.is_empty() {
            if view.record {
                view.record = false;
            } else {
                self.keys = None;
            }
            return;
        }
        // Alt+K toggles recording (VS Code's record-keys chord).
        if key.modifiers == KeyModifiers::ALT && key.code == KeyCode::Char('k') {
            view.record = !view.record;
            return;
        }
        if view.record {
            // A lone modifier (kitty-protocol terminals report Shift/Ctrl as KeyCode::Modifier)
            // isn't a combo; keep recording. The navigation keys still move the selection;
            // anything else is the combo recorded.
            if matches!(key.code, KeyCode::Modifier(_)) {
                return;
            }
            match key.code {
                KeyCode::Up => view.move_selection(-1),
                KeyCode::Down => view.move_selection(1),
                KeyCode::PageUp => view.page(-1),
                KeyCode::PageDown => view.page(1),
                KeyCode::Home => view.select(0),
                KeyCode::End => view.select(usize::MAX),
                _ => {
                    let combo = KeyCombo::from_event(&key);
                    view.query = combo.label();
                    view.refilter();
                    view.record = false;
                }
            }
            return;
        }
        if key.code == KeyCode::Enter && key.modifiers.is_empty() {
            self.open_keybinding_stub();
            return;
        }
        // Ctrl / Alt / Cmd chords are swallowed: they are bindings, not search text.
        if !(key.modifiers - KeyModifiers::SHIFT).is_empty() {
            return;
        }
        match key.code {
            KeyCode::Char(c) => {
                view.query.push(c);
                view.refilter();
            }
            KeyCode::Backspace => {
                if view.query.pop().is_some() {
                    view.refilter();
                }
            }
            KeyCode::Up => view.move_selection(-1),
            KeyCode::Down => view.move_selection(1),
            KeyCode::PageUp => view.page(-1),
            KeyCode::PageDown => view.page(1),
            KeyCode::Home => view.select(0),
            KeyCode::End => view.select(usize::MAX),
            _ => {}
        }
    }

    /// Enter on a row: appends a `[[binding]]` stub for its command to `keybindings.toml`
    /// (created from the template if it isn't there) and opens it, closing the view (VS Code
    /// switches to the file). The stub writes the row's binding first, then the command's other
    /// keys, so changing one key doesn't drop the rest.
    pub(super) fn open_keybinding_stub(&mut self) {
        let Some(row) = self.keys.as_ref().and_then(|v| v.selected_row()).cloned() else {
            return;
        };
        let context = crate::config::keymap::Context::from_title(&row.context);
        let bindings = crate::config::keymap::stub_bindings(&self.keymap, row.command, &row.spec, context);
        let path = self.config_dir.join(crate::config::keymap::FILE_NAME);
        let tx = self.tx.clone();
        self.keys = None;
        tokio::task::spawn_blocking(move || {
            let result = crate::config::keymap::create_if_missing(&path).and_then(|path| {
                crate::config::keymap::append_stub(&path, &bindings)?;
                Ok(path)
            });
            let _ = tx.send(AppEvent::Config(ConfigEvent::KeybindingsReady(result)));
        });
    }

    /// A mouse event while it's open: the wheel scrolls it, its bar drags, a press on a row
    /// selects it (a double-click does what Enter does), a press outside it closes it (and does
    /// nothing else). Its drags go through `drag_move` / `drag_end`.
    pub(super) fn keyboard_shortcuts_mouse(&mut self, part: &OverlayPart, a: &MouseAction) {
        self.pointer = Pointer::Default;
        if *part == OverlayPart::Undrawn {
            // Nothing drawn yet: every press is outside it.
            if matches!(a.kind, MouseEventKind::Down(_)) {
                self.keys = None;
            }
            return;
        }
        match a.kind {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let delta = if a.kind == MouseEventKind::ScrollUp {
                    -WHEEL_LINES
                } else {
                    WHEEL_LINES
                };
                if let Some(view) = &mut self.keys {
                    view.scroll_by(delta);
                }
            }
            MouseEventKind::Down(_) if *part == OverlayPart::Outside => self.keys = None,
            MouseEventKind::Down(MouseButton::Left) if let OverlayPart::Bar(bar) = part => self.scrollbar_click(bar),
            MouseEventKind::Down(MouseButton::Left) if let OverlayPart::Row(index) = part => {
                let count = self.clicks.click(std::time::Instant::now(), a.at.0, a.at.1);
                let mut activate = false;
                if let Some(view) = &mut self.keys
                    && *index < view.rows.len()
                {
                    view.select(*index);
                    activate = count == 2;
                }
                // A double-click is Enter on the row: the `keybindings.toml` stub.
                if activate {
                    self.open_keybinding_stub();
                }
            }
            MouseEventKind::Up(MouseButton::Left) => self.drag = None,
            _ => {}
        }
        let over = match part {
            OverlayPart::Bar(b) => MouseTarget::ScrollBar(*b),
            _ => MouseTarget::Nothing,
        };
        self.scrollbar_hover(&over);
    }
}
