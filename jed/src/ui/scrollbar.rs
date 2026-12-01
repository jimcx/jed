//! Scroll bar drawing (`jtui::scrollbar_draw`); `look` reads the app's drag and hover state.

use crate::app::App;
use crate::layout::ScrollTarget;

pub use jtui::scrollbar_draw::{Look, render, render_marks, render_row, take_column, take_row};

/// How `target`'s thumb looks: dragged, under the pointer, or neither.
pub fn look(app: &App, target: ScrollTarget) -> Look {
    crate::scrollbar_rows::look(app.scrollbar_dragged(), app.ui.scrollbar_hover, target)
}
