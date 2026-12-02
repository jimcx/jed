//! The find / replace widget drawn natively over the active group's content: `jed::gui::FindView`
//! content (inputs, toggles, count and message) laid out in the UI font at the content's top
//! right, its inputs `FieldElement`s registering their text so a press or a drag in one maps to a
//! byte offset. Every part resolves its own `MouseTarget::Find` through the `Root`
//! (`PalettePart`-style), the same targets the TUI's hit map gives.

use gpui::{
    AnyElement, Bounds, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Styled, div, px,
};
use jed::gui::{FindField, FindPart, FindView, Theme};

use crate::field::{FieldColors, FieldElement, FieldKey, Fields};
use crate::overlay::Ui;
use crate::root::Root;
use crate::side::{colors, painted};
use crate::style;

/// A toggle button's width.
const TOGGLE_W: f32 = 22.;

/// The widget at the top right of the group's content `area`; `focused` is whether the widget
/// has the keyboard (the caret is drawn only then).
#[allow(clippy::too_many_arguments)]
pub fn find_widget(
    theme: &Theme,
    v: &FindView,
    focused: bool,
    ui: &Ui,
    fields: &Fields,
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
    let rows = 1 + u16::from(v.replace_text.is_some()) + u16::from(v.error.is_some());
    let width = px(style::FIND_W).min(area.size.width - px(8.)).max(px(120.));
    let height = ui.row() * rows as f32 + px(2. * style::BOX_PAD);
    let x = area.origin.x + area.size.width - width;
    let y = area.origin.y + px(style::FIND_TOP);
    let mut boxed = painted(
        div()
            .id("find-widget")
            .absolute()
            .left(x)
            .top(y)
            .w(width)
            .h(height)
            .occlude()
            .rounded(px(style::BOX_RADIUS))
            .border_1()
            .border_color(border)
            .flex()
            .flex_col()
            .p(px(style::BOX_PAD))
            .gap(px(2.)),
        base,
    )
    .font(ui.font.clone())
    .text_size(ui.size)
    .line_height(ui.line_height);
    if live {
        // A press anywhere else on the widget gives its query the keys.
        let r = root.clone();
        boxed = boxed.on_mouse_down(MouseButton::Left, move |ev: &gpui::MouseDownEvent, _w, cx| {
            r.update(cx, |root, cx| {
                root.find_press(
                    FindPart::Row(FindField::Find),
                    ev.position,
                    ev.modifiers.shift,
                    ev.click_count as u8,
                    cx,
                );
                cx.stop_propagation();
            });
        });
    }
    // The inputs and the toggles on the first row.
    let mut row = div().h(ui.row()).flex().flex_row().items_center().gap(px(4.));
    let mut field = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .items_center()
        .px(px(4.))
        .rounded(px(2.))
        .bg(input
            .1
            .unwrap_or_else(|| colors(theme, &["dialog"]).1.unwrap_or_default()));
    if live {
        let r = root.clone();
        field = field.on_mouse_down(MouseButton::Left, move |ev: &gpui::MouseDownEvent, _w, cx| {
            let r = r.clone();
            r.update(cx, |root, cx| {
                let offset = root.field_offset(FieldKey::Find(FindField::Find), ev.position);
                root.find_press(
                    FindPart::Input(FindField::Find, offset),
                    ev.position,
                    ev.modifiers.shift,
                    ev.click_count as u8,
                    cx,
                );
                cx.stop_propagation();
            });
        });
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
                .w(px(TOGGLE_W))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(2.))
                .cursor_pointer(),
            style,
        )
        .child(t.label);
        if live {
            let r = root.clone();
            toggle = toggle.on_mouse_down(MouseButton::Left, move |ev: &gpui::MouseDownEvent, _w, cx| {
                r.update(cx, |root, cx| {
                    root.find_press(
                        FindPart::Toggle(i),
                        ev.position,
                        ev.modifiers.shift,
                        ev.click_count as u8,
                        cx,
                    );
                    cx.stop_propagation();
                });
            });
        }
        row = row.child(toggle);
    }
    row = row.child(div().flex_none().min_w(px(60.)).text_color(dim).child(v.count.clone()));
    boxed = boxed.child(row);
    if let Some(text) = &v.replace_text {
        let mut replace = div()
            .h(ui.row())
            .flex()
            .items_center()
            .px(px(4.))
            .rounded(px(2.))
            .bg(input
                .1
                .unwrap_or_else(|| colors(theme, &["dialog"]).1.unwrap_or_default()));
        let has_caret = focused && v.field == FindField::Replace;
        replace = replace.child(
            div().flex_1().min_w_0().child(
                FieldElement::new(text.clone(), "Replace", field_colors, has_caret)
                    .register(fields.clone(), FieldKey::Find(FindField::Replace)),
            ),
        );
        if live {
            let entity = root.clone();
            replace = replace.on_mouse_down(MouseButton::Left, move |ev: &gpui::MouseDownEvent, _w, cx| {
                let entity = entity.clone();
                entity.update(cx, |root, cx| {
                    let offset = root.field_offset(FieldKey::Find(FindField::Replace), ev.position);
                    root.find_press(
                        FindPart::Input(FindField::Replace, offset),
                        ev.position,
                        ev.modifiers.shift,
                        ev.click_count as u8,
                        cx,
                    );
                    cx.stop_propagation();
                });
            });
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
                .px(px(4.))
                .text_color(colors(theme, &["dialog", "dialog.error"]).0)
                .child(message.clone()),
        );
    }
    boxed.into_any_element()
}
