//! The text field element: one jed text field (the Search view's inputs, the Explorer's rename
//! input) drawn natively. It shapes the text in the surrounding text style (the system UI font),
//! scrolls it sideways to keep the caret in view (as the terminal UI's `draw_field` does), and
//! paints the text, a dim placeholder when empty, the selection and the caret. Keys never come
//! here: they go through the keymap like any other. A field that takes the pointer registers
//! where it painted its text (`FieldGeom`) so a press or a drag maps its x to a byte offset.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, Bounds, ContentMask, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, LayoutId, Pixels, Point,
    SharedString, TextAlign, TextRun, Window, fill, point, px, relative, size,
};
use jed::gui::{FieldText, FindField, SearchInput};

/// The field's height.
pub const FIELD_H: f32 = 18.;
/// The space left and right of the text.
const PAD: f32 = 3.;

/// Which field a registered geometry is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKey {
    Search(SearchInput),
    Find(FindField),
    /// The name prompt's field.
    Dialog,
    /// The palette's input.
    Palette,
}

impl From<SearchInput> for FieldKey {
    fn from(input: SearchInput) -> Self {
        FieldKey::Search(input)
    }
}

impl From<FindField> for FieldKey {
    fn from(field: FindField) -> Self {
        FieldKey::Find(field)
    }
}

/// Where the last paint put a field's text, for mapping a pointer to a byte offset.
#[derive(Clone)]
pub struct FieldGeom {
    pub input: FieldKey,
    /// The window x the text starts at (before scrolling).
    pub left: Pixels,
    /// How far the text is scrolled left.
    pub scroll: Pixels,
    text: SharedString,
    line: gpui::ShapedLine,
}

impl FieldGeom {
    /// The byte offset (a char boundary) under window x `x`.
    pub fn offset_at(&self, x: Pixels) -> usize {
        if self.text.is_empty() {
            return 0;
        }
        let at = self.line.closest_index_for_x(x - self.left + self.scroll);
        self.text.floor_char_boundary(at.min(self.text.len()))
    }
}

/// What the painted fields registered this frame.
pub type Fields = Rc<RefCell<Vec<FieldGeom>>>;

/// The sideways scroll that keeps a caret at `caret` in a field `width` wide visible (one pixel of
/// room kept for the caret's own width), 0 while the text fits.
pub fn scroll_for(caret: Pixels, width: Pixels) -> Pixels {
    (caret + px(1.) - width).max(px(0.))
}

/// The colours a field is painted with.
#[derive(Debug, Clone, Copy)]
pub struct FieldColors {
    pub fg: Hsla,
    pub bg: Option<Hsla>,
    pub selection: Option<Hsla>,
    pub placeholder: Hsla,
}

/// One field.
pub struct FieldElement {
    field: FieldText,
    placeholder: &'static str,
    colors: FieldColors,
    focused: bool,
    register: Option<(Fields, FieldKey)>,
}

impl FieldElement {
    /// A field of `field`'s text, the caret drawn when `focused`.
    pub fn new(field: FieldText, placeholder: &'static str, colors: FieldColors, focused: bool) -> Self {
        FieldElement {
            field,
            placeholder,
            colors,
            focused,
            register: None,
        }
    }

    /// Registers where the text lands in `fields` under `input` when painted.
    pub fn register(mut self, fields: Fields, input: impl Into<FieldKey>) -> Self {
        self.register = Some((fields, input.into()));
        self
    }
}

/// What `prepaint` shaped.
pub struct Shaped {
    line: gpui::ShapedLine,
    line_height: Pixels,
    placeholder: bool,
}

impl Element for FieldElement {
    type RequestLayoutState = ();
    type PrepaintState = Shaped;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = gpui::Style::default();
        style.size.width = relative(1.).into();
        style.size.height = px(FIELD_H).into();
        style.flex_shrink = 1.;
        style.min_size.width = px(0.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        _cx: &mut App,
    ) -> Shaped {
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = style.line_height_in_pixels(window.rem_size());
        let empty = self.field.text.is_empty();
        let (text, color) = if empty {
            (self.placeholder, self.colors.placeholder)
        } else {
            (self.field.text.as_str(), self.colors.fg)
        };
        let run = TextRun {
            len: text.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(SharedString::from(text.to_string()), font_size, &[run], None);
        Shaped {
            line,
            line_height,
            placeholder: empty,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        shaped: &mut Shaped,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(bg) = self.colors.bg {
            window.paint_quad(fill(bounds, bg));
        }
        let inner = Bounds::new(
            point(bounds.origin.x + px(PAD), bounds.origin.y),
            size((bounds.size.width - px(2. * PAD)).max(px(0.)), bounds.size.height),
        );
        let y = bounds.origin.y + (bounds.size.height - shaped.line_height) / 2.;
        let caret_x = if shaped.placeholder {
            px(0.)
        } else {
            shaped.line.x_for_index(self.field.cursor)
        };
        let scroll = scroll_for(caret_x, inner.size.width);
        let origin: Point<Pixels> = point(inner.origin.x - scroll, y);
        window.with_content_mask(Some(ContentMask { bounds: inner }), |window| {
            if !shaped.placeholder
                && let (Some(sel), Some(color)) = (&self.field.selection, self.colors.selection)
            {
                let (a, b) = (shaped.line.x_for_index(sel.start), shaped.line.x_for_index(sel.end));
                let quad = Bounds::new(point(origin.x + a, y), size(b - a, shaped.line_height));
                window.paint_quad(fill(quad, color));
            }
            // A paint failure is a missing glyph at worst.
            let _ = shaped
                .line
                .paint(origin, shaped.line_height, TextAlign::Left, None, window, cx);
            if self.focused {
                let caret = Bounds::new(point(origin.x + caret_x, y), size(px(1.), shaped.line_height));
                window.paint_quad(fill(caret, self.colors.fg));
            }
        });
        if let Some((fields, input)) = &self.register
            && !shaped.placeholder
        {
            let mut all = fields.borrow_mut();
            all.retain(|g| g.input != *input);
            all.push(FieldGeom {
                input: *input,
                left: inner.origin.x,
                scroll,
                text: SharedString::from(self.field.text.clone()),
                line: shaped.line.clone(),
            });
        } else if let Some((fields, input)) = &self.register {
            // An empty field: any x is offset 0.
            let mut all = fields.borrow_mut();
            all.retain(|g| g.input != *input);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_keeps_the_caret_in_view() {
        assert_eq!(scroll_for(px(40.), px(100.)), px(0.));
        assert_eq!(scroll_for(px(99.), px(100.)), px(0.));
        assert_eq!(scroll_for(px(150.), px(100.)), px(51.));
    }
}
