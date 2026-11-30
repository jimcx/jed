//! The find / replace widget, at the top right of the active editor as in VS Code, painted from
//! `find_rows::find_view` (also jed-gui's): the find input, the option toggles (case, whole word,
//! regex; a hex tab adds `0x`) and "3 of 41"; the replace input below it when shown; an invalid
//! regex's message on a last row.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::widgets::Clear;

use crate::app::{App, Focus};
use crate::find::Field;
use crate::find_rows::find_view;
use crate::layout::FindHit;

/// Draws the widget over `area` (the active group's editor) if it's open; returns where it is.
pub fn render(f: &mut Frame, area: Rect, app: &App) -> Option<FindHit> {
    let v = find_view(app, area)?;
    let find = &app.find;
    let theme = &app.theme;
    let base = theme.get("dialog");
    let input = base.patch(theme.get("dialog.input"));
    let dim = base.patch(theme.get("palette.detail"));
    let selected = input.patch(theme.get("editor.selection"));

    f.render_widget(Clear, v.rect);
    f.buffer_mut().set_style(v.rect, base);
    let out = f.buffer_mut();
    let query = draw_field(out, v.query, &find.query, "Find", input, selected, dim);
    let mut cursor = query.cursor;

    let mut toggles = [Rect::default(); 4];
    for (i, t) in v.toggles.iter().enumerate() {
        out.set_stringn(t.rect.x, t.rect.y, t.label, 2, base.patch(theme.get(t.key)));
        toggles[i] = t.rect;
    }
    out.set_stringn(v.count_at.0, v.count_at.1, &v.count, v.count_width as usize, dim);

    let mut replace_scroll = 0;
    if let Some(r) = v.replace {
        let drawn = draw_field(out, r, &find.replace, "Replace", input, selected, dim);
        if find.field == Field::Replace {
            cursor = drawn.cursor;
        }
        replace_scroll = drawn.scroll;
    }
    if let Some((e, y)) = &v.error {
        let style = base.patch(theme.get("dialog.error"));
        out.set_stringn(v.query.x, *y, e, (v.rect.width - 2) as usize, style);
    }

    if app.ui.focus == Focus::Find && app.prompt.is_none() && app.palette.is_none() && app.cheat_sheet.is_none() {
        f.set_cursor_position(cursor);
    }
    Some(FindHit {
        area: v.rect,
        query: v.query,
        replace: v.replace,
        query_scroll: query.scroll,
        replace_scroll,
        toggles,
    })
}

pub(super) use jtui::field_draw::draw_field;
