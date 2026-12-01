//! The hover popup (`app.hover.popup`): over its group's editor, anchored at `popup.anchor` (the
//! start of the server's range or the word; above that row when it fits, else below;
//! `ui::popup`), as wide as its widest line up to `hover::MAX_WIDTH` and the editor, as tall as
//! its wrapped rows up to `hover::MAX_HEIGHT` and the room there. A border (`editorHoverWidget.border`) with one column of padding inside;
//! text in `editorHoverWidget.foreground` on `.background`, headings bold, code (blocks and inline)
//! in `textPreformat.foreground`, rules as a line in the border's colour joined to the side borders with `├` / `┤`; a diagnostic's icon in
//! its severity's `problems*Icon.foreground`, its `source(code)` in `editorHoverWidget.source`,
//! the "Quick Fix…" row in `textLink.foreground` (its screen row kept in `popup.link_row`).
//! A longer one shows "…" in its bottom (more below) / top (more above) border and scrolls with
//! the wheel.

use super::popup;
use crate::app::App;
use crate::layout::GroupHit;
use crate::popup_rows::{self, HoverRow};
use ratatui::Frame;
use ratatui::layout::Rect;

/// Draws the popup if there is one and its anchor is on screen; returns its rect.
pub fn render(f: &mut Frame, app: &mut App, groups: &[GroupHit]) -> Option<Rect> {
    let popup = app.hover.popup.as_mut()?;
    let hit = groups.iter().find(|g| g.id == popup.group)?;
    let group = app.groups.get_mut(popup.group)?;
    let buf = app.buffers.get(popup.buffer)?;
    let tab_width = app.settings.for_buffer(buf).tab_width;
    let anchor = match group.active_tab_mut() {
        Some(tab) => {
            if tab.buffer != popup.buffer {
                return None;
            }
            popup::cell_of(&buf.rope, &mut tab.view, hit.text, popup.anchor, tab_width)?
        }
        // A review diff: the row showing the anchor's line, in the right side's text column.
        None => {
            let d = group.active_diff()?;
            popup::diff_cell_of(&buf.rope, d, hit.diff.as_ref()?, popup.anchor, tab_width)?
        }
    };
    let view = popup_rows::hover_view(popup, anchor, hit.editor)?;
    let rect = view.rect;

    let theme = &app.theme;
    let base = theme
        .get(view.chrome.background)
        .patch(theme.get(view.chrome.foreground));
    let border = base.patch(theme.get(view.chrome.border));
    let out = f.buffer_mut();
    let inner = popup::frame(out, rect, base, border);
    for (r, row) in view.rows.iter().enumerate() {
        let y = inner.y + r as u16;
        match row {
            HoverRow::Rule => {
                for x in inner.x..inner.x + inner.width {
                    out.set_stringn(x, y, "─", 1, border);
                }
                // Join the side borders.
                out.set_stringn(rect.x, y, "├", 1, border);
                out.set_stringn(rect.x + rect.width - 1, y, "┤", 1, border);
            }
            HoverRow::Text(runs) => {
                popup::draw_runs(out, theme, (inner.x + 1, y), runs, base);
            }
        }
    }
    let more_at = rect.x + rect.width.saturating_sub(3);
    if view.more_above {
        out.set_stringn(more_at, rect.y, "…", 1, border);
    }
    if view.more_below {
        out.set_stringn(more_at, rect.y + rect.height - 1, "…", 1, border);
    }
    Some(rect)
}
