//! The completion list (`app.completion.popup`): over its group's editor, below the word being
//! completed (above when there's no room; `ui::popup`), the labels lined up under the word. Each
//! row: the kind's icon in its colour (`completion::icon`), the label with the chars the word
//! matched in `editorSuggestWidget.highlightForeground`; the selected row in
//! `.selectedBackground` with the item's detail right-aligned (`editorSuggestWidget.detail`;
//! VS Code shows it in a side panel). Up to `completion::MAX_ROWS` rows, a longer list scrolls
//! (keys, wheel) with "…" in the border where rows are cut.

use ratatui::Frame;
use unicode_width::UnicodeWidthStr;

use super::popup;
use crate::app::App;
use crate::layout::{CompletionHit, GroupHit};
use crate::popup_rows::{self, ListView};
use crate::theme::Theme;

/// Draws the list if it has rows and its word is on screen; returns where.
pub fn render(f: &mut Frame, app: &mut App, groups: &[GroupHit]) -> Option<CompletionHit> {
    let state = &mut app.completion;
    let popup = state.popup.as_mut().filter(|p| !p.shown.is_empty())?;
    let hit = groups.iter().find(|g| g.id == popup.anchor.group)?;
    let tab = app.groups.get_mut(popup.anchor.group)?.active_tab_mut()?;
    if tab.buffer != popup.anchor.buffer {
        return None;
    }
    let buf = app.buffers.get(popup.anchor.buffer)?;
    let rope = &buf.rope;
    let head = tab.view.selections.primary().head;
    let anchor = popup::cell_of(
        rope,
        &mut tab.view,
        hit.text,
        popup.anchor.start,
        app.settings.for_buffer(buf).tab_width,
    )?;
    let view = popup_rows::completion_view(popup, &mut state.filter, rope, head, anchor, hit.editor)?;
    Some(paint_list(f, &app.theme, &view))
}

/// Paints a list popup; returns where.
pub(super) fn paint_list(f: &mut Frame, theme: &Theme, view: &ListView) -> CompletionHit {
    let rect = view.rect;
    let base = theme
        .get(view.chrome.background)
        .patch(theme.get(view.chrome.foreground));
    let border = base.patch(theme.get(view.chrome.border));
    let selected = view.chrome.selected.map_or(base, |key| base.patch(theme.get(key)));
    let out = f.buffer_mut();
    let inner = popup::frame(out, rect, base, border);
    for (r, row) in view.rows.iter().enumerate() {
        let y = inner.y + r as u16;
        let style = if row.selected { selected } else { base };
        for x in inner.x..inner.x + inner.width {
            out[(x, y)].set_symbol(" ").set_style(style);
        }
        if let Some(mark) = &row.mark {
            popup::draw_runs(out, theme, (inner.x, y), std::slice::from_ref(mark), style);
        }
        popup::draw_runs(out, theme, (inner.x + 2, y), &row.runs, style);
        if let Some(d) = &row.detail {
            let w = d.text.width() as u16;
            popup::draw_runs(
                out,
                theme,
                (inner.x + inner.width - w, y),
                std::slice::from_ref(d),
                style,
            );
        }
    }
    let more_at = rect.x + rect.width.saturating_sub(3);
    if view.more_above {
        out.set_stringn(more_at, rect.y, "…", 1, border);
    }
    if view.more_below {
        out.set_stringn(more_at, rect.y + rect.height - 1, "…", 1, border);
    }
    CompletionHit {
        rect,
        rows: inner,
        top: view.top,
    }
}
