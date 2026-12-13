//! The signature help popup (`app.signature.popup`): over its group's editor, anchored at
//! `popup.anchor` (where it was asked; above that row when it fits, else below), drawn as the
//! hover is (`editorHoverWidget` colours, a border and a column of padding) with the shown
//! signature's active parameter in `editorHoverWidget.highlightForeground` and, with several
//! overloads, "1/3" first, dimmed. Drawn before the completion list so that wins where they meet.

use super::popup;
use crate::app::App;
use crate::layout::GroupHit;
use crate::popup_rows::{self, HoverRow};
use ratatui::Frame;

pub fn render(f: &mut Frame, app: &mut App, groups: &[GroupHit]) {
    let Some(popup) = app.signature.popup.as_ref() else {
        return;
    };
    let Some(hit) = groups.iter().find(|g| g.id == popup.group) else {
        return;
    };
    let Some(group) = app.groups.get_mut(popup.group) else {
        return;
    };
    let Some(buf) = app.buffers.get(popup.buffer) else {
        return;
    };
    let tab_width = app.settings.for_buffer(buf).tab_width;
    let Some(tab) = group.active_tab_mut().filter(|t| t.buffer == popup.buffer) else {
        return;
    };
    let Some(anchor) = popup::cell_of(&buf.rope, &mut tab.view, hit.text, popup.anchor, tab_width) else {
        return;
    };
    let Some(view) = popup_rows::signature_view(&popup.help, anchor, hit.editor) else {
        return;
    };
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
                out.set_stringn(rect.x, y, "├", 1, border);
                out.set_stringn(rect.x + rect.width - 1, y, "┤", 1, border);
            }
            HoverRow::Text(runs) => {
                popup::draw_runs(out, theme, (inner.x + 1, y), runs, base);
            }
        }
    }
    if view.more_below {
        out.set_stringn(
            rect.x + rect.width.saturating_sub(3),
            rect.y + rect.height - 1,
            "…",
            1,
            border,
        );
    }
}
