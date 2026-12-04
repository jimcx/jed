//! The find / replace widget drawn natively over the active group's content: `jed::gui::FindView`
//! content (inputs, toggles, count and message) laid out in the UI font at the content's top
//! right, its inputs `FieldElement`s registering their text so a press or a drag in one maps to a
//! byte offset. Every part resolves its own `MouseTarget::Find` through the `Root`
//! (`PalettePart`-style), the same targets the TUI's hit map gives. `height` is the box's height,
//! which the editor element turns into the rows it pads the text by.

use gpui::{
    AnyElement, Bounds, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Styled, div, px,
};
use jed::gui::{FindField, FindPart, FindView, Theme};

use crate::field::{FieldColors, FieldElement, FieldKey, Fields};
use crate::overlay::{Piece, Pieces, Ui, box_height, record, record_box};
use crate::root::Root;
use crate::side::{colors, painted};
use crate::style;

/// The widget's height for `v`: its rows (the find row, the replace row, a message), the gaps
/// between them, its padding and border.
pub fn height(v: &FindView) -> Pixels {
    let rows = 1 + usize::from(v.replace_text.is_some()) + usize::from(v.error.is_some());
    box_height(rows, style::BOX_ROW_GAP)
}

/// An input's row: its fill and padding.
fn input_row(theme: &Theme, input: (gpui::Hsla, Option<gpui::Hsla>)) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .px(px(style::ROW_PAD))
        .rounded(px(style::ROW_RADIUS))
        .bg(input
            .1
            .unwrap_or_else(|| colors(theme, &["dialog"]).1.unwrap_or_default()))
}

/// The widget at the top right of the group's content `area`; `focused` is whether the widget
/// has the keyboard (the caret is drawn only then).
#[allow(clippy::too_many_arguments)]
pub fn find_widget(
    theme: &Theme,
    v: &FindView,
    focused: bool,
    ui: &Ui,
    fields: &Fields,
    pieces: &Pieces,
    area: Bounds<Pixels>,
    root: Entity<Root>,
    live: bool,
) -> AnyElement {
    let base = colors(theme, &["dialog"]);
    let dim = colors(theme, &["dialog", "palette.detail"]).0;
    let input = colors(theme, &["dialog", "dialog.input"]);
    let border = colors(theme, &["dialog", "dialog.border"]).0;
    let field_colors = FieldColors {
        fg: input.0,
        bg: input.1,
        selection: colors(theme, &["dialog", "dialog.input", "editor.selection"]).1,
        placeholder: dim,
    };
    let width = px(style::FIND_W)
        .min(area.size.width - px(style::FIND_EDGE))
        .max(px(style::FIND_MIN_W));
    let x = area.origin.x + area.size.width - width;
    let y = area.origin.y + px(style::FIND_TOP);
    // Opaque: a right or middle press on the widget does not reach the editor under it.
    let mut boxed = painted(
        crate::popups::opaque(div())
            .id("find-widget")
            .absolute()
            .left(x)
            .top(y)
            .w(width)
            .h(height(v))
            .rounded(px(style::BOX_RADIUS))
            .border_1()
            .border_color(border)
            .flex()
            .flex_col()
            .p(px(style::BOX_PAD))
            .gap(px(style::BOX_ROW_GAP)),
        base,
    )
    .font(ui.font.clone())
    .text_size(ui.size)
    .line_height(ui.line_height);
    boxed = record_box(boxed, pieces, Piece::Find);
    if live {
        // A press anywhere else on the widget gives its query the keys.
        let r = root.clone();
        boxed = boxed.on_mouse_down(MouseButton::Left, move |ev: &gpui::MouseDownEvent, _w, cx| {
            r.update(cx, |root, cx| {
                root.find_press(
                    FindPart::Row(FindField::Find),
                    ev.modifiers.shift,
                    ev.click_count as u8,
                    cx,
                );
                cx.stop_propagation();
            });
        });
    }
    // A press in an input: the caret goes where its painted text was hit.
    let input_press = |field: FindField| {
        let r = root.clone();
        move |ev: &gpui::MouseDownEvent, _w: &mut gpui::Window, cx: &mut gpui::App| {
            r.update(cx, |root, cx| {
                let offset = root.field_offset(FieldKey::Find(field), ev.position);
                root.find_press(
                    FindPart::Input(field, offset),
                    ev.modifiers.shift,
                    ev.click_count as u8,
                    cx,
                );
                cx.stop_propagation();
            });
        }
    };
    // The inputs and the toggles on the first row.
    let mut row = div()
        .h(ui.row())
        .flex()
        .flex_row()
        .items_center()
        .gap(px(style::FIND_PIECE_GAP));
    let mut field = input_row(theme, input).flex_1().min_w_0().h_full();
    field = record(field, pieces, Piece::FindInput(FindField::Find));
    if live {
        field = field.on_mouse_down(MouseButton::Left, input_press(FindField::Find));
    }
    let has_caret = focused && v.field == FindField::Find;
    row = row.child(
        field.cursor_text().child(
            div().flex_1().min_w_0().child(
                FieldElement::new(v.query_text.clone(), "Find", field_colors, has_caret)
                    .register(fields.clone(), FieldKey::Find(FindField::Find)),
            ),
        ),
    );
    for (i, t) in v.toggles.iter().enumerate() {
        let style = colors(theme, &["dialog", t.key]);
        let mut toggle = painted(
            div()
                .id(("find-toggle", i))
                .h(ui.row())
                .w(px(style::FIND_TOGGLE_W))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(style::ROW_RADIUS))
                .cursor_pointer(),
            style,
        )
        .child(t.label);
        toggle = record(toggle, pieces, Piece::FindToggle(i));
        if live {
            let r = root.clone();
            toggle = toggle.on_mouse_down(MouseButton::Left, move |ev: &gpui::MouseDownEvent, _w, cx| {
                r.update(cx, |root, cx| {
                    root.find_press(FindPart::Toggle(i), ev.modifiers.shift, ev.click_count as u8, cx);
                    cx.stop_propagation();
                });
            });
        }
        row = row.child(toggle);
    }
    row = row.child(
        div()
            .flex_none()
            .min_w(px(style::FIND_COUNT_MIN_W))
            .text_color(dim)
            .child(v.count.clone()),
    );
    boxed = boxed.child(row);
    if let Some(text) = &v.replace_text {
        let mut replace = input_row(theme, input).h(ui.row());
        let has_caret = focused && v.field == FindField::Replace;
        replace = replace.child(
            div().flex_1().min_w_0().child(
                FieldElement::new(text.clone(), "Replace", field_colors, has_caret)
                    .register(fields.clone(), FieldKey::Find(FindField::Replace)),
            ),
        );
        replace = record(replace, pieces, Piece::FindInput(FindField::Replace));
        if live {
            replace = replace.on_mouse_down(MouseButton::Left, input_press(FindField::Replace));
        }
        boxed = boxed.child(replace);
    } else {
        // No replace input: its geometry from an earlier frame is stale.
        fields
            .borrow_mut()
            .retain(|g| g.input != FieldKey::Find(FindField::Replace));
    }
    if let Some(message) = &v.error {
        boxed = boxed.child(
            div()
                .h(ui.row())
                .flex()
                .items_center()
                .px(px(style::ROW_PAD))
                .text_color(colors(theme, &["dialog", "dialog.error"]).0)
                .child(message.clone()),
        );
    }
    boxed.into_any_element()
}
