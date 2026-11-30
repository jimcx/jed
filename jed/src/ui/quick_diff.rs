//! The gutter's peek (`app.quick_diff.peek`) painted from `popup_rows::peek_view` (also
//! jed-gui's): below the change it's about (above it when there's no room below), over its
//! group's editor, as wide as the text area. A title row (what changed, the ` Stage Change `
//! button and ` × `), then the index's removed lines (`-`, in `diffEditor.removedLineBackground`)
//! and the buffer's lines that replaced them (`+`, in `diffEditor.insertedLineBackground`), "…" in
//! the bottom border when cut.

use ratatui::Frame;
use ratatui::style::Style;

use super::popup;
use crate::app::App;
use crate::layout::{GroupHit, QuickDiffHit};
use crate::popup_rows::{PEEK_CLOSE, PEEK_STAGE, peek_view};

/// Draws the peek if there is one and its change is on screen; returns its rect and buttons.
pub fn render(f: &mut Frame, app: &mut App, groups: &[GroupHit]) -> Option<QuickDiffHit> {
    let peek = app.quick_diff.peek.as_ref()?;
    let hit = groups.iter().find(|g| g.id == peek.group)?;
    let tab = app.groups.get_mut(peek.group)?.active_tab_mut()?;
    if tab.buffer != peek.buffer {
        return None;
    }
    let buf = app.buffers.get(peek.buffer)?;
    let tab_width = app.settings.for_buffer(buf).tab_width;
    let v = peek_view(peek, &buf.rope, &mut tab.view, (hit.text, hit.editor), tab_width)?;

    let theme = &app.theme;
    let base = theme
        .get("editorHoverWidget.background")
        .patch(theme.get("editorHoverWidget.foreground"));
    let border = base.patch(theme.get("editorHoverWidget.border"));
    let removed = base.patch(theme.get("diffEditor.removedLineBackground"));
    let inserted = base.patch(theme.get("diffEditor.insertedLineBackground"));
    let action = theme.get("quickDiff.action");
    let out = f.buffer_mut();
    let inner = popup::frame(out, v.rect, base, border);
    let w = inner.width as usize;

    // The title row: the summary, then the buttons at the right.
    let room = v.stage.x.saturating_sub(inner.x) as usize;
    out.set_stringn(
        inner.x,
        inner.y,
        &v.title,
        room,
        base.patch(theme.get("quickDiff.title")),
    );
    out.set_stringn(v.stage.x, v.stage.y, PEEK_STAGE, v.stage.width as usize, action);
    out.set_stringn(v.close.x, v.close.y, PEEK_CLOSE, v.close.width as usize, base);

    for (i, row) in v.rows.iter().enumerate() {
        let y = inner.y + 1 + i as u16;
        let style: Style = if row.added { inserted } else { removed };
        out.set_stringn(inner.x, y, " ".repeat(w), w, style);
        let line = format!("{} {}", if row.added { '+' } else { '-' }, row.text);
        out.set_stringn(inner.x + 1, y, line, w.saturating_sub(1), style);
    }
    if v.more {
        out.set_stringn(
            v.rect.x + v.rect.width.saturating_sub(3),
            v.rect.y + v.rect.height - 1,
            "…",
            1,
            border,
        );
    }
    Some(QuickDiffHit {
        rect: v.rect,
        stage: v.stage,
        close: v.close,
    })
}
