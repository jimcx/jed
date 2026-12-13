//! The palette: input, hint and list, at the top centre as VS Code's quick input.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear};
use unicode_width::UnicodeWidthStr;

use crate::app::App;
use crate::layout::PaletteHit;
use crate::overlay_rows;

use super::find::draw_field;

/// Draws the palette if it's open; returns where, for the mouse.
pub fn render(f: &mut Frame, area: Rect, app: &mut App) -> Option<PaletteHit> {
    let theme = &app.theme;
    let p = app.palette.as_mut()?;
    let base = theme.get("dialog");
    let dim = base.patch(theme.get("palette.detail"));
    let hl = theme.get("palette.highlight");
    let input = base.patch(theme.get("dialog.input"));
    let selected = input.patch(theme.get("editor.selection"));

    let (rect, list_cap) = overlay_rows::palette_rect(area, p.hint.is_some(), p.rows.len());
    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(base.patch(theme.get("dialog.border")))
        .style(base);
    let inner = block.inner(rect);
    f.render_widget(block, rect);
    if inner.width == 0 || inner.height == 0 {
        return None;
    }

    let out = f.buffer_mut();
    let w = inner.width as usize;
    // Input row, full width.
    out.set_style(Rect { height: 1, ..inner }, input);
    let placeholder = overlay_rows::palette_placeholder(p);
    let input_rect = Rect {
        x: inner.x + 1,
        y: inner.y,
        width: inner.width.saturating_sub(1),
        height: 1,
    };
    let drawn = draw_field(out, input_rect, &p.field, placeholder, input, selected, dim);
    f.set_cursor_position(drawn.cursor);

    let out = f.buffer_mut();
    let mut y = inner.y + 1;
    if let Some(hint) = &p.hint
        && y < inner.y + inner.height
    {
        out.set_stringn(inner.x + 1, y, hint, w.saturating_sub(1), dim);
        y += 1;
    }

    let rows_area = Rect {
        x: inner.x,
        y,
        width: inner.width,
        height: (inner.y + inner.height).saturating_sub(y),
    };
    p.fit(list_cap);
    let selected_style = theme.get("list.active");
    for (i, row) in p.rows.iter().enumerate().skip(p.scroll).take(rows_area.height as usize) {
        let ry = rows_area.y + (i - p.scroll) as u16;
        let selected = i == p.selected;
        let row_base = if selected { base.patch(selected_style) } else { base };
        let row_rect = Rect {
            y: ry,
            height: 1,
            ..rows_area
        };
        out.set_style(row_rect, row_base);

        let keys_w = row.keys.as_ref().map_or(0, |k| k.width() + 1);
        let mut spans = vec![Span::styled(" ", row_base)];
        if let Some((glyph, key)) = row.icon {
            spans.push(Span::styled(format!("{glyph} "), row_base.patch(theme.get(key))));
        }
        spans.extend(highlighted(&row.label, &row.label_hits, row_base, row_base.patch(hl)));
        if !row.detail.is_empty() {
            let detail_base = row_base.patch(theme.get("palette.detail"));
            spans.push(Span::styled("  ", detail_base));
            spans.extend(highlighted(
                &row.detail,
                &row.detail_hits,
                detail_base,
                detail_base.patch(hl),
            ));
        }
        let room = w.saturating_sub(keys_w);
        out.set_line(rows_area.x, ry, &Line::from(spans), room as u16);
        if let Some(keys) = &row.keys
            && keys_w < w
        {
            let kx = rows_area.x + (w - keys_w) as u16;
            out.set_stringn(kx, ry, keys, keys_w, row_base.patch(theme.get("palette.detail")));
        }
    }
    Some(PaletteHit {
        area: rect,
        input: input_rect,
        input_scroll: drawn.scroll,
        rows: rows_area,
    })
}

/// `text` as spans, the matched chars in `hit`.
fn highlighted(text: &str, hits: &[usize], normal: Style, hit: Style) -> Vec<Span<'static>> {
    overlay_rows::runs(text, hits)
        .into_iter()
        .map(|r| Span::styled(r.text, if r.hit { hit } else { normal }))
        .collect()
}
