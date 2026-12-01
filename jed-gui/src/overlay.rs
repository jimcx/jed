//! The palette, the cheat sheet and the Keyboard Shortcuts view, native gpui: the neutral views
//! (`jed::gui::PaletteView`, `CheatView`, `KeysPane`, in window cells from the app) as elements
//! over the window at the cells' pixels, above everything but the prompt (`deferred`). Each is a
//! backdrop that takes every press and the wheel (a press outside the box is the overlay's
//! `Outside`, which closes it as in the TUI) holding the box, whose pieces press as the targets
//! the TUI resolves (an input, a row, a bar). The palette's input is a `FieldElement`. While a
//! prompt is up the backdrop has no handlers: the prompt swallows the mouse.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point,
    StatefulInteractiveElement, Styled, deferred, div, px,
};
use jed::gui::{
    Button, CheatLine, CheatView, KeysPane, LabelRun, MouseTarget, OverlayPart, PalettePart, PaletteView, PointerKind,
    Rect, ScrollTarget, SideBar, Theme,
};

use crate::editor::{Metrics, scroll_lines};
use crate::field::{FieldColors, FieldElement, FieldKey, Fields};
use crate::root::Root;
use crate::side::{BarGeom, colors, painted, thumb_element};

/// Which overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Palette,
    Cheat,
    Keys,
}

impl Kind {
    /// The target for a press on `part` of a bar or box of this overlay (the palette has no
    /// bar: its parts are `Inside`).
    fn target(self, part: OverlayPart) -> MouseTarget {
        match self {
            Kind::Keys => MouseTarget::Keys(part),
            _ => MouseTarget::CheatSheet(part),
        }
    }
}

/// Cells to pixels.
struct Cells<'a> {
    m: &'a Metrics,
    theme: &'a Theme,
    live: bool,
}

impl Cells<'_> {
    /// An absolutely placed div over the cells `r`.
    fn at(&self, r: Rect) -> gpui::Div {
        let m = self.m;
        div()
            .absolute()
            .left(m.advance * f32::from(r.x))
            .top(m.line_height * f32::from(r.y))
            .w(m.advance * f32::from(r.width))
            .h(m.line_height * f32::from(r.height))
    }

    /// A div `x` cells from the left and `y` rows from the top of its parent, `w` cells wide.
    fn spot(&self, x: usize, y: usize, w: usize) -> gpui::Div {
        let m = self.m;
        div()
            .absolute()
            .left(m.advance * x as f32)
            .top(m.line_height * y as f32)
            .w(m.advance * w as f32)
            .h(m.line_height)
            .overflow_hidden()
            .whitespace_nowrap()
    }
}

/// An overlay's backdrop over the whole window: it takes presses (`Outside`) and the wheel when
/// `live`. `boxed` and the bar sit in it.
fn backdrop(
    id: &'static str,
    kind: Kind,
    live: bool,
    m: &Metrics,
    cx: &mut Context<Root>,
) -> gpui::Stateful<gpui::Div> {
    let mut el = div().id(id).absolute().inset_0().occlude();
    if live {
        for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
            el = el.on_mouse_down(
                button,
                cx.listener(move |root, ev: &gpui::MouseDownEvent, _w, cx| {
                    root.overlay_press(
                        kind,
                        Part::Outside,
                        ev.position,
                        ev.modifiers.shift,
                        ev.click_count as u8,
                        cx,
                    );
                    cx.stop_propagation();
                }),
            );
        }
        el = wheel(el, kind, m, cx);
    }
    el
}

/// The wheel handler on `el`.
fn wheel<E: InteractiveElement + StatefulInteractiveElement>(
    el: E,
    kind: Kind,
    m: &Metrics,
    cx: &mut Context<Root>,
) -> E {
    let line = m.line_height;
    let advance = m.advance;
    el.on_scroll(cx.listener(move |root, ev: &gpui::ScrollEvent, _w, cx| {
        let (dx, dy) = scroll_lines(ev.delta, advance, line);
        root.overlay_wheel(kind, dx, dy, cx);
        cx.stop_propagation();
    }))
}

/// What a press landed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Outside,
    Inside,
    /// The palette's input (the offset comes from the painted field).
    Input,
    /// A list row, by its index in the model.
    Row(usize),
}

impl Part {
    /// The target for overlay `kind`; `offset` is the input's text offset.
    pub fn target(self, kind: Kind, offset: usize) -> MouseTarget {
        match kind {
            Kind::Palette => MouseTarget::Palette(match self {
                Part::Outside => PalettePart::Outside,
                Part::Inside => PalettePart::Inside,
                Part::Input => PalettePart::Input(offset),
                Part::Row(i) => PalettePart::Row(i),
            }),
            _ => kind.target(match self {
                Part::Outside => OverlayPart::Outside,
                Part::Row(i) => OverlayPart::Row(i),
                _ => OverlayPart::Inside,
            }),
        }
    }
}

/// A box over cells `r`: occluding, its own presses swallowed (a press on its padding is
/// `Inside`) and the wheel scrolling.
fn boxed(cells: &Cells, r: Rect, id: &'static str, kind: Kind, cx: &mut Context<Root>) -> gpui::Stateful<gpui::Div> {
    let (m, live) = (cells.m, cells.live);
    let base = colors(cells.theme, &["dialog"]);
    let border = colors(cells.theme, &["dialog", "dialog.border"]).0;
    let mut el = painted(cells.at(r).id(id).occlude(), base)
        .font(m.font.clone())
        .text_size(m.font_size)
        .line_height(m.line_height)
        .child(div().absolute().inset_0().border_1().border_color(border));
    if live {
        el = el.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, ev: &gpui::MouseDownEvent, _w, cx| {
                root.overlay_press(
                    kind,
                    Part::Inside,
                    ev.position,
                    ev.modifiers.shift,
                    ev.click_count as u8,
                    cx,
                );
                cx.stop_propagation();
            }),
        );
        el = wheel(el, kind, m, cx);
    }
    el.on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
}

/// A title over a box's top border.
fn title(cells: &Cells, theme: &Theme, text: &str) -> gpui::Div {
    cells
        .spot(2, 0, text.chars().count())
        .text_color(colors(theme, &["dialog"]).0)
        .child(text.to_string())
}

/// A run of text in the colours `keys` patch over the dialog's.
fn runs(theme: &Theme, runs: &[LabelRun], plain: &[&str], hit: &[&str]) -> gpui::Div {
    let mut el = div().flex().flex_row().flex_none();
    for r in runs {
        let c = colors(theme, if r.hit { hit } else { plain });
        el = el.child(painted(div().flex_none().whitespace_nowrap(), c).child(r.text.clone()));
    }
    el
}

/// The palette over the window.
pub fn palette(
    theme: &Theme,
    v: &PaletteView,
    m: &Metrics,
    fields: &Fields,
    live: bool,
    cx: &mut Context<Root>,
) -> AnyElement {
    let cells = Cells { m, theme, live };
    let input_colors = colors(theme, &["dialog", "dialog.input"]);
    let dim = colors(theme, &["dialog", "palette.detail"]).0;
    let field_colors = FieldColors {
        fg: input_colors.0,
        bg: input_colors.1,
        selection: colors(theme, &["dialog", "dialog.input", "editor.selection"]).1,
        placeholder: dim,
    };
    let mut b = boxed(&cells, v.rect, "palette", Kind::Palette, cx);
    // The input row, full width inside the border; a press places the caret.
    let mut input = painted(
        cells.spot(1, 1, usize::from(v.rect.width.saturating_sub(2))),
        input_colors,
    )
    .id("palette-input")
    .flex()
    .items_center()
    .cursor_text();
    input = input.child(
        div().flex_1().child(
            FieldElement::new(v.field.clone(), v.placeholder, field_colors, true)
                .register(fields.clone(), FieldKey::Palette),
        ),
    );
    if live {
        input = input.on_mouse_down(
            MouseButton::Left,
            cx.listener(|root, ev: &gpui::MouseDownEvent, _w, cx| {
                root.overlay_press(
                    Kind::Palette,
                    Part::Input,
                    ev.position,
                    ev.modifiers.shift,
                    ev.click_count as u8,
                    cx,
                );
                cx.stop_propagation();
            }),
        );
    }
    b = b.child(input);
    let mut y = 2;
    if let Some(hint) = &v.hint {
        b = b.child(
            cells
                .spot(1, y, usize::from(v.rect.width.saturating_sub(2)))
                .text_color(dim)
                .pl(m.advance)
                .child(hint.clone()),
        );
        y += 1;
    }
    let inner_w = usize::from(v.rect.width.saturating_sub(2));
    for (i, row) in v.rows.iter().enumerate() {
        let [plain, hit, detail, detail_hit] = if row.selected {
            [
                &["dialog", "list.active"][..],
                &["dialog", "list.active", "palette.highlight"],
                &["dialog", "list.active", "palette.detail"],
                &["dialog", "list.active", "palette.detail", "palette.highlight"],
            ]
        } else {
            [
                &["dialog"][..],
                &["dialog", "palette.highlight"],
                &["dialog", "palette.detail"],
                &["dialog", "palette.detail", "palette.highlight"],
            ]
        };
        let keys = detail;
        let mut left = div()
            .flex()
            .flex_row()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .pl(m.advance);
        left = left.child(runs(theme, &row.label, plain, hit));
        if !row.detail.is_empty() {
            let gap = painted(div().flex_none().whitespace_nowrap(), colors(theme, detail)).child("  ");
            left = left.child(gap).child(runs(theme, &row.detail, detail, detail_hit));
        }
        let mut line = painted(cells.spot(1, y + i, inner_w), colors(theme, plain))
            .id(("palette-row", row.index))
            .flex()
            .flex_row()
            .child(left);
        if let Some(k) = &row.keys {
            line = line
                .child(painted(div().flex_none().ml(m.advance).pr(m.advance), colors(theme, keys)).child(k.clone()));
        }
        if live {
            let index = row.index;
            line = line.cursor_pointer().on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, ev: &gpui::MouseDownEvent, _w, cx| {
                    root.overlay_press(
                        Kind::Palette,
                        Part::Row(index),
                        ev.position,
                        ev.modifiers.shift,
                        ev.click_count as u8,
                        cx,
                    );
                    cx.stop_propagation();
                }),
            );
        }
        b = b.child(line);
    }
    deferred(backdrop("palette-backdrop", Kind::Palette, live, m, cx).child(b))
        .with_priority(5)
        .into_any_element()
}

/// The scroll bar over the track cells `track`: the thumb of `bar` and the presses and moves
/// that resolve as `target`'s bar points. Its geometry is what the pointer's drags use.
fn bar(
    cells: &Cells,
    track: Rect,
    scroll: ScrollTarget,
    kind: Kind,
    bar: Option<SideBar>,
    cx: &mut Context<Root>,
) -> (AnyElement, BarGeom) {
    let m = cells.m;
    let top = m.line_height * f32::from(track.y);
    let len = (m.line_height * f32::from(track.height)).max(px(0.));
    let geom = BarGeom {
        target: scroll,
        top,
        len: f32::from(len) as u16,
    };
    let live = cells.live;
    let mut el = cells.at(track).id("overlay-bar");
    if let Some(bar) = bar {
        el = el.child(thumb_element(cells.theme, &bar));
    }
    if live {
        el = el
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, ev: &gpui::MouseDownEvent, _w, cx| {
                    root.overlay_bar_down(kind, geom, ev.position, ev.click_count as u8, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_move(cx.listener(move |root, ev: &gpui::MouseMoveEvent, _w, cx| {
                // A thumb drag in progress follows the pointer wherever it is, over the track
                // too: this deferred element sees the move before the editor's window listener
                // (the usual route to `Root::pointer`), so it sends the drag itself.
                if root.app.overlay_dragging() && ev.pressed_button == Some(MouseButton::Left) {
                    root.overlay_drag(crate::root::Pointer::Drag, ev.position, cx);
                } else {
                    root.overlay_bar_move(kind, geom, ev.position, cx);
                }
                cx.stop_propagation();
            }));
    }
    (el.into_any_element(), geom)
}

/// The cheat sheet over the editor area; the bar's geometry for drags.
pub fn cheat_sheet(
    theme: &Theme,
    v: &CheatView,
    thumb: Option<SideBar>,
    m: &Metrics,
    live: bool,
    cx: &mut Context<Root>,
) -> (AnyElement, BarGeom) {
    let cells = Cells { m, theme, live };
    let heading = colors(theme, &["dialog", "cheatSheet.heading"]);
    let key_colors = colors(theme, &["dialog", "dialog.key"]);
    let mut b = boxed(&cells, v.rect, "cheat-sheet", Kind::Cheat, cx);
    b = b.child(title(&cells, theme, "Keyboard Cheat Sheet "));
    // The columns clip left of the bar's track.
    let inner = Rect::new(1, 1, v.rect.width.saturating_sub(3), v.rect.height.saturating_sub(2));
    let mut content = cells.at(inner).overflow_hidden();
    for col in &v.columns {
        for (y, line) in col.lines.iter().enumerate() {
            content = match line {
                CheatLine::Header(t) => {
                    content.child(painted(cells.spot(col.x, y, t.chars().count() + 1), heading).child(t.clone()))
                }
                CheatLine::Row { key, title, key_width } => content
                    .child(painted(cells.spot(col.x, y, *key_width), key_colors).child(key.clone()))
                    .child(
                        cells
                            .spot(col.x + key_width + 2, y, title.chars().count() + 1)
                            .child(title.clone()),
                    ),
                CheatLine::Blank => content,
            };
        }
    }
    b = b.child(content);
    let (bar_el, geom) = bar(&cells, v.track, ScrollTarget::CheatSheet, Kind::Cheat, thumb, cx);
    let el = deferred(
        backdrop("cheat-backdrop", Kind::Cheat, live, m, cx)
            .child(b)
            .child(bar_el),
    )
    .with_priority(5)
    .into_any_element();
    (el, geom)
}

/// The Keyboard Shortcuts view over the editor area; the bar's geometry for drags.
pub fn keys_view(
    theme: &Theme,
    v: &KeysPane,
    thumb: Option<SideBar>,
    m: &Metrics,
    live: bool,
    cx: &mut Context<Root>,
) -> (AnyElement, BarGeom) {
    let cells = Cells { m, theme, live };
    let input = colors(theme, &["dialog", "dialog.input"]);
    let dim = colors(theme, &["dialog", "dialog.input", "palette.detail"]);
    let mut b = boxed(&cells, v.rect, "keys-view", Kind::Keys, cx);
    b = b.child(title(&cells, theme, "Keyboard Shortcuts "));
    // The search row.
    let width = usize::from(v.rect.width.saturating_sub(2));
    let prompt = "Search keybindings: ";
    let text = if v.record {
        painted(div().flex_none(), dim).child("Press key combination…")
    } else if v.query.is_empty() {
        painted(div().flex_none(), dim).child("type to filter by name or key")
    } else {
        painted(div().flex_none(), input).child(v.query.clone())
    };
    b = b.child(
        painted(cells.spot(1, 1, width), input).child(
            div()
                .flex()
                .flex_row()
                .pl(m.advance)
                .child(painted(div().flex_none(), dim).child(prompt))
                .child(text),
        ),
    );
    // The rows, relative to the box.
    let rel = |r: Rect| Rect::new(r.x - v.rect.x, r.y - v.rect.y, r.width, r.height);
    let rows = rel(v.rows_rect);
    let c = &v.columns;
    for (i, row) in v.rows.iter().enumerate() {
        let row_colors: &[&str] = if row.selected {
            &["dialog", "list.active"]
        } else {
            &["dialog"]
        };
        let with = |extra: &'static str| -> (gpui::Hsla, Option<gpui::Hsla>) {
            let mut keys = row_colors.to_vec();
            keys.push(extra);
            colors(theme, &keys)
        };
        let mut line = painted(
            cells
                .at(Rect::new(rows.x, rows.y + i as u16, rows.width, 1))
                .id(("keys-row", row.index)),
            colors(theme, row_colors),
        );
        let cell = |x: u16, w: usize| cells.spot(usize::from(x), 0, w);
        line = line
            .child(painted(cell(1, c.key_w), with("dialog.key")).child(row.key.clone()))
            .child(cell(c.title_x, c.title_w).child(row.title.clone()));
        if c.context_w > 0 {
            line =
                line.child(painted(cell(c.context_x, c.context_w), with("palette.detail")).child(row.context.clone()));
        }
        if c.source_w > 0 {
            line = line.child(painted(cell(c.source_x, c.source_w), with("palette.detail")).child(row.source.clone()));
        }
        if live {
            let index = row.index;
            line = line.cursor_pointer().on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, ev: &gpui::MouseDownEvent, _w, cx| {
                    root.overlay_press(
                        Kind::Keys,
                        Part::Row(index),
                        ev.position,
                        ev.modifiers.shift,
                        ev.click_count as u8,
                        cx,
                    );
                    cx.stop_propagation();
                }),
            );
        }
        b = b.child(line);
    }
    if v.rows.is_empty() {
        b = b.child(
            cells
                .spot(usize::from(rows.x) + 1, usize::from(rows.y), usize::from(rows.width))
                .text_color(colors(theme, &["dialog", "palette.detail"]).0)
                .child("No matching keybindings"),
        );
    }
    let (bar_el, geom) = bar(&cells, v.track, ScrollTarget::Keys, Kind::Keys, thumb, cx);
    let el = deferred(
        backdrop("keys-backdrop", Kind::Keys, live, m, cx)
            .child(b)
            .child(bar_el),
    )
    .with_priority(5)
    .into_any_element();
    (el, geom)
}

impl Root {
    /// The wheel over an overlay: `dx` columns and `dy` rows in lines (positive: content down).
    pub fn overlay_wheel(&mut self, kind: Kind, dx: f32, dy: f32, cx: &mut Context<Self>) {
        self.note_input();
        let action = jed::gui::MouseAction::new(
            PointerKind::Wheel {
                x: dx,
                y: -dy,
                unit: jed::gui::WheelUnit::Lines,
            },
            0,
        );
        self.app
            .overlay_pointer(Part::Inside.target(kind, 0), jed::gui::SidePoint::default(), action);
        self.turn(cx);
    }

    /// A press at `position` on `part` of overlay `kind`, with the platform's click count.
    pub fn overlay_press(
        &mut self,
        kind: Kind,
        part: Part,
        position: Point<Pixels>,
        shift: bool,
        clicks: u8,
        cx: &mut Context<Self>,
    ) {
        let offset = if part == Part::Input {
            self.field_offset(FieldKey::Palette, position)
        } else {
            0
        };
        let mut action = jed::gui::MouseAction::new(PointerKind::Down(Button::Left), clicks);
        if shift {
            action.modifiers |= jed::gui::crossterm::event::KeyModifiers::SHIFT;
        }
        self.app
            .overlay_pointer(part.target(kind, offset), jed::gui::SidePoint::default(), action);
        let pointer = if part == Part::Input {
            jed::gui::Pointer::Text
        } else {
            jed::gui::Pointer::Named("pointer")
        };
        self.set_pointer_shape(pointer, cx);
        self.turn(cx);
    }

    /// A press on an overlay's bar track at `position`.
    pub fn overlay_bar_down(
        &mut self,
        kind: Kind,
        geom: BarGeom,
        position: Point<Pixels>,
        clicks: u8,
        cx: &mut Context<Self>,
    ) {
        self.overlay_bar = Some(geom);
        let along = f32::from(position.y - geom.top).clamp(0., f32::from(geom.len)) as u16;
        if let Some(bar) = self.app.side_bar_point(geom.target, along, geom.len) {
            let action = jed::gui::MouseAction::new(PointerKind::Down(Button::Left), clicks);
            self.app.overlay_pointer(
                kind.target(OverlayPart::Bar(bar)),
                jed::gui::SidePoint::default(),
                action,
            );
            self.set_pointer_shape(jed::gui::Pointer::Named("pointer"), cx);
            self.turn(cx);
        }
    }

    /// The pointer over an overlay's bar track (the thumb lights up on it).
    pub fn overlay_bar_move(&mut self, kind: Kind, geom: BarGeom, position: Point<Pixels>, cx: &mut Context<Self>) {
        let along = f32::from(position.y - geom.top).clamp(0., f32::from(geom.len)) as u16;
        if let Some(bar) = self.app.side_bar_point(geom.target, along, geom.len) {
            let action = jed::gui::MouseAction::new(PointerKind::Move { button: None }, 0);
            self.app.overlay_pointer(
                kind.target(OverlayPart::Bar(bar)),
                jed::gui::SidePoint::default(),
                action,
            );
            self.set_pointer_shape(jed::gui::Pointer::Named("pointer"), cx);
            if self.app.redraw_pending() {
                self.turn(cx);
            }
        }
    }

    /// The pointer while a drag that began on an overlay is held (an input's selection, a
    /// bar's thumb): its moves and the release go to the app wherever they are.
    pub fn overlay_drag(&mut self, what: crate::root::Pointer, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.note_input();
        use crate::root::Pointer;
        let kind = match what {
            Pointer::Drag => PointerKind::Move {
                button: Some(Button::Left),
            },
            Pointer::Up => PointerKind::Up(Button::Left),
            Pointer::Moved => PointerKind::Move { button: None },
            _ => return,
        };
        let Some(target) = self.app.overlay_drag_target() else {
            return;
        };
        let mut point = jed::gui::SidePoint {
            field: self.field_offset(FieldKey::Palette, position),
            ..Default::default()
        };
        if let Some(g) = self.overlay_bar {
            point.bar_along = f32::from(position.y - g.top) as i32;
            point.bar_len = g.len;
        }
        let action = jed::gui::MouseAction::new(kind, 0);
        self.app.overlay_pointer(target, point, action);
        self.turn(cx);
    }
}
