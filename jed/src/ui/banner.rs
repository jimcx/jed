//! The changed-on-disk banner: one row over an editor whose file changed on disk while its buffer
//! had unsaved edits, or into something not reloaded silently (binary, not UTF-8):
//! `Buffer::disk_conflict`. A message, then a button per `disk::BannerAction`; laid out by
//! `disk::banner_view`.

use ratatui::Frame;
use ratatui::layout::Rect;

use crate::disk::banner_view;
use crate::layout::BannerHit;
use crate::theme::Theme;

/// Draws the banner on `row` for the file `name` (`edits`: the buffer has unsaved edits, else
/// the file wasn't reloaded because it's no longer text); returns the buttons' rects.
pub fn render(f: &mut Frame, row: Rect, name: &str, edits: bool, theme: &Theme) -> BannerHit {
    let out = f.buffer_mut();
    let base = theme.get("banner");
    out.set_style(row, base);
    let view = banner_view(row, name, edits);
    out.set_stringn(row.x + 1, row.y, "⚠", 1, base.patch(theme.get("banner.icon")));
    out.set_stringn(row.x + 3, row.y, &view.message, view.room, base);
    let button = base.patch(theme.get("banner.action"));
    for (rect, action) in &view.hit.actions {
        let label = format!(" {} ", action.label());
        out.set_stringn(rect.x, rect.y, &label, usize::from(rect.width), button);
    }
    view.hit
}
