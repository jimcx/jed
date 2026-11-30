//! The find / replace widget drawn natively over the active editor: `jed::gui::FindView` (its
//! rect, inputs, toggles, count and message in window cells, from the app) as a gpui overlay at
//! the cells' pixels, its inputs `FieldElement`s registering their text so a press or a drag in
//! one maps to a byte offset. Presses on it are not handled here: the editor element reports
//! every press in the workspace and the app finds the `MouseTarget::Find` under it.

use gpui::{ParentElement, Pixels, Styled, div};
use jed::gui::{FindField, FindView, Rect, Theme};

use crate::editor::Metrics;
use crate::field::{FieldColors, FieldElement, FieldKey, Fields};
use crate::side::{colors, painted};

/// The widget's element, absolutely positioned in the workspace; `focused` is whether the find
/// widget has the keyboard (the caret is drawn only then).
pub fn find_widget(theme: &Theme, v: &FindView, focused: bool, m: &Metrics, fields: &Fields) -> gpui::Div {
    let base = colors(theme, &["dialog"]);
    let dim = colors(theme, &["dialog", "palette.detail"]).0;
    let input = colors(theme, &["dialog", "dialog.input"]);
    let field_colors = FieldColors {
        fg: input.0,
        bg: input.1,
        selection: colors(theme, &["dialog", "dialog.input", "editor.selection"]).1,
        placeholder: dim,
    };
    let at = |r: Rect| -> (Pixels, Pixels, Pixels, Pixels) {
        (
            m.advance * f32::from(r.x),
            m.line_height * f32::from(r.y),
            m.advance * f32::from(r.width),
            m.line_height * f32::from(r.height),
        )
    };
    let cell = |r: Rect| {
        let (x, y, w, h) = at(r);
        div().absolute().left(x).top(y).w(w).h(h)
    };
    let mut el = div()
        .absolute()
        .inset_0()
        .child(painted(cell(v.rect), base))
        .font(m.font.clone())
        .text_size(m.font_size)
        .line_height(m.line_height);
    let input_row = |r: Rect, text: &jed::gui::FieldText, hint: &'static str, field: FindField| {
        let has_caret = focused && v.field == field;
        cell(r).flex().items_center().child(
            FieldElement::new(text.clone(), hint, field_colors, has_caret)
                .register(fields.clone(), FieldKey::Find(field)),
        )
    };
    el = el.child(input_row(v.query, &v.query_text, "Find", FindField::Find));
    if let (Some(r), Some(text)) = (v.replace, &v.replace_text) {
        el = el.child(input_row(r, text, "Replace", FindField::Replace));
    } else {
        // No replace input: its geometry from an earlier frame is stale.
        fields
            .borrow_mut()
            .retain(|g| g.input != FieldKey::Find(FindField::Replace));
    }
    for t in &v.toggles {
        let style = colors(theme, &["dialog", t.key]);
        let mut toggle = cell(t.rect).text_color(style.0).child(t.label);
        if let Some(bg) = style.1 {
            toggle = toggle.bg(bg);
        }
        el = el.child(toggle);
    }
    let count = Rect::new(v.count_at.0, v.count_at.1, v.count_width, 1);
    el = el.child(cell(count).text_color(dim).child(v.count.clone()));
    if let Some((message, row)) = &v.error {
        let error = colors(theme, &["dialog", "dialog.error"]).0;
        let r = Rect::new(v.query.x, *row, v.rect.width.saturating_sub(2), 1);
        el = el.child(cell(r).text_color(error).child(message.clone()));
    }
    el
}
