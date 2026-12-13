//! The breadcrumbs row: one row over a text editor (the `breadcrumbs` setting) with the file's
//! path and the symbols enclosing the cursor, ` › ` between them, the last one brighter. Placed
//! by `breadcrumbs::layout` (shared with jed-gui); a click on a symbol crumb is a hit
//! (`BreadcrumbsHit`).

use ratatui::Frame;
use ratatui::layout::Rect;

use crate::breadcrumbs::{self, Item, PAD};
use crate::layout::BreadcrumbsHit;
use crate::theme::Theme;

/// Draws the row `row` for `items` and returns where the symbol crumbs are.
pub fn render(f: &mut Frame, row: Rect, items: Vec<Item>, theme: &Theme) -> BreadcrumbsHit {
    let out = f.buffer_mut();
    let base = theme.get("breadcrumb");
    out.set_style(row, base);
    let view = breadcrumbs::layout(items, row.width);
    let right = row.x + row.width;
    if view.trimmed {
        out.set_stringn(row.x + PAD, row.y, "…", 1, base);
        out.set_stringn(row.x + PAD + 1, row.y, " › ", usize::from(breadcrumbs::SEP), base);
    }
    let last = view.parts.len().saturating_sub(1);
    for (i, part) in view.parts.iter().enumerate() {
        let x = row.x + part.x;
        let style = if i == last {
            base.patch(theme.get("breadcrumb.focusForeground"))
        } else {
            base
        };
        let mut at = x;
        if let Some((glyph, key)) = part.item.icon {
            out.set_stringn(at, row.y, glyph.to_string(), 1, style.patch(theme.get(key)));
            at += 2;
        }
        let room = right.saturating_sub(at);
        out.set_stringn(at, row.y, &part.item.text, usize::from(room), style);
        if i < last && x + part.width + breadcrumbs::SEP <= right {
            out.set_stringn(x + part.width, row.y, " › ", usize::from(breadcrumbs::SEP), base);
        }
    }
    view.hit(row.into())
}
