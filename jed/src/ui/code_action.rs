//! The code action list (`app.code_actions.popup`): over its group's editor, below the anchor's
//! row (above when there's no room; `ui::popup`), from the anchor's column. Each row: `★` (in
//! `editorActionList.preferred`) for the preferred action, then its title; a disabled one in
//! `editorActionList.disabledForeground` with its reason after it; the selected row in
//! `.focusBackground`. Up to `code_action::MAX_ROWS` rows, a longer list scrolls (keys, wheel)
//! with "…" in the border where rows are cut.

use ratatui::Frame;

use super::popup;
use crate::app::App;
use crate::layout::{CompletionHit, GroupHit};
use crate::popup_rows;

/// Draws the list if its anchor is on screen; returns where.
pub fn render(f: &mut Frame, app: &mut App, groups: &[GroupHit]) -> Option<CompletionHit> {
    let popup = app.code_actions.popup.as_mut()?;
    let hit = groups.iter().find(|g| g.id == popup.group)?;
    let tab = app.groups.get_mut(popup.group)?.active_tab_mut()?;
    if tab.buffer != popup.buffer {
        return None;
    }
    let buf = app.buffers.get(popup.buffer)?;
    let anchor = popup::cell_of(
        &buf.rope,
        &mut tab.view,
        hit.text,
        popup.anchor,
        app.settings.for_buffer(buf).tab_width,
    )?;
    let view = popup_rows::code_actions_view(popup, anchor, hit.editor)?;
    Some(super::completion::paint_list(f, &app.theme, &view))
}
