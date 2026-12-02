//! The modal prompt, native gpui: `jed::gui::DialogView`'s content (its lines, buttons and field)
//! laid out in the UI font and centred over the window by this element, above everything
//! (`deferred`) and occluding the mouse. Button pieces press their key through `Root::dialog_press`
//! (the same `handle_prompt_key` as typing it); the name field is a `FieldElement` whose press
//! places the caret. A press anywhere else on the box does nothing, and the app swallows the
//! mouse under it.

use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Styled, deferred,
    div, px,
};
use jed::gui::{DialogLine, DialogTone, DialogView, Theme};

use crate::field::{FieldColors, FieldElement, FieldKey, Fields};
use crate::overlay::Ui;
use crate::root::Root;
use crate::side::{colors, painted};
use crate::style;

/// The tone's text colour and background over the `dialog` base.
fn tone_colors(theme: &Theme, tone: DialogTone) -> (gpui::Hsla, Option<gpui::Hsla>) {
    match tone {
        DialogTone::Plain => colors(theme, &["dialog"]),
        DialogTone::Key => colors(theme, &["dialog", "dialog.key"]),
        DialogTone::Input => colors(theme, &["dialog", "dialog.input"]),
        DialogTone::Selected => colors(theme, &["dialog", "dialog.input", "editor.selection"]),
        DialogTone::Error => colors(theme, &["dialog", "dialog.error"]),
    }
}

/// The prompt's element over the window `bounds`.
pub fn dialog(
    theme: &Theme,
    v: &DialogView,
    ui: &Ui,
    fields: &Fields,
    bounds: Bounds<Pixels>,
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
    let pad = px(style::BOX_PAD);
    let avail = (bounds.size.width - px(32.)).max(px(0.));
    let width = px(style::DIALOG_MAX_W)
        .min(avail)
        .max(px(style::DIALOG_MIN_W).min(avail));
    let height = (ui.row() * v.lines.len() as f32 + pad * 2.).min((bounds.size.height - px(32.)).max(px(0.)));
    let x = bounds.origin.x + (bounds.size.width - width) / 2.;
    let y = bounds.origin.y + (bounds.size.height - height) / 2.;
    let mut boxed = painted(
        div()
            .id("dialog")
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
            .p(pad)
            .overflow_hidden()
            // A press on the box is the dialog's: nothing under it sees it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation()),
        base,
    )
    .font(ui.font.clone())
    .text_size(ui.size)
    .line_height(ui.line_height);
    if v.input.is_none() {
        fields.borrow_mut().retain(|g| g.input != FieldKey::Dialog);
    }
    for (i, line) in v.lines.iter().enumerate() {
        let mut row = div()
            .h(ui.row())
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .overflow_hidden();
        if line.centered {
            row = row.justify_center();
        }
        if let Some(input) = v.input.as_ref().filter(|input| input.row == i) {
            let field = div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_center()
                .px(px(4.))
                .bg(input_colors
                    .1
                    .unwrap_or_else(|| colors(theme, &["dialog"]).1.unwrap_or_default()));
            boxed = boxed.child(
                row.child(
                    field
                        .id("dialog-field")
                        .cursor_text()
                        .child(
                            div().flex_1().min_w_0().child(
                                FieldElement::new(input.field.clone(), "", field_colors, true)
                                    .register(fields.clone(), FieldKey::Dialog),
                            ),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|root, ev: &gpui::MouseDownEvent, _w, cx| {
                                root.dialog_field_down(ev.position, ev.click_count, ev.modifiers.shift, cx);
                                cx.stop_propagation();
                            }),
                        ),
                ),
            );
        } else {
            boxed = boxed.child(pieces(row, theme, line, ui, cx));
        }
    }
    deferred(
        div()
            .absolute()
            .left(bounds.origin.x)
            .top(bounds.origin.y)
            .w(bounds.size.width)
            .h(bounds.size.height)
            .child(boxed),
    )
    .with_priority(10)
    .into_any_element()
}

/// `line`'s pieces in `row`; a piece that stands for a key presses it.
fn pieces(mut row: gpui::Div, theme: &Theme, line: &DialogLine, ui: &Ui, cx: &mut Context<Root>) -> gpui::Div {
    let _ = ui;
    for (i, p) in line.pieces.iter().enumerate() {
        let el = painted(div().flex_none().whitespace_nowrap(), tone_colors(theme, p.tone)).child(p.text.clone());
        row = match p.press {
            Some(key) => row.child(el.id(("dialog-button", i)).cursor_pointer().on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, _ev: &gpui::MouseDownEvent, _w, cx| {
                    root.dialog_press(key, cx);
                    cx.stop_propagation();
                }),
            )),
            None => row.child(el),
        };
    }
    row
}
