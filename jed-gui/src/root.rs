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
use jed::gui::crossterm::event::Event;
use jed::gui::pos::ByteIdx;
use jed::gui::{
    App, Button, Drag, DragPoint, DropSide, EventSource, FindPart, GroupId, MouseAction, MouseTarget,
    Pointer as MousePointer, PointerKind, ScrollTarget, SearchInput, SearchPart, SearchPoint, SideHit, SidePoint,
    TabDrop, WindowRequest, can_dock,
};
use tokio::sync::Notify;

use crate::dialog;
use crate::editor::{EditorElement, Frame, GroupGeom, Metrics, ScrollAnim, ShadeAnim, TabGeom};
use crate::field::{FieldKey, Fields};
use crate::menu;
use crate::overlay;
use crate::panel::{PanelElement, PanelState};
use crate::side::{self, SideState};
use crate::status::{StatusElement, StatusState};
use crate::style;
use crate::terminal::{TerminalElement, TerminalState};
use crate::windows;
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

/// A press on a tab: the press position and the tab's pixels then, so the drag starts only once
/// the pointer has moved `style::DRAG_THRESHOLD` (a shaky click still activates it). While
/// `lifted`, the pointer carries a translucent copy of the tab.
#[derive(Clone)]
struct TabPress {
    start: Point<Pixels>,
    /// Where in the tab the press was: the copy keeps the pointer at that offset.
    grab: Point<Pixels>,
    tab: TabGeom,
    /// The pointer's last position.
    at: Point<Pixels>,
    lifted: bool,
}

pub struct Root {
    pub app: AppSlot,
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
    /// The band the hidden terminal area would take at the editor column's bottom, in window
    /// pixels (where its drop shade is painted), for a shell tab's drag.
    pub(crate) terminal_strip: Option<Bounds<Pixels>>,
    /// A drag that started in the bottom panel is in progress (its moves and release belong to it).
    pub(crate) panel_drag: bool,
    /// Where the side panel's input fields painted their text (cleared as each frame starts).
    pub fields: Fields,
    /// The Search input a press began a drag in: its moves map to offsets in that field.
    pub(crate) field_drag: Option<SearchInput>,
    /// A press in the name prompt's field is held: the pointer extends its selection.
    pub(crate) dialog_drag: bool,
    /// A press on a tab, until it becomes a drag or is released (`gui_native_chrome-c`).
    tab_press: Option<TabPress>,
    /// The scroll bar track of the open cheat sheet / Keyboard Shortcuts view (a drag of its
    /// thumb is resolved against it).
    pub(crate) overlay_bar: Option<side::BarGeom>,
    /// Where the overlays, the dialog, the find widget and the popups painted their pieces
    /// (cleared as each render starts; recorded only under test, which presses them there).
    pub(crate) pieces: overlay::Pieces,
    /// Where the open context menu was asked for, in window pixels (`None`: place it from its
    /// cell, as a key-opened one is).
    pub menu_at: Option<Point<Pixels>>,
    /// How many turns have run (tests count them: a move that changes nothing runs none).
    #[cfg(test)]
    pub(crate) turns: u32,
    /// Wakes the loop task to rebuild its deadline: input changed the app's timers.
    poke: Arc<Notify>,
    shut_down: bool,
    /// Each group's Markdown preview as last typeset (gui-i4), the sideways scroll of its wide
    /// tables, and the group a selection drag of one is in.
    pub(crate) md: HashMap<GroupId, Rc<crate::markdown::MdLayout>>,
    pub(crate) md_x: HashMap<GroupId, Pixels>,
    md_drag: Option<GroupId>,
    /// Each image group's converted frame and where it was painted (`image.rs`), and the group
    /// a pan drag is in with the pointer's last position.
    pub(crate) img: crate::image::ImageCache,
    pub(crate) img_drag: Option<(GroupId, Point<Pixels>)>,
    /// Each group's pixel tab-strip scroll offset (the GUI keeps it; the TUI's `group.scroll` is
    /// the TUI's).
    pub(crate) tab_scroll: HashMap<GroupId, f32>,
    /// The tab the pointer is over, and the bar it is over (`None`: neither).
    pub(crate) tab_hover: Option<(GroupId, usize)>,
    pub(crate) tab_bar_hover: Option<GroupId>,
    /// Groups whose tab strip must reveal their active tab at the next frame.
    pub(crate) tab_reveal: std::collections::HashSet<GroupId>,
    /// Each group's drop shade as it eases between zones (`ease_shade`).
    pub(crate) shade_anim: HashMap<GroupId, ShadeAnim>,
    /// Each group's text scroll as it eases to the model's target (`ease_scroll`).
    pub(crate) scroll_anim: HashMap<GroupId, ScrollAnim>,
    /// Each group's active tab and bar width at the last turn, so a change reveals the tab.
    tab_active: HashMap<GroupId, usize>,
    tab_widths: HashMap<GroupId, Option<f32>>,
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
    /// Whether a handler set `pointer` during the mouse move being dispatched (`watch_pointer`).
    pointer_set: bool,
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
            app: AppSlot(Some(app)),
            focus: cx.focus_handle(),
            frame: None,
            marked: None,
            side: None,
            panel: None,
            terminal: None,
            status: None,
            terminal_strip: None,
            panel_drag: false,
            fields: Fields::default(),
            field_drag: None,
            dialog_drag: false,
            tab_press: None,
            overlay_bar: None,
            pieces: overlay::Pieces::default(),
            menu_at: None,
            #[cfg(test)]
            turns: 0,
            poke,
            shut_down: false,
            md: HashMap::new(),
            md_x: HashMap::new(),
            md_drag: None,
            img: Default::default(),
            img_drag: None,
            tab_scroll: HashMap::new(),
            tab_hover: None,
            tab_bar_hover: None,
            tab_reveal: std::collections::HashSet::new(),
            shade_anim: HashMap::new(),
            scroll_anim: HashMap::new(),
            tab_active: HashMap::new(),
            tab_widths: HashMap::new(),
            system_mono: None,
            font: None,
            pending_title: None,
            blink: true,
            pointer: MousePointer::Default,
            pointer_set: false,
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
        self.sync_tab_reveal();
        if let Some(title) = self.app.take_title() {
            self.pending_title = Some(title);
            cx.notify();
        }
        if self.app.take_redraw() {
            cx.notify();
        }
        self.app.end_turn();
        self.poke.notify_one();
        // Not inside this window's update: the registry updates other windows (or this one).
        match self.app.take_window_request() {
            Some(WindowRequest::New) => cx.defer(windows::new_window),
            Some(WindowRequest::Quit) => cx.defer(windows::quit),
            Some(WindowRequest::Open(path)) => cx.defer(move |cx| windows::open_workspace(path, None, cx)),
            None => {}
        }
        if self.app.should_quit() {
            self.quit(cx);
        } else if !self.app.closing() {
            // A close this window was asked for was cancelled: the Quit walk stops here.
            windows::close_cancelled(cx.entity_id(), cx);
        }
    }

    /// Whether `shutdown` has run (the window is going away).
    pub fn is_shut_down(&self) -> bool {
        self.shut_down
    }

    /// Marks a group's tab strip for reveal when its active tab or its width changed (so an
    /// activated tab scrolls into view), and forgets groups that closed.
    fn sync_tab_reveal(&mut self) {
        let ids: Vec<GroupId> = self
            .app
            .groups
            .ids()
            .into_iter()
            .chain(self.app.terminals.ids())
            .collect();
        let mut active = HashMap::new();
        let mut widths = HashMap::new();
        for &id in &ids {
            // The active tab's index: the group itself, not a whole tab bar model per group.
            let Some(group) = self.app.groups.get(id).or_else(|| self.app.terminals.get(id)) else {
                continue;
            };
            let index = group.active;
            active.insert(id, index);
            let width = self
                .frame
                .as_ref()
                .and_then(|f| f.area.group(id))
                .map(|g| f32::from(g.bar.size.width))
                .or_else(|| {
                    self.terminal
                        .as_ref()
                        .and_then(|t| t.view.group(id))
                        .map(|g| f32::from(g.bar.size.width))
                });
            widths.insert(id, width);
            if self.tab_active.get(&id) != Some(&index) || self.tab_widths.get(&id) != Some(&width) {
                self.tab_reveal.insert(id);
            }
        }
        self.tab_active = active;
        self.tab_widths = widths;
        self.tab_scroll.retain(|id, _| ids.contains(id));
        self.shade_anim.retain(|id, _| ids.contains(id));
        self.scroll_anim.retain(|id, _| ids.contains(id));
    }

    /// The drop shade group `id` paints at `now` for the core's zone `target`: a new zone eases
    /// from where the shade is towards it over `style::DROP_ANIM_MS` (the first one appears in
    /// place, as does every one under the platform's reduced motion); `true` while it is moving.
    pub(crate) fn ease_shade(
        &mut self,
        id: GroupId,
        target: Option<Bounds<Pixels>>,
        now: std::time::Instant,
        reduce_motion: bool,
    ) -> (Option<Bounds<Pixels>>, bool) {
        let Some(to) = target else {
            self.shade_anim.remove(&id);
            return (None, false);
        };
        let anim = match self.shade_anim.get(&id) {
            Some(a) if a.to == to => *a,
            Some(a) if !reduce_motion => ShadeAnim {
                from: a.at(now).0,
                to,
                start: now,
            },
            _ => ShadeAnim {
                from: to,
                to,
                start: now,
            },
        };
        self.shade_anim.insert(id, anim);
        let (shade, moving) = anim.at(now);
        (Some(shade), moving)
    }

    /// The row group `id`'s text is drawn at for the model's scroll `target` (an absolute row)
    /// at `now`: `None` while it is at the target, else where it is on its way there. A
    /// target more than `style::SCROLL_ANIM_MIN_ROWS` from the last one eases over
    /// `style::SCROLL_ANIM_MS`, starting from where it is drawn now; the pointer's (`by_pointer`),
    /// another `key` (tab, edit, resize), `smooth_scrolling` off and the platform's reduced
    /// motion jump. `true` while it is moving.
    pub(crate) fn ease_scroll(
        &mut self,
        id: GroupId,
        key: u64,
        target: f64,
        by_pointer: bool,
        now: std::time::Instant,
        reduce_motion: bool,
    ) -> (Option<f64>, bool) {
        let enabled = self.app.settings.smooth_scrolling && !reduce_motion;
        let at = |to| ScrollAnim {
            key,
            from: to,
            to,
            start: now,
        };
        let anim = match self.scroll_anim.get(&id) {
            Some(a) if a.key == key && a.to == target => *a,
            Some(a)
                if a.key == key && enabled && !by_pointer && (target - a.to).abs() > style::SCROLL_ANIM_MIN_ROWS =>
            {
                ScrollAnim {
                    from: a.at(now).0,
                    to: target,
                    start: now,
                    key,
                }
            }
            _ => at(target),
        };
        self.scroll_anim.insert(id, anim);
        let (drawn, moving) = anim.at(now);
        (moving.then_some(drawn), moving)
    }

    /// Closes this window and shuts its app down (language servers, terminals) in the
    /// background; the program ends with its last window (`on_window_closed`).
    fn quit(&mut self, cx: &mut Context<Self>) {
        if self.shut_down {
            return;
        }
        let me = cx.entity();
        // Not inside this window's own update: close it once that has finished.
        cx.defer(move |cx| {
            let mine = cx
                .windows()
                .into_iter()
                .filter_map(|w| w.downcast::<Root>())
                .find(|w| w.entity(cx).is_ok_and(|root| root == me));
            if let Some(window) = mine {
                // The window goes at once; its `App` shuts down on the runtime meanwhile.
                let _ = window.update(cx, |root, window, cx| {
                    root.detach_shutdown(cx);
                    window.remove_window();
                });
            }
        });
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
        if self.shut_down {
            return;
        }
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
        self.pointer_set = true;
        if pointer != self.pointer {
            self.pointer = pointer;
            cx.notify();
        }
    }

    /// A mouse move with no button held is starting its dispatch (the editor element's capture
    /// listener): once every handler has run, a move no surface claimed (an Explorer row, the
    /// side panel's blank space, a gap between items) gets the normal arrow, so the I-beam or a
    /// resize arrow never stays behind on a surface that sets no shape of its own.
    pub(crate) fn watch_pointer(&mut self, cx: &mut Context<Self>) {
        self.pointer_set = false;
        let this = cx.entity().downgrade();
        cx.defer(move |cx| {
            _ = this.update(cx, |root, cx| {
                if !root.pointer_set {
                    root.set_pointer_shape(MousePointer::Default, cx);
                }
            });
        });
    }

    /// `App::shutdown`, once, blocking: the program's end (`on_app_quit`), where nothing is left
    /// to freeze. A closed window's shutdown is `detach_shutdown`.
    pub fn shutdown(&mut self) {
        if !std::mem::replace(&mut self.shut_down, true)
            && let Some(mut app) = self.app.0.take()
        {
            tokio::runtime::Handle::current().block_on(app.shutdown());
        }
    }

    /// The window is closing: the `App` moves into a task that shuts it down
    /// (servers, terminals, session, backups) while the UI goes on (`windows::detach_shutdown`;
    /// the program's end finishes it if it hasn't). Once: later calls and `shutdown` do nothing. The `Root`
    /// must not be used afterwards (its loops stop on `is_shut_down`).
    fn detach_shutdown(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.shut_down, true) {
            return;
        }
        if let Some(mut app) = self.app.0.take() {
            windows::detach_shutdown(Box::pin(async move { app.shutdown().await }), cx);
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
            if self.tab_press.is_some() && self.app.tab_drag_info().is_none() {
                // Esc (or a key that ended it) cleared the drag: drop the press and the copy.
                self.tab_press = None;
                self.set_pointer_shape(MousePointer::Default, cx);
            }
            self.turn(cx);
            cx.stop_propagation();
        }
    }

    /// The pointer at `position` (window pixels) over the editor. `clicks` is the platform's
    /// click count for a press (its double-click interval and distance).
    pub fn pointer(
        &mut self,
        what: Pointer,
        position: Point<Pixels>,
        modifiers: Modifiers,
        clicks: u8,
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
        // A tab press whose release was never seen (the pointer left the window) or that a key
        // ended (Esc): end the drag without moving anything, so the next press starts clean. A
        // plain move with no button means the release went unseen.
        if self.tab_press.is_some() {
            let lost = what == Pointer::Moved || matches!(what, Pointer::Down | Pointer::Right | Pointer::Middle);
            if lost && self.app.tab_drag_info().is_some() {
                let up = MouseAction::new(PointerKind::Up(Button::Left), 0);
                self.app
                    .workspace_mouse(MouseTarget::Nothing, DragPoint::Tab(None), up, None);
            }
            if lost || self.app.tab_drag_info().is_none() {
                self.tab_press = None;
            }
        }
        let Some(frame) = self.frame.clone() else {
            return;
        };
        if matches!(what, Pointer::Down | Pointer::Right | Pointer::Middle) {
            window.focus(&self.focus, cx);
        }
        if self.markdown_pointer(what, position, &modifiers, &frame, cx) {
            return;
        }
        if self.image_pointer(what, position, &frame, cx) {
            return;
        }
        let (kind, click_count) = match what {
            Pointer::Down => (PointerKind::Down(Button::Left), clicks),
            Pointer::Drag => (
                PointerKind::Move {
                    button: Some(Button::Left),
                },
                0,
            ),
            Pointer::Moved => (PointerKind::Move { button: None }, 0),
            Pointer::Up => (PointerKind::Up(Button::Left), 0),
            Pointer::Right => (PointerKind::Down(Button::Right), clicks),
            Pointer::Middle => (PointerKind::Down(Button::Middle), clicks),
        };
        // Over (or dragging in) a find input: where in its text the pointer is.
        let field = self.app.find_dragging();
        let field_at = field.map(|f| self.field_offset(f, position));
        let mut action = MouseAction::new(kind, click_count);
        action.modifiers = keys::modifiers(&modifiers);
        let target = self.target_at(&frame, position);
        let mut drag_point = self.drag_point_at(&frame, position, field_at, window);
        if let Some(press) = &mut self.tab_press {
            press.at = position;
        }
        match what {
            // Before the threshold the press is still only a click: the core's drop target
            // stays where it was (nowhere), so no marker or shade moves.
            Pointer::Drag => {
                let threshold = style::DRAG_THRESHOLD;
                if let Some(press) = &mut self.tab_press {
                    if !press.lifted {
                        let (dx, dy) = (position.x - press.start.x, position.y - press.start.y);
                        press.lifted =
                            f32::from(dx) * f32::from(dx) + f32::from(dy) * f32::from(dy) >= threshold * threshold;
                    }
                    if !press.lifted {
                        drag_point = DragPoint::Tab(None);
                    }
                }
            }
            // A release that never lifted is a click: the tab stays where it was.
            Pointer::Up => {
                if let Some(press) = self.tab_press.take()
                    && !press.lifted
                {
                    drag_point = DragPoint::Tab(None);
                }
            }
            _ => {}
        }
        self.note_tab_hover(position, cx);
        self.set_pointer(&target, cx);
        let fallback = self.group_under(&frame, position);
        self.app.workspace_mouse(target, drag_point, action, fallback);
        if what == Pointer::Down && self.app.tab_drag_info().is_some() {
            // The tab activated and armed the core's drag on the press; remember where, so only a
            // move past the threshold lets it start.
            if let Some(tab) = self.tab_under(position) {
                self.arm_tab_press(position, tab);
            }
        }
        if self.tab_press.as_ref().is_some_and(|p| p.lifted) {
            // The copy follows the pointer and the drop marker moves: a frame per move.
            self.set_pointer_shape(MousePointer::Named("grabbing"), cx);
            cx.notify();
        }
        if what == Pointer::Right {
            // A tab's menu opens just below the tab; the others at the pointer.
            let tab = self.tab_under(position);
            self.menu_at = self.app.context_menu.is_some().then(|| match tab {
                Some(t) => point(t.bounds.origin.x, t.bounds.origin.y + t.bounds.size.height),
                None => position,
            });
        }
        self.turn(cx);
    }

    /// A press on something the side panel or the activity bar drew (`target`, from the
    /// element's own handler), with the platform's click count.
    pub fn side_down(
        &mut self,
        target: MouseTarget,
        position: Point<Pixels>,
        modifiers: Modifiers,
        clicks: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        self.side_event(PointerKind::Down(Button::Left), clicks, target, position, modifiers, cx);
    }

    /// A right press on a side row (`target`): the app opens the row's menu when it has one, and
    /// the pixel the press was at places it.
    pub fn side_context(
        &mut self,
        target: MouseTarget,
        position: Point<Pixels>,
        modifiers: Modifiers,
        clicks: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        self.side_event(
            PointerKind::Down(Button::Right),
            clicks,
            target,
            position,
            modifiers,
            cx,
        );
        self.menu_at = self.app.context_menu.is_some().then_some(position);
        cx.notify();
    }

    /// A press on a side list's scroll bar track at `position`: `top` and `len` are the track's.
    #[allow(clippy::too_many_arguments)]
    pub fn side_bar_down(
        &mut self,
        target: ScrollTarget,
        top: Pixels,
        len: u16,
        position: Point<Pixels>,
        clicks: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let along = f32::from(position.y - top).clamp(0., f32::from(len)) as u16;
        if let Some(bar) = self.app.side_bar_point(target, along, len) {
            self.side_down(
                MouseTarget::ScrollBar(bar),
                position,
                Modifiers::default(),
                clicks,
                window,
                cx,
            );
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
    pub fn menu_event(&mut self, kind: PointerKind, clicks: u8, item: Option<usize>, cx: &mut Context<Self>) {
        // A menu, its items too, has the normal arrow (no hand anywhere).
        self.set_pointer_shape(MousePointer::Default, cx);
        let action = MouseAction::new(kind, clicks);
        self.app
            .side_mouse(MouseTarget::ContextMenu { item }, SidePoint::default(), action);
        if !matches!(kind, PointerKind::Move { .. }) || self.app.redraw_pending() {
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
        clicks: u8,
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
        self.side_down(target, position, modifiers, clicks, window, cx);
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
        let action = MouseAction::new(PointerKind::Move { button: None }, 0);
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
            Pointer::Drag => PointerKind::Move {
                button: Some(Button::Left),
            },
            Pointer::Moved => PointerKind::Move { button: None },
            Pointer::Up => PointerKind::Up(Button::Left),
        };
        let target = state.layout.target_at(position, &state);
        self.side_event(kind, 0, target, position, modifiers, cx);
    }

    fn side_event(
        &mut self,
        kind: PointerKind,
        clicks: u8,
        target: MouseTarget,
        position: Point<Pixels>,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let pointer = self.app.pointer_for(&target);
        self.set_pointer_shape(pointer, cx);
        let Some(state) = self.side else {
            // Only the activity bar is there.
            let mut action = MouseAction::new(kind, clicks);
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
            if kind == PointerKind::Up(Button::Left) {
                self.field_drag = None;
            }
        }
        let mut action = MouseAction::new(kind, clicks);
        action.modifiers = keys::modifiers(&modifiers);
        self.app.side_mouse(target, point, action);
        self.turn(cx);
    }

    /// The wheel over the side panel: `dx` columns and `dy` rows in lines (positive: content down).
    pub fn side_wheel(&mut self, dx: f32, dy: f32, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.note_input();
        let Some(state) = self.side else {
            return;
        };
        let target = state.layout.target_at(position, &state);
        let action = MouseAction::new(PointerKind::Wheel { x: -dx, y: -dy }, 0);
        self.app.side_mouse(target, SidePoint::default(), action);
        self.turn(cx);
    }

    /// A pointer event over the bottom panel, resolved from `self.panel`: presses, a move (the
    /// scroll bar's hover) and, while a drag started there, its moves and release.
    pub fn panel_event(
        &mut self,
        kind: PointerKind,
        clicks: u8,
        position: Point<Pixels>,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.panel.clone() else {
            return;
        };
        // The terminal area's border band reaches into the panel's bottom edge: it is the
        // terminal area's (its press starts the border drag).
        if !self.panel_drag && self.terminal.as_ref().is_some_and(|t| t.border.contains(&position)) {
            self.terminal_event(kind, clicks, position, modifiers, window, cx);
            return;
        }
        if matches!(kind, PointerKind::Down(_)) {
            window.focus(&self.focus, cx);
        }
        let (x, y) = state.local_cell(position);
        let target = self.app.panel_target(&state.view, x, y);
        self.set_pointer(&target, cx);
        let point = self.panel_point(&state, x, y);
        let mut action = MouseAction::new(kind, clicks);
        action.modifiers = keys::modifiers(&modifiers);
        self.app.panel_mouse(target, point, action);
        if matches!(kind, PointerKind::Down(_)) {
            self.panel_drag = self.app.panel_dragging();
        }
        if !matches!(kind, PointerKind::Move { .. }) || self.app.redraw_pending() {
            self.turn(cx);
        }
    }

    /// A pointer event over the status bar, resolved from `self.status`: a press on one of its
    /// items goes to the shared `MouseTarget::Status*` handlers through `status_mouse` (a move is
    /// for the bar's hover).
    pub fn status_event(
        &mut self,
        kind: PointerKind,
        clicks: u8,
        position: Point<Pixels>,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.status.clone() else {
            return;
        };
        if matches!(kind, PointerKind::Down(_)) {
            window.focus(&self.focus, cx);
        }
        let (x, y) = state.local_cell(position);
        let target = self.app.status_target(&state.view, x, y);
        self.set_pointer(&target, cx);
        let mut action = MouseAction::new(kind, clicks);
        action.modifiers = keys::modifiers(&modifiers);
        self.app.status_mouse(target, action);
        if !matches!(kind, PointerKind::Move { .. }) || self.app.redraw_pending() {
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
            Pointer::Drag => PointerKind::Move {
                button: Some(Button::Left),
            },
            Pointer::Up => PointerKind::Up(Button::Left),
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
        let mut action = MouseAction::new(kind, 0);
        action.modifiers = keys::modifiers(&modifiers);
        self.app.panel_mouse(target, point, action);
        if what == Pointer::Up {
            self.panel_drag = false;
        }
        self.turn(cx);
    }

    /// The wheel over the bottom panel: `dx` columns and `dy` rows in lines (positive: content
    /// down).
    pub fn panel_wheel(&mut self, dx: f32, dy: f32, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.note_input();
        let Some(state) = self.panel.clone() else {
            return;
        };
        let (x, y) = state.local_cell(position);
        let target = self.app.panel_target(&state.view, x, y);
        let point = self.panel_point(&state, x, y);
        let action = MouseAction::new(PointerKind::Wheel { x: -dx, y: -dy }, 0);
        self.app.panel_mouse(target, point, action);
        self.turn(cx);
    }

    /// A pointer event over the terminal area, resolved from `self.terminal`: presses and a move
    /// (the scroll bar's hover). A drag's moves and release arrive through `pointer`.
    pub fn terminal_event(
        &mut self,
        kind: PointerKind,
        clicks: u8,
        position: Point<Pixels>,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = self.terminal.clone() else {
            return;
        };
        if matches!(kind, PointerKind::Down(_)) {
            window.focus(&self.focus, cx);
        }
        let target = crate::terminal::target(&mut self.app, &state, position);
        self.note_tab_hover(position, cx);
        self.set_pointer(&target, cx);
        let mut action = MouseAction::new(kind, clicks);
        action.modifiers = keys::modifiers(&modifiers);
        let fallback = state.view.group_at(position).map(|g| g.id);
        self.app.workspace_mouse(target, DragPoint::None, action, fallback);
        if kind == PointerKind::Down(Button::Left)
            && self.app.tab_drag_info().is_some()
            && let Some(tab) = self.tab_under(position)
        {
            // A terminal-area tab press arms the same 4 px gate as the editor's: without this a
            // pixel of shake would send a real drop, with no copy and no Esc / lost-release path.
            self.arm_tab_press(position, tab);
        }
        if !matches!(kind, PointerKind::Move { .. }) || self.app.redraw_pending() {
            self.turn(cx);
        }
    }

    /// A press on an editor popup part, resolved by the popup's own element: it goes through
    /// `mouse_on`, which closes the other popups and applies the row / link / peek button.
    pub fn popup_press(&mut self, target: MouseTarget, clicks: u8, cx: &mut Context<Self>) {
        self.note_input();
        self.app.request_redraw();
        let action = MouseAction::new(PointerKind::Down(Button::Left), clicks);
        self.app.mouse_on(target, action);
        self.turn(cx);
    }

    /// A release over an editor popup with no drag in progress: the popup's (a release that
    /// reached the text under it would close it). A drag's release (a selection that began in
    /// the text) is left to the editor: `false`.
    pub fn popup_release(&mut self, target: MouseTarget, cx: &mut Context<Self>) -> bool {
        if self.app.dragging().is_some() {
            return false;
        }
        let action = MouseAction::new(PointerKind::Up(Button::Left), 0);
        self.app.mouse_on(target, action);
        if self.app.redraw_pending() {
            self.turn(cx);
        }
        true
    }

    /// The pointer moving over an editor popup: the popup is the target under it (the TUI's hit
    /// map), so a mouse-rest hover stays open while the pointer is on it. A move that changed
    /// nothing (the same row under it) needs no turn.
    pub fn popup_move(&mut self, target: MouseTarget, cx: &mut Context<Self>) {
        self.note_input();
        let action = MouseAction::new(PointerKind::Move { button: None }, 0);
        self.app.mouse_on(target.clone(), action);
        self.set_pointer_shape(self.app.pointer_for(&target), cx);
        if self.app.redraw_pending() {
            self.turn(cx);
        }
    }

    /// The wheel over an editor popup.
    pub fn popup_wheel(&mut self, target: MouseTarget, dx: f32, dy: f32, cx: &mut Context<Self>) {
        self.note_input();
        self.app.request_redraw();
        let action = MouseAction::new(PointerKind::Wheel { x: -dx, y: -dy }, 0);
        self.app.mouse_on(target, action);
        self.turn(cx);
    }

    /// A press on a find widget part, resolved by the widget's own element.
    pub fn find_press(&mut self, part: FindPart, shift: bool, clicks: u8, cx: &mut Context<Self>) {
        let mut action = MouseAction::new(PointerKind::Down(Button::Left), clicks);
        if shift {
            action.modifiers |= jed::gui::crossterm::event::KeyModifiers::SHIFT;
        }
        self.note_input();
        self.app.request_redraw();
        self.app.mouse_on(
            MouseTarget::Find {
                part,
                under: Box::new(MouseTarget::Nothing),
            },
            action,
        );
        let pointer = match part {
            FindPart::Input(..) => MousePointer::Text,
            _ => MousePointer::Default,
        };
        self.set_pointer_shape(pointer, cx);
        self.turn(cx);
    }

    /// The wheel over the terminal area: `dx` columns and `dy` rows in lines (positive: content
    /// down).
    pub fn terminal_wheel(&mut self, dx: f32, dy: f32, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.note_input();
        let Some(state) = self.terminal.clone() else {
            return;
        };
        if self.wheel_strip(dx, dy, position, cx) {
            return;
        }
        let target = crate::terminal::target(&mut self.app, &state, position);
        let action = MouseAction::new(PointerKind::Wheel { x: -dx, y: -dy }, 0);
        self.app.workspace_mouse(target, DragPoint::None, action, None);
        self.turn(cx);
    }

    /// What the pointer at `position` is over: the terminal area's hit, else the editor's.
    fn target_at(&mut self, frame: &Frame, position: Point<Pixels>) -> MouseTarget {
        // The terminal area's border band reaches into the element above it, as a divider's does.
        if let Some(t) = &self.terminal
            && (t.bounds.contains(&position) || t.border.contains(&position))
        {
            return crate::terminal::target(&mut self.app, t, position);
        }
        frame.target(&mut self.app, position)
    }

    /// The group whose content holds `position` (either area), for a press on nothing.
    fn group_under(&self, frame: &Frame, position: Point<Pixels>) -> Option<GroupId> {
        if let Some(t) = &self.terminal
            && t.bounds.contains(&position)
            && let Some(g) = t.view.group_at(position)
        {
            return Some(g.id);
        }
        frame.area.group_at(position).map(|g| g.id)
    }

    /// The group whose tab bar holds `position`: the terminal area's (when the pointer is in it),
    /// else the editor's, as each laid them out last.
    fn bar_at(&self, position: Point<Pixels>) -> Option<&GroupGeom> {
        let terminal = self
            .terminal
            .as_ref()
            .filter(|t| t.bounds.contains(&position))
            .map(|t| t.view.groups.as_slice());
        let editor = self.frame.as_ref().map(|f| f.area.groups.as_slice());
        terminal
            .into_iter()
            .chain(editor)
            .flatten()
            .find(|g| g.bar.contains(&position))
    }

    /// The tab under `position` (either area).
    fn tab_under(&self, position: Point<Pixels>) -> Option<TabGeom> {
        self.bar_at(position)
            .and_then(|g| g.tabs.iter().find(|t| t.bounds.contains(&position)).cloned())
    }

    /// Arms the 4 px drag gate on a tab press: the copy (wearing the active tab's colours, since
    /// the press activates it) and the threshold, Esc and lost-release cleanup all start here.
    /// Both the editor's and the terminal area's tab presses come through it.
    fn arm_tab_press(&mut self, position: Point<Pixels>, mut tab: TabGeom) {
        tab.active = true;
        self.tab_press = Some(TabPress {
            start: position,
            grab: position - tab.bounds.origin,
            tab,
            at: position,
            lifted: false,
        });
    }

    /// Whether a tab press is held (armed or lifted): the editor element then forwards every
    /// move, wherever it is, so one with no button held ends a drag whose release went unseen.
    pub(crate) fn tab_pressed(&self) -> bool {
        self.tab_press.is_some()
    }

    /// Whether a tab press has moved past the drag threshold (the copy is following the pointer).
    #[cfg(test)]
    pub(crate) fn tab_lifted(&self) -> bool {
        self.tab_press.as_ref().is_some_and(|p| p.lifted)
    }

    /// Records the tab (and the bar) the pointer is over, asking for a frame when it changed.
    fn note_tab_hover(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let (bar, hover) = match self.bar_at(position) {
            Some(g) => (
                Some(g.id),
                g.tabs
                    .iter()
                    .find(|t| t.bounds.contains(&position))
                    .map(|t| (g.id, t.index)),
            ),
            None => (None, None),
        };
        if bar != self.tab_bar_hover || hover != self.tab_hover {
            self.tab_bar_hover = bar;
            self.tab_hover = hover;
            cx.notify();
        }
    }

    /// The wheel over a tab bar (either area) moves its strip sideways in pixels: a positive
    /// delta is the content moving down / right, so the strip follows it towards the earlier tabs
    /// (VS Code's direction). `false` when `position` is over no bar.
    fn wheel_strip(&mut self, dx: f32, dy: f32, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some((id, scroll, max_scroll)) = self.bar_at(position).map(|g| (g.id, g.scroll, g.max_scroll)) else {
            return false;
        };
        let step = -(dx + dy) * style::TAB_WHEEL_STEP;
        self.tab_scroll.insert(id, (scroll + step).clamp(0., max_scroll));
        cx.notify();
        self.turn(cx);
        true
    }

    /// What the drag in progress needs from `position`, resolved in pixels: a divider's ratio, a
    /// scroll bar's thumb, a tab drop target, or a content point through the core.
    fn drag_point_at(
        &mut self,
        frame: &Frame,
        position: Point<Pixels>,
        field_at: Option<usize>,
        window: &Window,
    ) -> DragPoint {
        if self.app.mouse_taken() {
            return DragPoint::None;
        }
        let Some(drag) = self.app.dragging() else {
            return DragPoint::None;
        };
        match drag {
            Drag::Divider(id) => {
                let divider = frame.area.dividers.iter().find(|d| d.id == *id).or_else(|| {
                    self.terminal
                        .as_ref()
                        .and_then(|t| t.view.dividers.iter().find(|d| d.id == *id))
                });
                let Some(d) = divider else {
                    return DragPoint::None;
                };
                let (pos, start, len) = match d.id.dir {
                    jed::gui::SplitDir::Right => (position.x, d.parent.origin.x, d.parent.size.width),
                    jed::gui::SplitDir::Down => (position.y, d.parent.origin.y, d.parent.size.height),
                };
                let avail = (len - px(style::SASH_WIDTH)).max(px(1.));
                DragPoint::Divider(((pos - start) / avail).clamp(0., 1.))
            }
            Drag::ScrollBar { target, .. } => self.scrollbar_point(frame, *target, position),
            Drag::Field(_) => DragPoint::Field(field_at.unwrap_or(0)),
            Drag::Tab(_) => self.tab_drag_point(frame, position),
            Drag::Text { .. } | Drag::AddedText { .. } | Drag::Column => {
                let id = self.app.groups.active;
                match frame.area.group(id) {
                    Some(g) => {
                        let (col, row) = frame.drag_cell(g, position);
                        self.app.content_drag_point(id, frame.layouts.get(id), col, row)
                    }
                    None => DragPoint::None,
                }
            }
            Drag::Diff(id) | Drag::Hex(id) => match frame.area.group(*id) {
                Some(g) => {
                    let (col, row) = frame.drag_cell(g, position);
                    let id = *id;
                    self.app.content_drag_point(id, frame.layouts.get(id), col, row)
                }
                None => DragPoint::None,
            },
            Drag::Terminal { run, .. } | Drag::Report { run } => {
                let Some(id) = self.app.shell_group(*run) else {
                    return DragPoint::None;
                };
                if let Some(g) = frame.area.group(id) {
                    let (col, row) = frame.drag_cell(g, position);
                    self.app.content_drag_point(id, frame.layouts.get(id), col, row)
                } else if let Some(t) = &self.terminal
                    && let Some(g) = t.view.group(id)
                {
                    let (col, row) = g.drag_cell(&t.metrics, position, t.layouts.get(id));
                    self.app.content_drag_point(id, t.layouts.get(id), col, row)
                } else {
                    DragPoint::None
                }
            }
            Drag::TerminalBorder => {
                let rows =
                    (f32::from(window.viewport_size().height) / f32::from(frame.metrics.line_height)).floor() as u16;
                let row = frame.window_cell_at(position).1.clamp(0, i32::from(u16::MAX)) as u16;
                DragPoint::TerminalBorder {
                    row,
                    bottom: rows.saturating_sub(1),
                }
            }
            _ => DragPoint::None,
        }
    }

    /// The pointer along a scroll bar's track: the group's content cell under it, through the
    /// core's `content_drag_point`.
    fn scrollbar_point(&mut self, frame: &Frame, target: ScrollTarget, position: Point<Pixels>) -> DragPoint {
        let group = match target {
            ScrollTarget::Group(g) | ScrollTarget::Columns(g) => g,
            _ => return DragPoint::None,
        };
        if let Some(g) = frame.area.group(group) {
            // A pixel bar: the pointer along the track in pixels.
            if let Some((top, len, _)) = frame.px_track(g, target) {
                return DragPoint::ScrollBar {
                    along: f32::from(position.y - top) as i32,
                    len: len as u16,
                };
            }
            let (col, row) = frame.content_cell(g, position);
            self.app.content_drag_point(group, frame.layouts.get(group), col, row)
        } else if let Some(t) = &self.terminal
            && let Some(g) = t.view.group(group)
        {
            let (col, row) = g.content_cell(&t.metrics, position);
            self.app.content_drag_point(group, t.layouts.get(group), col, row)
        } else {
            DragPoint::None
        }
    }

    /// Where a dragged tab would land, from the pixel layout: a gap in a bar, or a group's
    /// content (its edge band a split, its centre a move). `can_dock` filters the terminal area.
    fn tab_drag_point(&self, frame: &Frame, position: Point<Pixels>) -> DragPoint {
        let Some((from, shell)) = self.app.tab_drag_info() else {
            return DragPoint::None;
        };
        // The hidden terminal area's strip (the band its shade is painted in): a shell dropped
        // there shows the area and lands in it.
        if shell && !self.app.ui.terminal_visible && self.terminal_strip.is_some_and(|band| band.contains(&position)) {
            return DragPoint::Tab(Some(TabDrop::TerminalStrip));
        }
        // A bar: the gap between the tabs whose midpoints fall either side of the pointer.
        if let Some(g) = self.bar_at(position) {
            let target = TabDrop::TabBar {
                group: g.id,
                index: g.gap_at(position.x),
            };
            return DragPoint::Tab(can_dock(from, g.id, shell).then_some(target));
        }
        // A group's content: the edge band splits, the centre moves the tab in.
        let groups = frame
            .area
            .groups
            .iter()
            .chain(self.terminal.iter().flat_map(|t| t.view.groups.iter()));
        for g in groups {
            if !g.rect.contains(&position) {
                continue;
            }
            if !can_dock(from, g.id, shell) {
                return DragPoint::Tab(None);
            }
            return DragPoint::Tab(Some(TabDrop::Editor {
                group: g.id,
                side: edge_side(g, position),
            }));
        }
        DragPoint::Tab(None)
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
    fn markdown_wheel(&mut self, dy: f32, position: Point<Pixels>, modifiers: Modifiers, frame: &Frame) -> bool {
        if self.app.mouse_taken() || self.app.context_menu.is_some() {
            return false;
        }
        let Some((g, area)) = markdown_group_at(frame, position) else {
            return false;
        };
        let Some(lay) = self.md.get(&g).cloned() else {
            return true;
        };
        let step = frame.metrics.line_height * dy;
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

    /// A pinch over the editor: zooms an image under the pointer.
    pub fn pinch(&mut self, delta: f32, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.note_input();
        let Some(frame) = self.frame.clone() else {
            return;
        };
        if self.image_pinch(delta, position, &frame) {
            self.turn(cx);
        }
    }

    /// The wheel over the editor: `dx` columns and `dy` rows in lines (positive: content down).
    pub fn wheel(&mut self, dx: f32, dy: f32, position: Point<Pixels>, modifiers: Modifiers, cx: &mut Context<Self>) {
        self.note_input();
        let Some(frame) = self.frame.clone() else {
            return;
        };
        if self.markdown_wheel(dy, position, modifiers, &frame) {
            self.turn(cx);
            return;
        }
        if self.image_wheel(dx, dy, position, modifiers, &frame) {
            self.turn(cx);
            return;
        }
        if self.wheel_strip(dx, dy, position, cx) {
            return;
        }
        let target = self.target_at(&frame, position);
        let mut action = MouseAction::new(PointerKind::Wheel { x: -dx, y: -dy }, 0);
        action.modifiers = keys::modifiers(&modifiers);
        self.app.workspace_mouse(target, DragPoint::None, action, None);
        self.turn(cx);
    }
}

impl Root {
    /// The open overlays as children of `row`: each the app's content laid out in pixels here,
    /// the cheat sheet and the Keyboard Shortcuts view over `editor` (the editor element's
    /// bounds in the window) and the palette over the window.
    fn overlays(
        &mut self,
        mut row: gpui::Div,
        editor: gpui::Bounds<Pixels>,
        size: gpui::Size<Pixels>,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let ui = overlay::Ui::of(window);
        let live = self.app.prompt.is_none();
        let window_px = gpui::Bounds::new(Point::default(), size);
        self.overlay_bar = None;
        let hint = self.app.palette.as_ref().is_some_and(|p| p.hint.is_some());
        if let Some(v) = self.app.palette_view(overlay::palette_rows(size.height, hint)) {
            row = row.child(overlay::palette(
                &self.app.theme,
                &v,
                &ui,
                &self.fields,
                &self.pieces,
                live,
                window_px,
                cx,
            ));
        }
        let cheat_rows = overlay::cheat_rows(editor.size.height);
        if let Some(v) = self
            .app
            .cheat_sheet_view(overlay::cheat_columns(editor.size.width), cheat_rows)
        {
            let shown = v.columns.iter().map(|c| c.lines.len()).max().unwrap_or(0);
            let thumb = self
                .app
                .side_bar(ScrollTarget::CheatSheet, (shown as f32 * crate::style::UI_ROW_H) as u16);
            let (el, geom) = overlay::cheat_sheet(
                &self.app.theme,
                &v,
                thumb,
                &ui,
                &self.pieces,
                editor,
                window_px,
                live,
                cx,
            );
            self.overlay_bar = Some(geom);
            row = row.child(el);
        }
        let keys_rows = overlay::keys_rows(editor.size.height);
        if let Some(v) = self.app.keys_pane(keys_rows) {
            let thumb = self
                .app
                .side_bar(ScrollTarget::Keys, (keys_rows as f32 * crate::style::UI_ROW_H) as u16);
            let (el, geom) = overlay::keys_view(
                &self.app.theme,
                &v,
                thumb,
                &ui,
                &self.pieces,
                editor,
                window_px,
                live,
                cx,
            );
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
        self.pieces.borrow_mut().clear();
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
            let (panel, state) = side::side_panel(self, layout, window, cx);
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
        // A tab tooltip over a terminal-area tab, placed from the last terminal layout before it
        // is cleared for the new frame (the editor element places its own groups' tooltips).
        let terminal_tip = self.terminal.as_ref().and_then(|t| {
            let shown = self.app.tab_tip.shown.as_ref()?;
            let g = t.view.group(shown.group)?;
            let tab = g.tabs.iter().find(|tab| tab.index == shown.index)?;
            let y = if self.app.settings.tabs_at_bottom {
                g.bar.origin.y - px(crate::style::UI_ROW_H)
            } else {
                g.bar.origin.y + g.bar.size.height
            };
            Some((point(tab.bounds.origin.x, y), shown.text.clone()))
        });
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
        // The band the hidden area would take: the column's bottom (below the panel when it is
        // shown, as the TUI's strip is), across the column (right of the side panel: the editor
        // element's left edge) and above the status bar. A shell drag is hit-tested against the
        // same pixels the shade below is painted at.
        self.terminal_strip = self.app.terminal_strip(cells.0, column_rows).map(|strip| {
            let left = self.frame.as_ref().map_or(px(0.), |f| f.origin.x);
            let height = metrics.line_height * f32::from(strip.height);
            let bottom = above.height;
            Bounds::new(
                point(left, bottom - height),
                gpui::size((size.width - left).max(px(0.)), height),
            )
        });
        // The hidden area's strip, shaded while a shell tab's drag targets it.
        if let Some(strip) = self.app.terminal_strip_shade(cells.0, column_rows) {
            column = column.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(metrics.line_height * f32::from(strip.height))
                    .bg(crate::editor::drop_shade_color(&self.app.theme)),
            );
        }
        let row = row.child(column);
        // The editor element's bounds, from the sizes the row and the column above lay it out
        // with: right of the activity bar and the side panel, above the bottom panel and the
        // terminal area.
        let editor_left = px(side::ACTIVITY_W) + layout.map_or(px(0.), |l| l.width);
        let editor_px = gpui::Bounds::new(
            point(editor_left, px(0.)),
            gpui::size(
                (size.width - editor_left).max(px(0.)),
                (above.height - metrics.line_height * f32::from(panel_rows + terminal_rows)).max(px(0.)),
            ),
        );
        let row = self.overlays(row, editor_px, size, window, cx);
        let row = match terminal_tip {
            Some((at, text)) => {
                let ui = overlay::Ui::of(window);
                let (fg, bg) = side::colors(
                    &self.app.theme,
                    &["editorHoverWidget.background", "editorHoverWidget.foreground"],
                );
                row.child(
                    side::painted(
                        div()
                            .absolute()
                            .left(at.x)
                            .top(at.y)
                            .px(px(style::TAB_TIP_PAD))
                            .h(px(crate::style::UI_ROW_H))
                            .flex()
                            .items_center()
                            .whitespace_nowrap()
                            .child(text),
                        (fg, bg),
                    )
                    .font(ui.font.clone())
                    .text_size(ui.size)
                    .line_height(ui.line_height),
                )
            }
            None => row,
        };
        let row = match self.app.dialog_view() {
            Some(view) => {
                let ui = overlay::Ui::of(window);
                let bounds = gpui::Bounds::new(Point::default(), size);
                row.child(dialog::dialog(
                    &self.app.theme,
                    &view,
                    &ui,
                    &self.fields,
                    &self.pieces,
                    bounds,
                    cx,
                ))
            }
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
        // While a tab drag is lifted past the threshold, a translucent copy of the tab follows
        // the pointer at the offset it was grabbed, over everything the chrome paints.
        let copy = match self.tab_press.clone().filter(|p| p.lifted) {
            Some(press) => {
                let theme = &self.app.theme;
                let style = theme.neutral(if press.tab.active { "tab.active" } else { "tab.inactive" });
                let bg = style.bg.map_or_else(Hsla::default, crate::editor::hsla);
                let fg = style.fg.map_or_else(Hsla::default, crate::editor::hsla);
                let dim = theme.neutral("tab.groupNumber").fg.map_or(fg, crate::editor::hsla);
                let crate::editor::TabFont { font, size } = crate::editor::TabFont::of(window);
                let at = press.at - press.grab;
                let mut copy = div()
                    .absolute()
                    .left(at.x)
                    .top(at.y)
                    .w(press.tab.bounds.size.width)
                    .h(press.tab.bounds.size.height)
                    .flex()
                    .flex_row()
                    .items_center()
                    .overflow_hidden()
                    .px(px(style::TAB_PAD))
                    .gap(px(style::TAB_GAP))
                    .bg(bg)
                    .opacity(style::DRAG_COPY_ALPHA)
                    .font(font)
                    .text_size(size)
                    .child(
                        div()
                            .flex_none()
                            .text_color(dim)
                            .child(style::kind_glyph(press.tab.kind)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_color(fg)
                            .child(press.tab.label.clone()),
                    );
                if let Some(desc) = &press.tab.description {
                    copy = copy.child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .text_color(dim)
                            .child(desc.clone()),
                    );
                }
                Some(copy)
            }
            None => None,
        };
        let mut root_el = root_el.child(row).child(
            div()
                .w_full()
                .flex_none()
                .h(metrics.line_height)
                .child(StatusElement::new(cx.entity())),
        );
        // Last, so the copy is over the chrome, the overlays and the status bar.
        if let Some(copy) = copy {
            root_el = root_el.child(copy);
        }
        root_el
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
        let Ok(Some(mut deadline)) = this.update(cx, |root, _| (!root.shut_down).then(|| root.app.deadline())) else {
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
            if root.shut_down {
                return;
            }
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

/// The window's `App`; moved out when the window closes (`detach_shutdown`), after which the
/// `Root` is only waiting to be dropped and nothing touches the app.
pub struct AppSlot(Option<App>);

impl std::ops::Deref for AppSlot {
    type Target = App;
    fn deref(&self) -> &App {
        self.0.as_ref().expect("the window's app was moved out by its close")
    }
}

impl std::ops::DerefMut for AppSlot {
    fn deref_mut(&mut self) -> &mut App {
        self.0.as_mut().expect("the window's app was moved out by its close")
    }
}

/// The editor area (window pixels) of group `g` when it shows a Markdown preview.
fn markdown_area(frame: &Frame, g: GroupId) -> Option<Bounds<Pixels>> {
    let geom = frame.area.group(g)?;
    (geom.content == jed::gui::GroupContent::Markdown).then_some(geom.rect)
}

/// The group whose Markdown preview is under `position`, and its area.
fn markdown_group_at(frame: &Frame, position: Point<Pixels>) -> Option<(GroupId, Bounds<Pixels>)> {
    frame.area.groups.iter().find_map(|g| {
        (g.content == jed::gui::GroupContent::Markdown && g.rect.contains(&position)).then_some((g.id, g.rect))
    })
}

/// Which edge of `g`'s content the point is in (VS Code's outer third), or `None` for the
/// centre. An edge whose dimension can't hold two minimum groups is no edge at all.
fn edge_side(g: &GroupGeom, p: Point<Pixels>) -> Option<DropSide> {
    let (w, m) = (g.rect.size.width, g.rect.size.height);
    let (x, y) = (p.x - g.rect.origin.x, p.y - g.rect.origin.y);
    let horizontal = w > px(2. * style::MIN_GROUP_W);
    let vertical = m > px(2. * style::MIN_GROUP_H);
    let (bw, bh) = (w / 3., m / 3.);
    [
        (DropSide::Left, x, horizontal, bw),
        (DropSide::Right, w - x, horizontal, bw),
        (DropSide::Up, y, vertical, bh),
        (DropSide::Down, m - y, vertical, bh),
    ]
    .into_iter()
    .filter(|&(_, distance, fits, band)| fits && distance <= band)
    .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
    .map(|(side, ..)| side)
}
