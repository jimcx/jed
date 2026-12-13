//! The palette, the cheat sheet and the Keyboard Shortcuts view, native gpui: the app's content
//! (`jed::gui::PaletteView`, `CheatView`, `KeysPane`: rows, pieces, the selected row, the fields
//! and the scroll) laid out in the UI font in pixels and sized here, above everything but the
//! prompt (`deferred`). Each is a backdrop that takes every press and the wheel (a press outside
//! the box is the overlay's `Outside`, which closes it as in the TUI) holding the box, whose
//! pieces press as the targets the TUI resolves (an input, a row, a bar). The palette's input is
//! a `FieldElement`. While a prompt is up the backdrop has no handlers: it swallows the mouse.
//! Their sizes, and how many rows / columns a box holds (`palette_rows`, `cheat_columns`, …,
//! what `Root` asks the app's content for), come from `style.rs`. Under test every overlay,
//! dialog, find and popup piece records where it was painted (`Piece`, `Root::pieces`), so the
//! tests press them at their pixels.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point, Styled,
    deferred, div, px,
};
use jed::gui::{
    Button, CheatLine, CheatView, FindField, KeysPane, LabelRun, MouseTarget, OverlayPart, PalettePart, PaletteView,
    PointerKind, ScrollTarget, SideBar, Theme,
};

use crate::editor::scroll_lines;
use crate::field::{FieldColors, FieldElement, FieldKey, Fields};
use crate::root::Root;
use crate::side::{BarGeom, colors, painted, thumb_element};
use crate::style;

/// The UI text style at a render site (the window's default, proportional font).
#[derive(Clone)]
pub struct Ui {
    pub font: gpui::Font,
    pub size: Pixels,
    pub line_height: Pixels,
}

impl Ui {
    pub fn of(window: &gpui::Window) -> Ui {
        let style = window.text_style();
        Ui {
            font: style.font(),
            size: style.font_size.to_pixels(window.rem_size()),
            line_height: style.line_height_in_pixels(window.rem_size()),
        }
    }

    /// The editor popups' text: this font at `style::POPUP_TEXT`, so a line fits a row (the
    /// window's default size and line height are taller than `UI_ROW_H`).
    pub fn popup(&self) -> Ui {
        let size = px(style::POPUP_TEXT);
        Ui {
            font: self.font.clone(),
            size,
            line_height: size * style::UI_LINE_HEIGHT,
        }
    }

    /// A div in the UI font.
    fn text(&self, el: gpui::Div) -> gpui::Div {
        el.font(self.font.clone())
            .text_size(self.size)
            .line_height(self.line_height)
    }

    /// One chrome row's height.
    pub fn row(&self) -> Pixels {
        px(style::UI_ROW_H)
    }
}

/// A painted piece of an overlay, the dialog, the find widget or a popup, by what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub enum Piece {
    Palette,
    PaletteInput,
    /// A palette row by its index in the list.
    PaletteRow(usize),
    Cheat,
    Keys,
    /// A Keyboard Shortcuts row by its index in the list.
    KeysRow(usize),
    Dialog,
    /// A dialog piece standing for a key: its line and its index in the line.
    DialogButton(usize, usize),
    DialogField,
    Find,
    FindInput(FindField),
    FindToggle(usize),
    Hover,
    HoverLink,
    Completion,
    /// A completion row by its index in the list.
    CompletionRow(usize),
    /// A completion row's label (its runs, without the mark and detail).
    CompletionLabel(usize),
    CodeActions,
    CodeActionRow(usize),
    CodeActionLabel(usize),
    Peek,
    PeekStage,
    PeekClose,
    TabTip,
}

/// Where the last frame painted each `Piece` (tests read it; filled only under test).
pub type Pieces = Rc<RefCell<Vec<(Piece, Bounds<Pixels>)>>>;

/// `el` recording its painted bounds as `piece` in `pieces` (`el` has no border: an absolute
/// child spans its parent's padding box).
pub fn record<E: ParentElement>(el: E, pieces: &Pieces, piece: Piece) -> E {
    recorder(el, pieces, piece, 0.)
}

/// `el`, a box with a `BOX_BORDER` border, recording its painted bounds (border included).
pub fn record_box<E: ParentElement>(el: E, pieces: &Pieces, piece: Piece) -> E {
    recorder(el, pieces, piece, style::BOX_BORDER)
}

#[cfg(test)]
fn recorder<E: ParentElement>(el: E, pieces: &Pieces, piece: Piece, border: f32) -> E {
    let pieces = pieces.clone();
    el.child(
        gpui::canvas(
            move |bounds, _, _| pieces.borrow_mut().push((piece, bounds)),
            |_, _, _, _| {},
        )
        .absolute()
        .top(px(-border))
        .left(px(-border))
        .right(px(-border))
        .bottom(px(-border)),
    )
}

/// `el` as it is: only tests record where pieces were painted.
#[cfg(not(test))]
fn recorder<E>(el: E, _pieces: &Pieces, _piece: Piece, _border: f32) -> E {
    el
}

/// A box's height for `rows` rows `gap` apart, inside its padding and border.
pub fn box_height(rows: usize, gap: f32) -> Pixels {
    px(style::UI_ROW_H * rows as f32 + gap * rows.saturating_sub(1) as f32 + 2. * (style::BOX_PAD + style::BOX_BORDER))
}

/// How many rows `gap` apart fit in `room` inside a box's padding and border.
fn rows_in(room: Pixels, gap: f32) -> usize {
    let inner = f32::from(room) - 2. * (style::BOX_PAD + style::BOX_BORDER) + gap;
    (inner / (style::UI_ROW_H + gap)).floor().max(0.) as usize
}

/// How many list rows the palette shows in a window `height` tall, under its input (and its hint
/// row when it has one): what its box holds between `PALETTE_TOP` and the margin, between 1 and
/// `PALETTE_ROWS`.
pub fn palette_rows(height: Pixels, hint: bool) -> u16 {
    let room = height - px(style::PALETTE_TOP + style::PALETTE_MARGIN);
    let list = rows_in(room, style::BOX_ROW_GAP).saturating_sub(1 + usize::from(hint));
    (list.min(usize::from(jed::gui::PALETTE_ROWS)) as u16).max(1)
}

/// The cheat sheet's box width over an editor area `width` wide.
fn cheat_width(width: Pixels) -> Pixels {
    px(style::CHEAT_W).min(width)
}

/// How many `CHEAT_COL_W` columns the cheat sheet's box holds over an editor area `width` wide
/// (inside its padding and border, clear of its bar), at least 1.
pub fn cheat_columns(width: Pixels) -> usize {
    let inner = f32::from(cheat_width(width)) - 2. * (style::BOX_PAD + style::BOX_BORDER) - style::OVERLAY_LIST_PR
        + style::CHEAT_COL_GAP;
    ((inner / (style::CHEAT_COL_W + style::CHEAT_COL_GAP)).floor() as usize).max(1)
}

/// How many lines the cheat sheet shows over an editor area `height` tall (under its title row),
/// at least 1.
pub fn cheat_rows(height: Pixels) -> usize {
    rows_in(height, 0.).saturating_sub(1).max(1)
}

/// How many rows the Keyboard Shortcuts view lists over an editor area `height` tall (under its
/// title, search and blank rows), at least 1.
pub fn keys_rows(height: Pixels) -> usize {
    rows_in(height, 0.).saturating_sub(3).max(1)
}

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

/// An overlay's backdrop over `bounds`: it takes presses (`Outside`) and the wheel when `live`.
fn backdrop(
    id: &'static str,
    kind: Kind,
    live: bool,
    ui: &Ui,
    bounds: Bounds<Pixels>,
    cx: &mut Context<Root>,
) -> gpui::Stateful<gpui::Div> {
    let mut el = div()
        .id(id)
        .absolute()
        .left(bounds.origin.x)
        .top(bounds.origin.y)
        .w(bounds.size.width)
        .h(bounds.size.height)
        .occlude();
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
        el = wheel(el, kind, ui, cx);
    }
    el
}

/// The wheel handler on `el`.
fn wheel<E: InteractiveElement>(el: E, kind: Kind, ui: &Ui, cx: &mut Context<Root>) -> E {
    // Overlay rows are `UI_ROW_H`, not the font's line height.
    let (advance, line) = (ui.size, ui.row());
    el.on_scroll(cx.listener(move |root, ev: &gpui::ScrollEvent, _w, cx| {
        let (dx, dy) = scroll_lines(ev.delta, advance, line, root.app.settings.mouse_wheel_scroll_lines);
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

/// A box in the UI font: its fill, a 1 px border and rounded corners.
fn boxed(ui: &Ui, fill: (gpui::Hsla, Option<gpui::Hsla>), border: gpui::Hsla) -> gpui::Div {
    ui.text(painted(
        div()
            .occlude()
            .rounded(px(style::BOX_RADIUS))
            .border_1()
            .border_color(border)
            // A press on the box's padding is the box's: it does not reach the backdrop.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation()),
        fill,
    ))
}

/// A run of text in the colours `keys` patch over the dialog's base.
fn runs(theme: &Theme, runs: &[LabelRun], plain: &[&str], hit: &[&str]) -> gpui::Div {
    let mut el = div().flex().flex_row().flex_none().min_w_0();
    for r in runs {
        let c = colors(theme, if r.hit { hit } else { plain });
        el = el.child(painted(div().flex_none().whitespace_nowrap(), c).child(r.text.clone()));
    }
    el
}

/// A row of a box: `UI_ROW_H` tall, its content centred, padded and rounded.
fn box_row(el: gpui::Div) -> gpui::Div {
    el.h(px(style::UI_ROW_H))
        .flex()
        .items_center()
        .px(px(style::ROW_PAD))
        .rounded(px(style::ROW_RADIUS))
}

/// The palette over the window.
#[allow(clippy::too_many_arguments)]
pub fn palette(
    theme: &Theme,
    v: &PaletteView,
    ui: &Ui,
    fields: &Fields,
    pieces: &Pieces,
    live: bool,
    window: Bounds<Pixels>,
    cx: &mut Context<Root>,
) -> AnyElement {
    let base = colors(theme, &["dialog"]);
    let border = colors(theme, &["dialog", "dialog.border"]).0;
    let input_colors = colors(theme, &["dialog", "dialog.input"]);
    let dim = colors(theme, &["dialog", "palette.detail"]).0;
    let field_colors = FieldColors {
        fg: input_colors.0,
        bg: input_colors.1,
        selection: colors(theme, &["dialog", "dialog.input", "editor.selection"]).1,
        placeholder: dim,
    };
    let mut b = boxed(ui, base, border)
        .w(px(style::PALETTE_W))
        .max_w_full()
        .flex()
        .flex_col()
        .p(px(style::BOX_PAD))
        .gap(px(style::BOX_ROW_GAP));
    b = record_box(b, pieces, Piece::Palette);
    // The input row; a press places the caret.
    let mut input = painted(box_row(div()).id("palette-input").cursor_text(), input_colors).child(
        div().flex_1().min_w_0().child(
            FieldElement::new(v.field.clone(), v.placeholder, field_colors, true)
                .register(fields.clone(), FieldKey::Palette),
        ),
    );
    input = record(input, pieces, Piece::PaletteInput);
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
    if let Some(hint) = &v.hint {
        b = b.child(box_row(div()).text_color(dim).child(hint.clone()));
    }
    // A pixel wheel's partly scrolled first row: the rows sit that far up inside a clipped
    // area one row shorter (the view has one more row below).
    let shifted = v.frac > 0.;
    let shown = v.rows.len() - usize::from(shifted);
    let mut list = div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(style::BOX_ROW_GAP))
        .relative()
        .top(px(-v.frac * (style::UI_ROW_H + style::BOX_ROW_GAP)));
    for row in &v.rows {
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
        let mut left = div()
            .flex()
            .flex_row()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .items_center();
        if let Some((glyph, key)) = row.icon {
            let icon: &[&str] = if row.selected {
                &["dialog", "list.active", key]
            } else {
                &["dialog", key]
            };
            left = left
                .child(painted(div().flex_none().whitespace_nowrap(), colors(theme, icon)).child(format!("{glyph} ")));
        }
        left = left.child(runs(theme, &row.label, plain, hit));
        if !row.detail.is_empty() {
            let gap = painted(div().flex_none().whitespace_nowrap(), colors(theme, detail)).child("  ");
            left = left.child(gap).child(runs(theme, &row.detail, detail, detail_hit));
        }
        let mut line = painted(
            box_row(div()).id(("palette-row", row.index)).flex_row(),
            colors(theme, plain),
        )
        .child(left);
        if let Some(k) = &row.keys {
            line = line.child(
                painted(
                    div().flex_none().ml_auto().pl(px(style::PALETTE_KEYS_GAP)),
                    colors(theme, detail),
                )
                .child(k.clone()),
            );
        }
        line = record(line, pieces, Piece::PaletteRow(row.index));
        if live {
            let index = row.index;
            line = line.on_mouse_down(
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
        list = list.child(line);
    }
    if shifted {
        let clip = box_height(shown, style::BOX_ROW_GAP) - px(2. * (style::BOX_PAD + style::BOX_BORDER));
        b = b.child(div().flex_none().h(clip).overflow_hidden().child(list));
    } else {
        b = b.child(list);
    }
    if live {
        // The box's own occluding hitbox blocks the backdrop's wheel: it scrolls too.
        b = wheel(b, Kind::Palette, ui, cx);
    }
    let outer = div()
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .items_center()
        .pt(px(style::PALETTE_TOP))
        .px(px(style::PALETTE_MARGIN));
    deferred(backdrop("palette-backdrop", Kind::Palette, live, ui, window, cx).child(outer.child(b)))
        .with_priority(5)
        .into_any_element()
}

/// The scroll bar over a `[top, top + len)` pixel track at `x`: the thumb of `bar` and the
/// presses and moves that resolve as `target`'s bar points. Its geometry is what the pointer's
/// drags use.
#[allow(clippy::too_many_arguments)]
fn bar(
    theme: &Theme,
    x: Pixels,
    top: Pixels,
    len: Pixels,
    scroll: ScrollTarget,
    kind: Kind,
    bar: Option<SideBar>,
    live: bool,
    cx: &mut Context<Root>,
) -> (AnyElement, BarGeom) {
    let geom = BarGeom {
        target: scroll,
        x,
        top,
        len: f32::from(len.max(px(0.))) as u16,
    };
    let mut el = div()
        .id("overlay-bar")
        .absolute()
        .left(x)
        .top(top)
        .w(px(style::OVERLAY_BAR_W))
        .h(len);
    if let Some(bar) = bar {
        el = el.child(thumb_element(theme, &bar));
    }
    if live {
        el = el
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

/// A cheat sheet line's pixels, in a `CHEAT_COL_W` column.
fn cheat_line(theme: &Theme, line: &CheatLine, ui: &Ui) -> gpui::Div {
    match line {
        CheatLine::Header(t) => ui
            .text(div().h(ui.row()).flex().items_center())
            .text_color(colors(theme, &["dialog", "cheatSheet.heading"]).0)
            .child(t.clone()),
        CheatLine::Row { key, title, .. } => ui
            .text(
                div()
                    .h(ui.row())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(style::CHEAT_KEY_GAP)),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(colors(theme, &["dialog", "dialog.key"]).0)
                    .child(key.clone()),
            )
            .child(div().flex_1().min_w_0().truncate().child(title.clone())),
        CheatLine::Blank => div().h(ui.row()),
    }
}

/// The cheat sheet centred over the editor `area`; the bar's geometry for drags.
#[allow(clippy::too_many_arguments)]
pub fn cheat_sheet(
    theme: &Theme,
    v: &CheatView,
    thumb: Option<SideBar>,
    ui: &Ui,
    pieces: &Pieces,
    area: Bounds<Pixels>,
    backdrop_bounds: Bounds<Pixels>,
    live: bool,
    cx: &mut Context<Root>,
) -> (AnyElement, BarGeom) {
    let base = colors(theme, &["dialog"]);
    let border = colors(theme, &["dialog", "dialog.border"]).0;
    // A pixel wheel's partly scrolled first line: the lines sit that far up (one more is below).
    let shifted = v.frac > 0.;
    let visible = v.columns.iter().map(|c| c.lines.len()).max().unwrap_or(0) - usize::from(shifted);
    let title_h = ui.row();
    let width = cheat_width(area.size.width);
    let height = box_height(1 + visible, 0.).min(area.size.height);
    let x = area.origin.x + (area.size.width - width) / 2.;
    let y = area.origin.y + (area.size.height - height) / 2.;
    let inset = px(style::BOX_PAD + style::BOX_BORDER);
    // The track runs down the box's own right edge, over its list (inside the box's padding).
    let track_x = x + width - px(style::OVERLAY_BAR_W);
    let track_top = y + inset + title_h;
    let track_len = (height - title_h - inset * 2.).max(px(0.));
    let mut b = boxed(ui, base, border)
        .absolute()
        .left(x)
        .top(y)
        .w(width)
        .h(height)
        .flex()
        .flex_col()
        .p(px(style::BOX_PAD))
        .overflow_hidden();
    b = record_box(b, pieces, Piece::Cheat);
    b = b.child(
        div()
            .h(title_h)
            .flex()
            .items_center()
            .text_color(colors(theme, &["dialog", "dialog.key"]).0)
            .child(v.title),
    );
    let mut columns = div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(style::CHEAT_COL_GAP))
        .overflow_hidden()
        .relative()
        .top(px(-v.frac * f32::from(ui.row())));
    for col in &v.columns {
        let mut c = div().flex().flex_col().flex_none().w(px(style::CHEAT_COL_W));
        for line in &col.lines {
            c = c.child(cheat_line(theme, line, ui));
        }
        columns = columns.child(c);
    }
    b = if shifted {
        b.child(
            div()
                .flex_none()
                .h(ui.row() * visible as f32)
                .overflow_hidden()
                .child(columns),
        )
    } else {
        b.child(columns)
    };
    if live {
        b = wheel(b, Kind::Cheat, ui, cx);
    }
    let (bar_el, geom) = bar(
        theme,
        track_x,
        track_top,
        track_len,
        ScrollTarget::CheatSheet,
        Kind::Cheat,
        thumb,
        live,
        cx,
    );
    let el = deferred(
        backdrop("cheat-backdrop", Kind::Cheat, live, ui, backdrop_bounds, cx)
            .child(b)
            .child(bar_el),
    )
    .with_priority(5)
    .into_any_element();
    (el, geom)
}

/// The Keyboard Shortcuts view filling the editor `area`; the bar's geometry for drags.
#[allow(clippy::too_many_arguments)]
pub fn keys_view(
    theme: &Theme,
    v: &KeysPane,
    thumb: Option<SideBar>,
    ui: &Ui,
    pieces: &Pieces,
    area: Bounds<Pixels>,
    backdrop_bounds: Bounds<Pixels>,
    live: bool,
    cx: &mut Context<Root>,
) -> (AnyElement, BarGeom) {
    let base = colors(theme, &["dialog"]);
    let border = colors(theme, &["dialog", "dialog.border"]).0;
    let input = colors(theme, &["dialog", "dialog.input"]);
    let dim = colors(theme, &["dialog", "dialog.input", "palette.detail"]).0;
    let title_h = ui.row();
    let inset = px(style::BOX_PAD + style::BOX_BORDER);
    // The list sits under the box's padding, the title, the search row and a blank row.
    let list_h = (area.size.height - title_h * 3. - inset * 2.).max(px(0.));
    let track_x = area.origin.x + area.size.width - px(style::OVERLAY_BAR_W);
    let track_top = area.origin.y + inset + title_h * 3.;
    let track_len = list_h;
    let mut b = boxed(ui, base, border)
        .absolute()
        .left(area.origin.x)
        .top(area.origin.y)
        .w(area.size.width)
        .h(area.size.height)
        .flex()
        .flex_col()
        .p(px(style::BOX_PAD))
        .overflow_hidden();
    b = record_box(b, pieces, Piece::Keys);
    b = b.child(
        div()
            .h(title_h)
            .flex()
            .items_center()
            .text_color(colors(theme, &["dialog", "dialog.key"]).0)
            .child(v.title),
    );
    let (search, hint) = v.search();
    let search = painted(div().flex_none(), if hint { (dim, input.1) } else { input }).child(search.to_string());
    b = b.child(
        box_row(div())
            .bg(input.1.unwrap_or(input.0))
            .text_color(dim)
            .child(div().flex().flex_row().child(v.prompt).child(search)),
    );
    b = b.child(div().h(title_h));
    let mut list = div()
        .flex()
        .flex_col()
        .h(list_h)
        .overflow_hidden()
        .pr(px(style::OVERLAY_LIST_PR));
    if v.rows.is_empty() {
        list = list.child(box_row(div()).text_color(dim).child(v.empty));
    }
    let mut rows = crate::side::shifted_rows(v.frac, f32::from(ui.row()));
    for row in &v.rows {
        let row_colors: &[&str] = if row.selected {
            &["dialog", "list.active"]
        } else {
            &["dialog"]
        };
        let mut line = painted(
            box_row(div())
                .id(("keys-row", row.index))
                .flex_row()
                .gap(px(style::KEYS_COL_GAP)),
            colors(theme, row_colors),
        );
        let with = |extra: &'static str| -> (gpui::Hsla, Option<gpui::Hsla>) {
            let mut keys = row_colors.to_vec();
            keys.push(extra);
            colors(theme, &keys)
        };
        let column = |w: f32| div().flex_none().w(px(w)).truncate();
        line = line
            .child(painted(column(style::KEYS_KEY_W), with("dialog.key")).child(row.key.clone()))
            .child(div().flex_1().min_w_0().truncate().child(row.title.clone()))
            .child(painted(column(style::KEYS_CONTEXT_W), with("palette.detail")).child(row.context.clone()))
            .child(painted(column(style::KEYS_SOURCE_W), with("palette.detail")).child(row.source.clone()));
        line = record(line, pieces, Piece::KeysRow(row.index));
        if live {
            let index = row.index;
            line = line.on_mouse_down(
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
        rows = rows.child(line);
    }
    b = b.child(list.child(rows));
    if live {
        b = wheel(b, Kind::Keys, ui, cx);
    }
    let (bar_el, geom) = bar(
        theme,
        track_x,
        track_top,
        track_len,
        ScrollTarget::Keys,
        Kind::Keys,
        thumb,
        live,
        cx,
    );
    let el = deferred(
        backdrop("keys-backdrop", Kind::Keys, live, ui, backdrop_bounds, cx)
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
        let action = jed::gui::MouseAction::new(PointerKind::Wheel { x: -dx, y: -dy }, 0);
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
            jed::gui::Pointer::Default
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
            self.set_pointer_shape(jed::gui::Pointer::Default, cx);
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
            self.set_pointer_shape(jed::gui::Pointer::Default, cx);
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
