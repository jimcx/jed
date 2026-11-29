//! The window's root view: it owns jed's `App` and turns gpui's events into `App` calls. A
//! foreground task waits for the app's background results and timers (`EventSource::wait`) and
//! runs a turn for each; keys, the pointer and the input method run one right where they arrive.
//! A turn is `before_frame`, a `notify` when something asked for a redraw, then `end_turn`; the
//! editor element calls `after_frame` once it has painted.

use std::sync::Arc;

use gpui::{
    AsyncApp, Context, FocusHandle, Focusable, Font, IntoElement, KeyDownEvent, Modifiers, Pixels, Point, Render, Task,
    TextSystem, WeakEntity, Window, div, prelude::*,
};
use jed::gui::crossterm::event::{Event, MouseButton, MouseEventKind};
use jed::gui::pos::ByteIdx;
use jed::gui::{App, EventSource, MouseAction};
use tokio::sync::Notify;

use crate::editor::{EditorElement, Frame};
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
    /// Wakes the loop task to rebuild its deadline: input changed the app's timers.
    poke: Arc<Notify>,
    /// Wheel movement not yet worth a whole notch.
    wheel_residue: f32,
    shut_down: bool,
    /// fontconfig's `monospace` family, found at start-up (`font::system_monospace`).
    pub system_mono: Option<String>,
    /// The `font_family` setting last resolved and the editor font it gave.
    font: Option<(String, Font)>,
    _loop: Option<Task<()>>,
}

impl Root {
    /// Wraps `app` (started: `App::begin`). With `events` (its detached results, `None` in tests, which
    /// run turns by hand) a task waits for results and timers.
    pub fn new(app: App, events: Option<EventSource>, cx: &mut Context<Self>) -> Self {
        let poke = Arc::new(Notify::new());
        let task = events.map(|events| {
            cx.spawn({
                let poke = poke.clone();
                async move |this, cx| run_loop(this, cx, events, poke).await
            })
        });
        Root {
            app,
            focus: cx.focus_handle(),
            frame: None,
            marked: None,
            poke,
            wheel_residue: 0.,
            shut_down: false,
            system_mono: None,
            font: None,
            _loop: task,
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
        self.app.before_frame();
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

    /// `App::shutdown`, once.
    pub fn shutdown(&mut self) {
        if !std::mem::replace(&mut self.shut_down, true) {
            tokio::runtime::Handle::current().block_on(self.app.shutdown());
        }
    }

    /// A key that isn't typing: through jed's keymap like a terminal's key. Typing is left to
    /// gpui, which gives it to the input method's handler (`input.rs`).
    fn key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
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
        let Some(frame) = self.frame.clone() else {
            return;
        };
        if what == Pointer::Down {
            window.focus(&self.focus, cx);
        }
        let (x, y) = frame.window_cell_at(position);
        let kind = match what {
            Pointer::Down => MouseEventKind::Down(MouseButton::Left),
            Pointer::Drag => MouseEventKind::Drag(MouseButton::Left),
            Pointer::Moved => MouseEventKind::Moved,
            Pointer::Up => MouseEventKind::Up(MouseButton::Left),
        };
        let mut action = MouseAction::new(kind, (x.max(0) as u16, y.max(0) as u16));
        action.modifiers = keys::modifiers(&modifiers);
        self.app.workspace_mouse(&frame.layout, x, y, action);
        self.turn(cx);
    }

    /// The wheel over the editor: `notches` (positive: content moves down, scrolling up).
    pub fn wheel(&mut self, notches: f32, position: Point<Pixels>, modifiers: Modifiers, cx: &mut Context<Self>) {
        let Some(frame) = self.frame.clone() else {
            return;
        };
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
            self.app.workspace_mouse(&frame.layout, x, y, action);
        }
        if whole != 0. {
            self.turn(cx);
        }
    }
}

impl Focusable for Root {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Root {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .child(EditorElement::new(cx.entity()))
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
