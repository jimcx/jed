//! The modal prompt, native gpui: `jed::gui::DialogView` (the box, its lines and its field in
//! window cells) over the whole window at the cells' pixels, above everything (`deferred`) and
//! occluding the mouse. Button pieces press their key through `Root::dialog_press` (the same
//! `handle_prompt_key` as typing it); the name field is a `FieldElement` whose press places the
//! caret. A press anywhere else on the box does nothing, and the app swallows the mouse under it.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Styled, deferred, div,
};
use jed::gui::{DialogLine, DialogTone, DialogView, Rect, Theme};

use crate::editor::Metrics;
use crate::field::{FieldColors, FieldElement, FieldKey, Fields};
use crate::root::Root;
use crate::side::{colors, painted};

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

/// The prompt's element over the window.
pub fn dialog(theme: &Theme, v: &DialogView, m: &Metrics, fields: &Fields, cx: &mut Context<Root>) -> AnyElement {
    let px_of = |cells: u16, unit: Pixels| unit * f32::from(cells);
    let at = |r: Rect| {
        div()
            .absolute()
            .left(px_of(r.x, m.advance))
            .top(px_of(r.y, m.line_height))
            .w(px_of(r.width, m.advance))
            .h(px_of(r.height, m.line_height))
    };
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
    let mut boxed = painted(
        at(v.rect)
            .id("dialog")
            .occlude()
            // A press on the box is the dialog's: nothing under it sees it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation()),
        base,
    )
    .font(m.font.clone())
    .text_size(m.font_size)
    .line_height(m.line_height);
    // The border is a pixel line inside the box's edge cells; rows sit inside those cells.
    boxed = boxed.child(div().absolute().inset_0().border_1().border_color(border));
    if v.input.is_none() {
        fields.borrow_mut().retain(|g| g.input != FieldKey::Dialog);
    }
    for (i, line) in v.lines.iter().enumerate() {
        let mut row = div()
            .absolute()
            .left(m.advance)
            .top(m.line_height * (i as f32 + 1.))
            .w(m.advance * f32::from(v.rect.width.saturating_sub(2)))
            .h(m.line_height)
            .flex()
            .flex_row()
            .items_center();
        if let Some(input) = v.input.as_ref().filter(|input| input.row == i) {
            row = row.child(
                div().flex_1().child(
                    FieldElement::new(input.field.clone(), "", field_colors, true)
                        .register(fields.clone(), FieldKey::Dialog),
                ),
            );
            // A press in the field places the caret (its offset from the registered text).
            boxed = boxed.child(
                row.id("dialog-field")
                    .cursor_text()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|root, ev: &gpui::MouseDownEvent, _w, cx| {
                            root.dialog_field_down(ev.position, ev.click_count, ev.modifiers.shift, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .bg(input_colors.1.unwrap_or_default()),
            );
        } else {
            boxed = boxed.child(pieces(row, theme, line, v.rect.width.saturating_sub(2), m, cx));
        }
    }
    deferred(div().absolute().inset_0().child(boxed))
        .with_priority(10)
        .into_any_element()
}

/// `line`'s pieces in `row`; a piece that stands for a key presses it.
fn pieces(
    mut row: gpui::Div,
    theme: &Theme,
    line: &DialogLine,
    width: u16,
    m: &Metrics,
    cx: &mut Context<Root>,
) -> gpui::Div {
    if line.centered {
        // Centred on whole cells, as the TUI does.
        let pad = usize::from(width).saturating_sub(line.width()) / 2;
        row = row.pl(m.advance * pad as f32);
    }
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
