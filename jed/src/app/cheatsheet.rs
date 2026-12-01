//! The keyboard cheat sheet overlay (`app.cheat_sheet`, model in `crate::cheatsheet`): opening
//! and closing it, and while it's open every key and mouse event (only a prompt comes first).

use crossterm::event::{KeyCode, KeyEvent};

use super::App;
use super::mouse::ScrollKey;
use crate::cheatsheet::CheatSheet;
use crate::command::Command;
use crate::mouse_target::{Button, MouseAction, MouseTarget, OverlayPart, PointerKind};
use crate::scrollbar::Scrollable;
use crate::terminal::Pointer;

impl App {
    /// "Help: Keyboard Cheat Sheet": opens it over the editor area with the current context's
    /// keys first, or closes it.
    pub(super) fn toggle_cheat_sheet(&mut self) {
        if self.cheat_sheet.take().is_none() {
            self.cheat_sheet = Some(CheatSheet::new(self.context()));
        }
    }

    /// A key while it's open: Esc or its own key closes it, the arrows / pages / Home / End
    /// scroll it, anything else is swallowed.
    pub(super) fn cheat_sheet_key(&mut self, key: KeyEvent) {
        let context = self.context();
        let Some(sheet) = &mut self.cheat_sheet else { return };
        if (key.code == KeyCode::Esc && key.modifiers.is_empty())
            || self.keymap.lookup(&key, context) == Some(Command::CheatSheet)
        {
            self.cheat_sheet = None;
            return;
        }
        if !key.modifiers.is_empty() {
            return;
        }
        let page = sheet.height.max(1) as isize;
        match key.code {
            KeyCode::Up => sheet.scroll_by(-1),
            KeyCode::Down => sheet.scroll_by(1),
            KeyCode::PageUp => sheet.scroll_by(-page),
            KeyCode::PageDown => sheet.scroll_by(page),
            KeyCode::Home => sheet.set_top(0),
            KeyCode::End => sheet.set_top(usize::MAX),
            _ => {}
        }
    }

    /// A mouse event while it's open: the wheel scrolls it, its bar drags, a press outside
    /// closes it (and does nothing else). Its drags go through `drag_move` / `drag_end`.
    pub(super) fn cheat_sheet_mouse(&mut self, part: &OverlayPart, a: &MouseAction) {
        self.pointer = Pointer::Default;
        if *part == OverlayPart::Undrawn {
            return;
        }
        match a.kind {
            PointerKind::Wheel { y, .. } if y != 0.0 => {
                let delta = self.wheel_frac.take(ScrollKey::CheatSheet, 0.0, y).1;
                if let Some(sheet) = &mut self.cheat_sheet {
                    sheet.scroll_by(delta);
                }
            }
            PointerKind::Down(_) if *part == OverlayPart::Outside => self.cheat_sheet = None,
            PointerKind::Down(Button::Left) if let OverlayPart::Bar(bar) = part => self.scrollbar_click(bar),
            PointerKind::Up(Button::Left) => self.drag = None,
            _ => {}
        }
        let over = match part {
            OverlayPart::Bar(b) => MouseTarget::ScrollBar(*b),
            _ => MouseTarget::Nothing,
        };
        self.scrollbar_hover(&over);
    }
}
