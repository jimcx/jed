//! The window's root view: it owns jed's `App` and turns gpui's events into `App` calls. A
//! foreground task waits for the app's background results and timers (`EventSource::wait`) and
//! runs a turn for each; keys, the pointer and the input method run one right where they arrive.
//! A turn is `before_frame`, a `notify` when something asked for a redraw, then `end_turn`; the
//! editor element calls `after_frame` once it has painted.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AsyncApp, Bounds, Context, FocusHandle, Focusable, Font, Hsla, IntoElement, KeyDownEvent, Modifiers, Pixels, Point,
    Render, Task, TextSystem, WeakEntity, Window, div, point, prelude::*, px,
};
use jed::gui::crossterm::event::{Event, MouseButton, MouseEventKind};
use jed::gui::pos::ByteIdx;
use jed::gui::{
    App, EventSource, GroupId, MouseAction, MouseTarget, Pointer as MousePointer, Rect, ScrollTarget, SearchInput,
    SearchPart, SearchPoint, SideHit, SidePoint, TerminalFrame,
};
use tokio::sync::Notify;

use crate::dialog;
use crate::editor::{EditorElement, Frame, Metrics};
use crate::field::{FieldKey, Fields};
use crate::menu;
use crate::overlay;
use crate::panel::{PanelElement, PanelState};
use crate::side::{self, SideState};
use crate::status::{StatusElement, StatusState};
use crate::terminal::{TerminalElement, TerminalState};
use crate::{font, keys};

/// What the pointer did over the editor (always with the left button).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointer {
    /// Pressed.
    Down,
    /// Moved with the button held.
    Drag,
    /// Moved with no button.
    Moved,
    Up,
    /// The right button pressed: the context menu, at the pixel.
    Right,
    /// The middle button pressed (closes a tab).
    Middle,
}

/// Text an input method has marked (composing): its range in the active buffer and the buffer
/// revision it was set at, so an edit from elsewhere drops it.
pub struct Marked {
    pub range: (ByteIdx, ByteIdx),
    pub revision: u64,
}

pub struct Root {
    pub app: App,
    pub focus: FocusHandle,
    /// What the editor element drew last.
    pub frame: Option<Frame>,
    pub marked: Option<Marked>,
    /// What the side panel showed last (`None` while hidden), for its drags.
    pub side: Option<SideState>,
    /// What the bottom panel showed last (`None` while hidden), for its mouse.
    pub panel: Option<PanelState>,
    /// What the terminal area showed last (`None` while hidden), for its mouse.
    pub terminal: Option<TerminalState>,
    /// What the status bar showed last, for its mouse.
    pub status: Option<StatusState>,
    /// The terminal area's top row in the editor column's cells (its bottom band's start).
    terminal_y: u16,
    /// The strip the hidden terminal area would take (its own cells), for a shell drag.
    terminal_strip: Option<Rect>,
    /// A drag that started in the bottom panel is in progress (its moves and release belong to it).
    pub(crate) panel_drag: bool,
    /// Where the side panel's input fields painted their text (cleared as each frame starts).
    pub fields: Fields,
    /// The Search input a press began a drag in: its moves map to offsets in that field.
    pub(crate) field_drag: Option<SearchInput>,
    /// A press in the name prompt's field is held: the pointer extends its selection.
    pub(crate) dialog_drag: bool,
    /// The scroll bar track of the open cheat sheet / Keyboard Shortcuts view (a drag of its
    /// thumb is resolved against it).
    pub(crate) overlay_bar: Option<side::BarGeom>,
    /// Where the open context menu was asked for, in window pixels (`None`: place it from its
    /// cell, as a key-opened one is).
    pub menu_at: Option<Point<Pixels>>,
    /// How many turns have run (tests count them: a move that changes nothing runs none).
    #[cfg(test)]
    pub(crate) turns: u32,
    /// Wakes the loop task to rebuild its deadline: input changed the app's timers.
    poke: Arc<Notify>,
    /// Wheel movement not yet worth a whole notch.
    pub(crate) wheel_residue: f32,
    shut_down: bool,
    /// Each group's Markdown preview as last typeset (gui-i4), the sideways scroll of its wide
    /// tables, and the group a selection drag of one is in.
    pub(crate) md: HashMap<GroupId, Rc<crate::markdown::MdLayout>>,
    pub(crate) md_x: HashMap<GroupId, Pixels>,
    md_drag: Option<GroupId>,
    /// fontconfig's `monospace` family, found at start-up (`font::system_monospace`).
    pub system_mono: Option<String>,
    /// The `font_family` setting last resolved and the editor font it gave.
    font: Option<(String, Font)>,
    /// The window title `App::take_title` gave this turn, set on the window by the next frame.
    pub(crate) pending_title: Option<String>,
    /// Whether the caret is in the visible half of its blink (always visible without
    /// `cursor_blinking`; input shows it again).
    pub(crate) blink: bool,
    /// The mouse pointer's shape over the last surface the pointer moved on, applied to the
    /// window while painting.
    pub(crate) pointer: MousePointer,
    /// How many titles the frames have set and the last one (tests: a title change sets the
    /// window's once).
    #[cfg(test)]
    pub(crate) titles_set: u32,
    #[cfg(test)]
    pub(crate) last_title: Option<String>,
    _loop: Option<Task<()>>,
    /// Toggles `blink` while `cursor_blinking` (the real app only: tests tick by hand).
    _blink: Option<Task<()>>,
}

impl Root {
    /// Wraps `app` (started: `App::begin`). With `events` (its detached results, `None` in tests, which
    /// run turns by hand) a task waits for results and timers.
    pub fn new(app: App, events: Option<EventSource>, cx: &mut Context<Self>) -> Self {
        let poke = Arc::new(Notify::new());
        let real = events.is_some();
        let task = events.map(|events| {
            cx.spawn({
                let poke = poke.clone();
                async move |this, cx| run_loop(this, cx, events, poke).await
            })
        });
        // Tests drive `blink_tick` themselves: their window never redraws on its own.
        let blink = real.then(|| cx.spawn(async move |this, cx| blink_loop(this, cx).await));
        Root {
            app,
            focus: cx.focus_handle(),
            frame: None,
            marked: None,
            side: None,
            panel: None,
            terminal: None,
            status: None,
            terminal_y: 0,
            terminal_strip: None,
            panel_drag: false,
            fields: Fields::default(),
            field_drag: None,
            dialog_drag: false,
            overlay_bar: None,
            menu_at: None,
            #[cfg(test)]
            turns: 0,
            poke,
            wheel_residue: 0.,
            shut_down: false,
            md: HashMap::new(),
            md_x: HashMap::new(),
            md_drag: None,
            system_mono: None,
            font: None,
            pending_title: None,
            blink: true,
            pointer: MousePointer::Default,
            #[cfg(test)]
            titles_set: 0,
            #[cfg(test)]
            last_title: None,
            _loop: task,
            _blink: blink,
        }
    }

    /// The editor font the `font_family` setting means (`font::pick`), resolved again only when
    /// the setting changes; a missing or proportional font is reported once per resolve.
    pub fn editor_font(&mut self, system: &TextSystem) -> Font {
        let requested = &self.app.settings.font_family;
        if let Some((setting, font)) = &self.font
            && setting == requested
        {
            return font.clone();
        }
        let requested = requested.clone();
        let pick = font::pick(&requested, &system.all_font_names(), self.system_mono.as_deref());
        let chosen = font::editor_font(&pick.family);
        if let Some(text) = font::warning(&requested, &pick, font::fixed_width(system, &chosen)) {
            self.app.warn(text);
        }
        self.font = Some((requested, chosen.clone()));
        chosen
    }

    /// The steps after the app took something in: sync, ask for a frame when one is wanted, wake
    /// the loop to re-arm its timers, quit when a command asked to.
    pub fn turn(&mut self, cx: &mut Context<Self>) {
        #[cfg(test)]
        {
            self.turns += 1;
        }
        self.app.before_frame();
        if let Some(title) = self.app.take_title() {
            self.pending_title = Some(title);
            cx.notify();
        }
        if self.app.take_redraw() {
            cx.notify();
        }
        self.app.end_turn();
        self.poke.notify_one();
        if self.app.should_quit() {
            self.quit(cx);
        }
    }

    /// Shuts the app down (language servers, terminals) and ends the program. Blocks the UI
    /// thread until the shutdown is done: the window is going away anyway.
    fn quit(&mut self, cx: &mut Context<Self>) {
        self.shutdown();
        cx.quit();
    }

    /// A key, the pointer or typed text: the caret shows again at once (a background result
    /// doesn't: the blink goes on through it).
    pub(crate) fn note_input(&mut self) {
        self.blink = true;
    }

    /// Whether the caret is drawn this frame: always without `cursor_blinking`, else in the
    /// visible half of the blink (`blink_tick` toggles it).
    pub fn cursor_visible(&self) -> bool {
        !self.app.settings.cursor_blinking || self.blink
    }

    /// The blink task's step: hides or shows the caret, and asks for the frame that paints it. A
    /// steady caret without `cursor_blinking`.
    pub(crate) fn blink_tick(&mut self, cx: &mut Context<Self>) {
        if !self.app.settings.cursor_blinking {
            self.blink = true;
            return;
        }
        self.blink = !self.blink;
        cx.notify();
    }

    /// Remembers the pointer's shape over `target`, asking for a frame when it changed (the
    /// editor element applies it to the window while painting).
    fn set_pointer(&mut self, target: &MouseTarget, cx: &mut Context<Self>) {
        let pointer = self.app.pointer_for(target);
        self.set_pointer_shape(pointer, cx);
    }

    /// `set_pointer`, with the shape given (a text field's drag has no `MouseTarget`).
    pub(crate) fn set_pointer_shape(&mut self, pointer: MousePointer, cx: &mut Context<Self>) {
        // Every pointer event is input: the caret shows again.
        self.blink = true;
        if pointer != self.pointer {
            self.pointer = pointer;
            cx.notify();
        }
    }

    /// `App::shutdown`, once.
    pub fn shutdown(&mut self) {
        if !std::mem::replace(&mut self.shut_down, true) {
            tokio::runtime::Handle::current().block_on(self.app.shutdown());
        }
    }

    /// A key that isn't typing: through jed's keymap like a terminal's key. Typing is left to
    /// gpui, which gives it to the input method's handler (`input.rs`).
    fn key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.note_input();
        let mac = cfg!(target_os = "macos");
        if keys::types_text(&ev.keystroke, mac, |key| self.app.binds(key)) {
            return;
        }
        if let Some(key) = keys::key_event(&ev.keystroke) {
            self.app.handle_event(Event::Key(key));
            self.turn(cx);
            cx.stop_propagation();
        }
    }

    /// The pointer at `position` (window pixels) over the editor.
    pub fn pointer(
        &mut self,
        what: Pointer,
        position: Point<Pixels>,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The prompt closed (by a key) while the button was held and its release unseen: the
        // drag is over, and this event is an ordinary one.
        if self.dialog_drag && self.app.prompt.is_none() {
            self.dialog_drag = false;
        }
        if self.dialog_drag {
            // A drag in the prompt's field keeps the I-beam.
            self.set_pointer_shape(MousePointer::Text, cx);
            match what {
                Pointer::Drag => {
                    let at = self.field_offset(FieldKey::Dialog, position);
                    self.app.dialog_field_press(at, 1, true);
                    self.turn(cx);
                }
                Pointer::Moved => {}
                _ => self.dialog_drag = false,
            }
            return;
        }
        if self.app.overlay_dragging() {
            // Only moves with the button held and its release belong to the drag; anything else
            // (or an overlay closed meanwhile) means the release went unseen.
            if matches!(what, Pointer::Drag | Pointer::Up) && self.app.overlay_open() {
                self.overlay_drag(what, position, cx);
                return;
            }
            self.app.overlay_drag_cancel();
        }
        if self.app.side_dragging() {
            self.side_pointer(what, position, modifiers, cx);
            if what == Pointer::Up {
                self.field_drag = None;
            }
            return;
        }
        if self.panel_drag {
            self.panel_pointer(what, position, modifiers, cx);
            return;
        }
        // No side drag is left (its release went elsewhere, outside the window too): a field drag
        // can't outlive it.
        if what != Pointer::Drag {
            self.field_drag = None;
        }
        let Some(mut frame) = self.frame.clone() else {
            return;
        };
        if matches!(what, Pointer::Down | Pointer::Right | Pointer::Middle) {
            window.focus(&self.focus, cx);
        }
        if self.markdown_pointer(what, position, &modifiers, &frame, cx) {
            return;
        }
        let (x, y) = frame.window_cell_at(position);
        let kind = match what {
            Pointer::Down => MouseEventKind::Down(MouseButton::Left),
            Pointer::Drag => MouseEventKind::Drag(MouseButton::Left),
            Pointer::Moved => MouseEventKind::Moved,
            Pointer::Up => MouseEventKind::Up(MouseButton::Left),
            Pointer::Right => MouseEventKind::Down(MouseButton::Right),
            Pointer::Middle => MouseEventKind::Down(MouseButton::Middle),
        };
        // Over (or dragging in) a find input: where in its text the pointer is.
        let field = self.app.find_dragging().or_else(|| {
            let find = frame.layout.find.as_ref()?;
            find.field_at(
                x.clamp(0, i32::from(u16::MAX)) as u16,
                y.clamp(0, i32::from(u16::MAX)) as u16,
            )
        });
        frame.layout.field_at = field.map_or(0, |f| self.field_offset(f, position));
        let mut action = MouseAction::new(kind, (x.max(0) as u16, y.max(0) as u16));
        action.modifiers = keys::modifiers(&modifiers);
        let terminal = self.terminal_drag_frame();
        // The same target the app resolves for the event, for the pointer's shape.
        let target = match terminal.as_ref() {
            Some(t) if y >= i32::from(self.terminal_y) && y < i32::from(self.terminal_y) + i32::from(t.size.1) => {
                self.app.terminal_target(t, x, y - i32::from(self.terminal_y))
            }
            _ => self.app.workspace_target(&frame.layout, x, y),
        };
        self.set_pointer(&target, cx);
        self.app
            .workspace_mouse_with(&frame.layout, terminal.as_ref(), self.terminal_y, x, y, action);
        if what == Pointer::Right {
            // A tab's menu opens a row below the tab (as in the TUI): placed from its cell; the
            // others at the pointer.
            let on_tab = frame
                .layout
                .groups
                .iter()
                .any(|g| g.bar.contains(ratatui_position(x, y)));
            self.menu_at = (self.app.context_menu.is_some() && !on_tab).then_some(position);
        }
        self.turn(cx);
    }

    /// A press on something the side panel or the activity bar drew (`target`, from the
    /// element's own handler).
    pub fn side_down(
        &mut self,
        target: MouseTarget,
        position: Point<Pixels>,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        self.side_event(MouseEventKind::Down(MouseButton::Left), target, position, modifiers, cx);
    }

    /// A right press on a side row (`target`): the app opens the row's menu when it has one, and
    /// the pixel the press was at places it.
    pub fn side_context(
        &mut self,
        target: MouseTarget,
        position: Point<Pixels>,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        self.side_event(
            MouseEventKind::Down(MouseButton::Right),
            target,
            position,
            modifiers,
            cx,
        );
        self.menu_at = self.app.context_menu.is_some().then_some(position);
        cx.notify();
    }

    /// A press on a side list's scroll bar track at `position`: `top` and `len` are the track's.
    pub fn side_bar_down(
        &mut self,
        target: ScrollTarget,
        top: Pixels,
        len: u16,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let along = f32::from(position.y - top).clamp(0., f32::from(len)) as u16;
        if let Some(bar) = self.app.side_bar_point(target, along, len) {
            self.side_down(MouseTarget::ScrollBar(bar), position, Modifiers::default(), window, cx);
        }
    }

    /// The pointer over a scroll bar track (the thumb lights when it is on it).
    pub fn side_bar_move(
        &mut self,
        target: ScrollTarget,
        top: Pixels,
        len: u16,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let along = f32::from(position.y - top).clamp(0., f32::from(len)) as u16;
        if let Some(bar) = self.app.side_bar_point(target, along, len) {
            self.side_move(MouseTarget::ScrollBar(bar), cx);
        }
    }

    /// A press on a prompt's button standing for `key`.
    pub fn dialog_press(&mut self, key: jed::gui::crossterm::event::KeyCode, cx: &mut Context<Self>) {
        self.note_input();
        self.app.dialog_press(key);
        self.turn(cx);
    }

    /// A press in the name prompt's field at `position`: the caret goes where the text was hit.
    pub fn dialog_field_down(&mut self, position: Point<Pixels>, clicks: usize, shift: bool, cx: &mut Context<Self>) {
        self.note_input();
        let at = self.field_offset(FieldKey::Dialog, position);
        self.app.dialog_field_press(at, clicks.clamp(1, 3) as u8, shift);
        self.dialog_drag = true;
        self.turn(cx);
    }

    /// The pointer on the open context menu's item `item` (`None`: its padding): a press runs the
    /// item, a move selects it.
    pub fn menu_event(&mut self, kind: MouseEventKind, item: Option<usize>, cx: &mut Context<Self>) {
        // A menu item is clickable: a hand; its padding the default.
        let pointer = if item.is_some() {
            MousePointer::Named("pointer")
        } else {
            MousePointer::Default
        };
        self.set_pointer_shape(pointer, cx);
        let action = MouseAction::new(kind, (0, 0));
        self.app
            .side_mouse(MouseTarget::ContextMenu { item }, SidePoint::default(), action);
        if kind != MouseEventKind::Moved || self.app.redraw_pending() {
            self.turn(cx);
        }
    }

    /// A press in a Search input: the caret goes where the text was hit, and moves with the
    /// pointer until the button is released.
    pub fn search_field_down(
        &mut self,
        input: SearchInput,
        position: Point<Pixels>,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.field_offset(input, position);
        self.field_drag = Some(input);
        let target = MouseTarget::SidePanel(SideHit::Search(Some(SearchPoint {
            part: SearchPart::Input(input, at),
            list_row: None,
            row: None,
        })));
        self.side_down(target, position, modifiers, window, cx);
    }

    /// The byte offset in `input`'s text under `position` (0 when it painted no text).
    pub(crate) fn field_offset(&self, input: impl Into<FieldKey>, position: Point<Pixels>) -> usize {
        let input = input.into();
        self.fields
            .borrow()
            .iter()
            .find(|g| g.input == input)
            .map_or(0, |g| g.offset_at(position.x))
    }

    /// The pointer moved over a side panel element (`target`): Source Control's hover.
    pub fn side_move(&mut self, target: MouseTarget, cx: &mut Context<Self>) {
        if self.side.is_none() {
            return;
        };
        self.set_pointer(&target, cx);
        let action = MouseAction::new(MouseEventKind::Moved, (0, 0));
        self.app.side_mouse(target, SidePoint::default(), action);
        // A move that changed nothing (the same row hovered) needs no frame.
        if self.app.redraw_pending() {
            self.turn(cx);
        }
    }

    /// The pointer during a drag that began in the side panel (the border, an Explorer row):
    /// resolved against the last layout, wherever it is.
    fn side_pointer(&mut self, what: Pointer, position: Point<Pixels>, modifiers: Modifiers, cx: &mut Context<Self>) {
        let Some(state) = self.side else {
            return;
        };
        let kind = match what {
            Pointer::Down | Pointer::Right | Pointer::Middle => return,
            Pointer::Drag => MouseEventKind::Drag(MouseButton::Left),
            Pointer::Moved => MouseEventKind::Moved,
            Pointer::Up => MouseEventKind::Up(MouseButton::Left),
        };
        let target = state.layout.target_at(position, &state);
        self.side_event(kind, target, position, modifiers, cx);
    }

    fn side_event(
        &mut self,
        kind: MouseEventKind,
        target: MouseTarget,
        position: Point<Pixels>,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let pointer = self.app.pointer_for(&target);
        self.set_pointer_shape(pointer, cx);
        let Some(state) = self.side else {
            // Only the activity bar is there.
            let mut action = MouseAction::new(kind, (0, (position.y / px(side::ACTIVITY_W)) as u16));
            action.modifiers = keys::modifiers(&modifiers);
            self.app.side_mouse(target, SidePoint::default(), action);
            self.turn(cx);
            return;
        };
        let layout = state.layout;
        let mut point = layout.point_at(position, &state);
        if let Some(target) = self.app.scrollbar_dragged()
            && let Some(g) = state.bars().into_iter().find(|g| g.target == target)
        {
            point.bar_along = f32::from(position.y - g.top) as i32;
            point.bar_len = g.len;
        }
        if let Some(input) = self.field_drag {
            point.field = self.field_offset(input, position);
            if kind == MouseEventKind::Up(MouseButton::Left) {
                self.field_drag = None;
            }
        }
        // Clicks count by cell: a row is one cell however the pointer sits in it.
        let at = match target {
            MouseTarget::ExplorerRow(i) => (0, i.min(usize::from(u16::MAX)) as u16),
            _ => (
                (position.x / layout.advance).max(0.) as u16,
                (position.y / px(side::ROW_H)).max(0.) as u16,
            ),
        };
        let mut action = MouseAction::new(kind, at);
        action.modifiers = keys::modifiers(&modifiers);
        self.app.side_mouse(target, point, action);
        self.turn(cx);
    }

    /// The wheel over the side panel: `notches` as for the editor's.
    pub fn side_wheel(&mut self, notches: f32, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.note_input();
        let Some(state) = self.side else {
            return;
        };
        self.wheel_residue += notches;
        let whole = self.wheel_residue.trunc();
        self.wheel_residue -= whole;
        let kind = if whole > 0. {
            MouseEventKind::ScrollUp
        } else {
            MouseEventKind::ScrollDown
        };
        let target = state.layout.target_at(position, &state);
        for _ in 0..(whole.abs() as usize).min(30) {
            let action = MouseAction::new(kind, (0, 0));
            self.app.side_mouse(target.clone(), SidePoint::default(), action);
        }
        if whole != 0. {
            self.turn(cx);
        }
    }

    /// A pointer event over the bottom panel, resolved from `self.panel`: presses, a move (the
    /// scroll bar's hover) and, while a drag started there, its moves and release.
    pub fn panel_event(
        &mut self,
        kind: MouseEventKind,
        position: Point<Pixels>,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.panel.clone() else {
            return;
        };
        if matches!(kind, MouseEventKind::Down(_)) {
            window.focus(&self.focus, cx);
        }
        let (x, y) = state.local_cell(position);
        let target = self.app.panel_target(&state.view, x, y);
        self.set_pointer(&target, cx);
        let point = self.panel_point(&state, x, y);
        let mut action = MouseAction::new(kind, (point.x, point.y));
        action.modifiers = keys::modifiers(&modifiers);
        self.app.panel_mouse(target, point, action);
        if matches!(kind, MouseEventKind::Down(_)) {
            self.panel_drag = self.app.panel_dragging();
        }
        if kind != MouseEventKind::Moved || self.app.redraw_pending() {
            self.turn(cx);
        }
    }

    /// A pointer event over the status bar, resolved from `self.status`: a press on one of its
    /// items goes to the shared `MouseTarget::Status*` handlers through `status_mouse` (a move is
    /// for the bar's hover).
    pub fn status_event(
        &mut self,
        kind: MouseEventKind,
        position: Point<Pixels>,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.status.clone() else {
            return;
        };
        if matches!(kind, MouseEventKind::Down(_)) {
            window.focus(&self.focus, cx);
        }
        let (x, y) = state.local_cell(position);
        let target = self.app.status_target(&state.view, x, y);
        self.set_pointer(&target, cx);
        let mut action = MouseAction::new(kind, (x.max(0) as u16, y.max(0) as u16));
        action.modifiers = keys::modifiers(&modifiers);
        self.app.status_mouse(target, action);
        if kind != MouseEventKind::Moved || self.app.redraw_pending() {
            self.turn(cx);
        }
    }

    /// What a pointer at panel-local cell (`x`, `y`) needs beyond its target: the window row and
    /// bottom a border drag reads, the cell a terminal drag reads, the scroll bar track a thumb
    /// drag reads.
    fn panel_point(&self, state: &PanelState, x: i32, y: i32) -> jed::gui::PanelPoint {
        let (cx, cy) = (
            x.clamp(0, i32::from(u16::MAX)) as u16,
            y.clamp(0, i32::from(u16::MAX)) as u16,
        );
        let (bar_along, bar_len) = match &state.view.scrollbar {
            Some((_, bar)) => (y - i32::from(bar.track.y), bar.track.height),
            None => (0, 0),
        };
        jed::gui::PanelPoint {
            row: (state.origin_cell.1 + y).clamp(0, i32::from(u16::MAX)) as u16,
            bottom: state.bottom,
            x: cx,
            y: cy,
            area: state.view.area,
            bar_along,
            bar_len,
        }
    }

    /// The pointer during a drag that began in the bottom panel, resolved against the last layout.
    fn panel_pointer(&mut self, what: Pointer, position: Point<Pixels>, modifiers: Modifiers, cx: &mut Context<Self>) {
        let kind = match what {
            Pointer::Drag => MouseEventKind::Drag(jed::gui::crossterm::event::MouseButton::Left),
            Pointer::Up => MouseEventKind::Up(jed::gui::crossterm::event::MouseButton::Left),
            _ => return,
        };
        let Some(state) = self.panel.clone() else {
            self.panel_drag = false;
            return;
        };
        let (x, y) = state.local_cell(position);
        let target = self.app.panel_target(&state.view, x, y);
        self.set_pointer(&target, cx);
        let point = self.panel_point(&state, x, y);
        let mut action = MouseAction::new(kind, (point.x, point.y));
        action.modifiers = keys::modifiers(&modifiers);
        self.app.panel_mouse(target, point, action);
        if what == Pointer::Up {
            self.panel_drag = false;
        }
        self.turn(cx);
    }

    /// The wheel over the bottom panel: `notches` (positive: content moves down, scrolling up).
    pub fn panel_wheel(&mut self, notches: f32, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.note_input();
        let Some(state) = self.panel.clone() else {
            return;
        };
        self.wheel_residue += notches;
        let whole = self.wheel_residue.trunc();
        self.wheel_residue -= whole;
        let (x, y) = state.local_cell(position);
        let kind = if whole > 0. {
            MouseEventKind::ScrollUp
        } else {
            MouseEventKind::ScrollDown
        };
        for _ in 0..(whole.abs() as usize).min(30) {
            let target = self.app.panel_target(&state.view, x, y);
            let point = self.panel_point(&state, x, y);
            let mut action = MouseAction::new(kind, (point.x, point.y));
            action.modifiers = jed::gui::crossterm::event::KeyModifiers::NONE;
            self.app.panel_mouse(target, point, action);
        }
        if whole != 0. {
            self.turn(cx);
        }
    }

    /// A pointer event over the terminal area, resolved from `self.terminal`: presses and a move
    /// (the scroll bar's hover). A drag's moves and release arrive through `pointer`.
    pub fn terminal_event(
        &mut self,
        kind: MouseEventKind,
        position: Point<Pixels>,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.terminal.clone() else {
            return;
        };
        if matches!(kind, MouseEventKind::Down(_)) {
            window.focus(&self.focus, cx);
        }
        let Some(frame) = self.frame.clone() else {
            return;
        };
        let (x, ly) = state.local_cell(position);
        let y = ly + i32::from(self.terminal_y);
        let target = self.app.terminal_target(&state.view, x, ly);
        self.set_pointer(&target, cx);
        let mut action = MouseAction::new(kind, (x.max(0) as u16, y.max(0) as u16));
        action.modifiers = keys::modifiers(&modifiers);
        self.app
            .workspace_mouse_with(&frame.layout, Some(&state.view), self.terminal_y, x, y, action);
        if kind != MouseEventKind::Moved || self.app.redraw_pending() {
            self.turn(cx);
        }
    }

    /// The wheel over the terminal area: `notches` (positive: content moves down, scrolling up).
    pub fn terminal_wheel(&mut self, notches: f32, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.note_input();
        let Some(state) = self.terminal.clone() else {
            return;
        };
        let Some(frame) = self.frame.clone() else {
            return;
        };
        self.wheel_residue += notches;
        let whole = self.wheel_residue.trunc();
        self.wheel_residue -= whole;
        let (x, ly) = state.local_cell(position);
        let y = ly + i32::from(self.terminal_y);
        let kind = if whole > 0. {
            MouseEventKind::ScrollUp
        } else {
            MouseEventKind::ScrollDown
        };
        for _ in 0..(whole.abs() as usize).min(30) {
            let mut action = MouseAction::new(kind, (x.max(0) as u16, y.max(0) as u16));
            action.modifiers = jed::gui::crossterm::event::KeyModifiers::NONE;
            self.app
                .workspace_mouse_with(&frame.layout, Some(&state.view), self.terminal_y, x, y, action);
        }
        if whole != 0. {
            self.turn(cx);
        }
    }

    /// The terminal area's frame for a drag's resolution: the shown area's, or (while it is
    /// hidden) a frame carrying only the strip a dragged shell would dock on.
    fn terminal_drag_frame(&self) -> Option<TerminalFrame> {
        if let Some(t) = &self.terminal {
            Some(t.view.clone())
        } else {
            self.terminal_strip.map(|strip| TerminalFrame {
                strip: Some(strip),
                ..TerminalFrame::default()
            })
        }
    }

    /// Drops the typeset previews and sideways scrolls of groups not in `shown` (closed, or
    /// showing another tab).
    pub(crate) fn forget_markdown(&mut self, shown: &[GroupId]) {
        self.md.retain(|g, _| shown.contains(g));
        self.md_x.retain(|g, _| shown.contains(g));
    }

    /// Group `g`'s Markdown preview typeset into `area`: the cached layout while the document,
    /// width, font and colours stand, else a fresh one. Applies the scroll (the source's, once;
    /// clamped to the document) and hands the clamped scroll back to the tab.
    pub(crate) fn typeset_markdown(
        &mut self,
        g: GroupId,
        area: Bounds<Pixels>,
        ui_font: &Font,
        metrics: &Metrics,
        system: &gpui::WindowTextSystem,
    ) -> Option<crate::editor::LaidMarkdown> {
        use crate::markdown::{self, Fonts, PageColors};
        let view = self.app.group_markdown(g)?;
        let fonts = Fonts {
            body: ui_font.clone(),
            mono: metrics.font.clone(),
        };
        let size = f32::from(metrics.font_size);
        let theme = &self.app.theme;
        let k = markdown::key(view.tab, view.revision, area.size.width, size, &fonts, theme);
        let layout = match self.md.get(&g) {
            Some(l) if *l.key() == k => l.clone(),
            _ => {
                let l = Rc::new(markdown::layout(
                    &view.blocks,
                    theme,
                    system,
                    &fonts,
                    size,
                    area.size.width,
                    k,
                ));
                self.md.insert(g, l.clone());
                l
            }
        };
        let mut sy = px(view.scroll);
        if let Some(line) = view.follow {
            sy = layout.y_of_line(line);
        }
        let sy = sy.clamp(px(0.), layout.max_scroll_y(area.size.height));
        let sx = self
            .md_x
            .get(&g)
            .copied()
            .unwrap_or_default()
            .min(layout.max_scroll_x());
        let page = theme
            .neutral("editor")
            .bg
            .map_or_else(Default::default, crate::editor::hsla);
        let selection = theme
            .neutral("editor.selection")
            .bg
            .map_or_else(Default::default, crate::editor::hsla);
        self.app.markdown_set_scroll(g, f32::from(sy));
        Some(crate::editor::LaidMarkdown {
            layout,
            sx,
            sy,
            selection: view.selection,
            colors: PageColors { bg: page, selection },
        })
    }

    /// The pointer over a Markdown preview (gui-i4): a press starts a selection of the rendered
    /// text, a drag extends it, the release ends it. True when it took the event.
    fn markdown_pointer(
        &mut self,
        what: Pointer,
        position: Point<Pixels>,
        modifiers: &Modifiers,
        frame: &Frame,
        cx: &mut Context<Self>,
    ) -> bool {
        if what == Pointer::Drag
            && let Some(g) = self.md_drag
        {
            if let (Some(lay), Some(area)) = (self.md.get(&g).cloned(), markdown_area(frame, g)) {
                let (at, sx) = self.md_point(g, &lay, area, position);
                if let Some(off) = lay.offset_at(at, sx, false) {
                    self.app.markdown_extend(g, off);
                    self.turn(cx);
                }
            }
            return true;
        }
        if what == Pointer::Up && self.md_drag.take().is_some() {
            return true;
        }
        // A prompt, an overlay or a context menu takes the press like any other tab's.
        if what != Pointer::Down || self.app.mouse_taken() || self.app.context_menu.is_some() {
            return false;
        }
        let Some((g, area)) = markdown_group_at(frame, position) else {
            return false;
        };
        let Some(lay) = self.md.get(&g).cloned() else {
            return false;
        };
        let (at, sx) = self.md_point(g, &lay, area, position);
        let off = lay.offset_at(at, sx, true);
        self.app.markdown_press(g, off, modifiers.shift);
        self.md_drag = Some(g);
        self.turn(cx);
        true
    }

    /// `position` as a point in group `g`'s typeset document and its sideways scroll.
    fn md_point(
        &self,
        g: GroupId,
        lay: &crate::markdown::MdLayout,
        area: Bounds<Pixels>,
        position: Point<Pixels>,
    ) -> (Point<Pixels>, Pixels) {
        let sy = self
            .app
            .markdown_scroll(g)
            .map_or(px(0.), |s| px(s).min(lay.max_scroll_y(area.size.height)));
        let sx = self.md_x.get(&g).copied().unwrap_or_default().min(lay.max_scroll_x());
        (position - area.origin + point(px(0.), sy), sx)
    }

    /// The wheel over a Markdown preview scrolls it (sideways with Shift, by tables'
    /// overflow): true when `position` is over one.
    fn markdown_wheel(&mut self, notches: f32, position: Point<Pixels>, modifiers: Modifiers, frame: &Frame) -> bool {
        if self.app.mouse_taken() || self.app.context_menu.is_some() {
            return false;
        }
        let Some((g, area)) = markdown_group_at(frame, position) else {
            return false;
        };
        let Some(lay) = self.md.get(&g).cloned() else {
            return true;
        };
        let step = frame.metrics.line_height * 3. * notches;
        if modifiers.shift {
            let x = (self.md_x.get(&g).copied().unwrap_or_default() - step).clamp(px(0.), lay.max_scroll_x());
            self.md_x.insert(g, x);
        } else {
            let now = px(self.app.markdown_scroll(g).unwrap_or(0.));
            let to = (now - step).clamp(px(0.), lay.max_scroll_y(area.size.height));
            self.app.markdown_scroll_by(g, f32::from(to - now));
        }
        true
    }

    /// The wheel over the editor: `notches` (positive: content moves down, scrolling up).
    pub fn wheel(&mut self, notches: f32, position: Point<Pixels>, modifiers: Modifiers, cx: &mut Context<Self>) {
        self.note_input();
        let Some(frame) = self.frame.clone() else {
            return;
        };
        if self.markdown_wheel(notches, position, modifiers, &frame) {
            self.turn(cx);
            return;
        }
        self.wheel_residue += notches;
        let whole = self.wheel_residue.trunc();
        self.wheel_residue -= whole;
        let (x, y) = frame.window_cell_at(position);
        let kind = if whole > 0. {
            MouseEventKind::ScrollUp
        } else {
            MouseEventKind::ScrollDown
        };
        for _ in 0..(whole.abs() as usize).min(30) {
            let mut action = MouseAction::new(kind, (x.max(0) as u16, y.max(0) as u16));
            action.modifiers = keys::modifiers(&modifiers);
            let terminal = self.terminal_drag_frame();
            self.app
                .workspace_mouse_with(&frame.layout, terminal.as_ref(), self.terminal_y, x, y, action);
        }
        if whole != 0. {
            self.turn(cx);
        }
    }
}

/// A cell as a ratatui position (negative to 0).
fn ratatui_position(x: i32, y: i32) -> jed::gui::Position {
    jed::gui::Position::new(
        x.clamp(0, i32::from(u16::MAX)) as u16,
        y.clamp(0, i32::from(u16::MAX)) as u16,
    )
}

impl Root {
    /// The window's cells, and the editor area's (right of the side panel, above the bottom
    /// panel and the terminal area: the cheat sheet and the Keyboard Shortcuts view sit over it).
    /// The status bar's row is the window's last, so both stop above it.
    pub(crate) fn overlay_areas(&self, m: &Metrics, size: gpui::Size<Pixels>) -> (Rect, Rect) {
        let cols = (f32::from(size.width) / f32::from(m.advance)) as u16;
        let rows = (f32::from(size.height) / f32::from(m.line_height)) as u16;
        let content = rows.saturating_sub(1);
        let x = self
            .frame
            .as_ref()
            .map_or(0.0, |f| f32::from(f.origin.x) / f32::from(m.advance));
        let x = (x.round() as u16).min(cols);
        (
            Rect::new(0, 0, cols, content),
            Rect::new(
                x,
                0,
                cols - x,
                content - self.panel_rows(m, size) - self.terminal_rows(m, size),
            ),
        )
    }

    /// The bottom panel's height in rows (0 while hidden, or when the window is too short for it):
    /// `panel_height` clamped as `layout::compute_with` would (the editor keeps `MIN_EDITOR_HEIGHT`,
    /// the terminal area is carved off first), in the column above the status bar.
    fn panel_rows(&self, m: &Metrics, size: gpui::Size<Pixels>) -> u16 {
        let rows = (f32::from(size.height) / f32::from(m.line_height)).floor().max(1.) as u16;
        self.app.column_heights(rows.saturating_sub(1)).1
    }

    /// The terminal area's height in rows (0 while hidden), clamped the same way.
    fn terminal_rows(&self, m: &Metrics, size: gpui::Size<Pixels>) -> u16 {
        let rows = (f32::from(size.height) / f32::from(m.line_height)).floor().max(1.) as u16;
        self.app.column_heights(rows.saturating_sub(1)).0
    }

    /// The open overlays as children of `row`.
    fn overlays(
        &mut self,
        mut row: gpui::Div,
        m: &Metrics,
        size: gpui::Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let (window, editor) = self.overlay_areas(m, size);
        let live = self.app.prompt.is_none();
        self.overlay_bar = None;
        if let Some(v) = self.app.palette_view(window) {
            row = row.child(overlay::palette(&self.app.theme, &v, m, &self.fields, live, cx));
        }
        if let Some(v) = self.app.cheat_sheet_view(editor) {
            let thumb = self.app.side_bar(
                ScrollTarget::CheatSheet,
                f32::from(m.line_height * f32::from(v.track.height)) as u16,
            );
            let (el, geom) = overlay::cheat_sheet(&self.app.theme, &v, thumb, m, live, cx);
            self.overlay_bar = Some(geom);
            row = row.child(el);
        }
        if let Some(v) = self.app.keys_pane(editor) {
            let thumb = self.app.side_bar(
                ScrollTarget::Keys,
                f32::from(m.line_height * f32::from(v.track.height)) as u16,
            );
            let (el, geom) = overlay::keys_view(&self.app.theme, &v, thumb, m, live, cx);
            self.overlay_bar = Some(geom);
            row = row.child(el);
        }
        row
    }
}

impl Focusable for Root {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // `[window] title` (or the branch) changed: the window takes the text once.
        if let Some(title) = self.pending_title.take() {
            #[cfg(test)]
            {
                self.titles_set += 1;
                self.last_title = Some(title.clone());
            }
            window.set_window_title(&title);
        }
        let system = window.text_system().clone();
        let font = self.editor_font(&system);
        let metrics = Metrics::measure(window, font, self.app.settings.font_size);
        let size = window.viewport_size();
        // The side panel stops above the status bar's row, the window's last.
        let above = gpui::size(size.width, (size.height - metrics.line_height).max(px(0.)));
        let layout = side::SideLayout::new(&self.app, metrics.advance, above);
        // The window is a column: everything else, then the status bar.
        let root_el = div()
            .flex()
            .flex_col()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down));
        let mut row = div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(side::activity_bar(self, cx));
        self.side = None;
        if let Some(layout) = layout {
            let (panel, state) = side::side_panel(self, layout, cx);
            self.side = Some(state);
            row = row.child(panel);
        }
        // The window's cells (also the app's screen, for the terminal area's border drag and the
        // strip's clamps).
        let cells = (
            (f32::from(size.width) / f32::from(metrics.advance)) as u16,
            (f32::from(size.height) / f32::from(metrics.line_height)) as u16,
        );
        self.app.screen = cells;
        // The column's rows, above the status bar's.
        let column_rows = cells.1.saturating_sub(1);
        // The right column: the editor, then the bottom panel, then the terminal area under it
        // (each height in rows, clamped so the editor keeps `MIN_EDITOR_HEIGHT`).
        let mut column = div().relative().flex_1().min_w_0().h_full().flex().flex_col();
        column = column.child(div().flex_1().min_h_0().w_full().child(EditorElement::new(cx.entity())));
        let panel_rows = self.app.column_heights(column_rows).1;
        if panel_rows > 0 {
            column = column.child(
                div()
                    .w_full()
                    .flex_none()
                    .h(metrics.line_height * f32::from(panel_rows))
                    .child(PanelElement::new(cx.entity())),
            );
        }
        let terminal_rows = self.app.column_heights(column_rows).0;
        self.terminal = None;
        if terminal_rows > 0 {
            column = column.child(
                div()
                    .w_full()
                    .flex_none()
                    .h(metrics.line_height * f32::from(terminal_rows))
                    .child(TerminalElement::new(cx.entity())),
            );
        }
        self.terminal_y = column_rows.saturating_sub(self.app.terminal_rows(column_rows));
        self.terminal_strip = if self.app.ui.terminal_visible {
            None
        } else {
            self.app.terminal_strip(cells.0, column_rows)
        };
        // The hidden area's strip, shaded while a shell tab's drag targets it: a band at the
        // column's bottom (below the panel when it is shown, as the TUI's strip is).
        if let Some(strip) = self.app.terminal_strip_shade(cells.0, column_rows) {
            let shade = self.app.theme.neutral("editor.dropBackground");
            let shade_color = shade
                .bg
                .or(shade.fg)
                .map_or_else(Hsla::default, |c| crate::editor::hsla(c).opacity(0.4));
            column = column.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(metrics.line_height * f32::from(strip.height))
                    .bg(shade_color),
            );
        }
        let row = row.child(column);
        let row = self.overlays(row, &metrics, size, cx);
        let row = match self.app.dialog_view(cells.0, column_rows) {
            Some(view) => row.child(dialog::dialog(&self.app.theme, &view, &metrics, &self.fields, cx)),
            None => row,
        };
        let row = match self.app.context_menu_view() {
            Some(menu) => {
                let at = self.menu_at.unwrap_or_else(|| {
                    let m = &metrics;
                    let origin = self.frame.as_ref().map_or_else(Point::default, |f| f.origin);
                    origin
                        + point(
                            m.advance * f32::from(menu.anchor.0),
                            m.line_height * f32::from(menu.anchor.1),
                        )
                });
                row.child(menu::menu_popup(&self.app.theme, menu, at, cx))
                    .into_any_element()
            }
            None => {
                self.menu_at = None;
                row.into_any_element()
            }
        };
        root_el.child(row).child(
            div()
                .w_full()
                .flex_none()
                .h(metrics.line_height)
                .child(StatusElement::new(cx.entity())),
        )
    }
}

/// Toggles the caret's blink twice a second while `cursor_blinking` is set. Ends when the root
/// is gone.
async fn blink_loop(this: WeakEntity<Root>, cx: &mut AsyncApp) {
    const BLINK: Duration = Duration::from_millis(500);
    loop {
        cx.background_executor().timer(BLINK).await;
        if this.update(cx, |root, cx| root.blink_tick(cx)).is_err() {
            return;
        }
    }
}

/// Waits for what wakes the app (a background result or a due timer), hands it to the app and
/// runs a turn; started over when input moved the timers. Ends when the root is gone or every
/// sender of results is.
async fn run_loop(this: WeakEntity<Root>, cx: &mut AsyncApp, mut events: EventSource, poke: Arc<Notify>) {
    loop {
        let Ok(mut deadline) = this.update(cx, |root, _| root.app.deadline()) else {
            return;
        };
        let wake = tokio::select! {
            wake = events.wait(&mut deadline) => match wake {
                Some(wake) => wake,
                None => return,
            },
            _ = poke.notified() => continue,
        };
        let done = this.update(cx, |root, cx| {
            root.app.handle_wake(wake);
            // A burst of results is one frame.
            while let Some(wake) = events.try_next() {
                root.app.handle_wake(wake);
            }
            root.turn(cx);
        });
        if done.is_err() {
            return;
        }
    }
}

/// The editor area (window pixels) of group `g` when it shows a Markdown preview.
fn markdown_area(frame: &Frame, g: GroupId) -> Option<Bounds<Pixels>> {
    let gf = frame.layout.group(g)?;
    (gf.content == jed::gui::GroupContent::Markdown)
        .then(|| crate::editor::cell_bounds(frame.origin, &frame.metrics, gf.editor))
}

/// The group whose Markdown preview is under `position`, and its area.
fn markdown_group_at(frame: &Frame, position: Point<Pixels>) -> Option<(GroupId, Bounds<Pixels>)> {
    frame.layout.groups.iter().find_map(|gf| {
        let area = markdown_area(frame, gf.id)?;
        area.contains(&position).then_some((gf.id, area))
    })
}
