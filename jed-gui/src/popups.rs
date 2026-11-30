//! The editor's popups (hover, completion list, code actions, the lightbulb) as paint
//! operations: `jed::gui::EditorPopups` (rows from the neutral `popup_rows` model, placed in
//! window cells by the app) turned into pixels with the editor font's metrics, from the
//! workspace's origin, with the theme's styles resolved. `EditorElement` paints them last, over
//! the groups; presses and the wheel on them are `MouseTarget`s resolved by the app.

use gpui::{Bounds, Hsla, Pixels, Point, Window, fill, point, px, size};
use jed::gui::jtui::style::Style;
use jed::gui::{Chrome, EditorPopups, HoverRow, ListView, PEEK_CLOSE, PEEK_STAGE, PeekView, PopupRun, Rect, Theme};
use unicode_width::UnicodeWidthStr;

use crate::editor::{Metrics, cell_bounds, hsla, paint_text};

/// One thing to paint.
pub enum Op {
    /// A filled box.
    Quad(Bounds<Pixels>, Hsla),
    /// `text` from window cell `col` of the row whose top is `y`, over `base`.
    Text {
        text: String,
        col: usize,
        y: Pixels,
        style: Style,
        base: Style,
    },
}

/// What a popup is painted with.
struct Look {
    base: Style,
    border: Style,
    selected: Style,
}

fn look(theme: &Theme, chrome: &Chrome) -> Look {
    let base = theme.neutral(chrome.background).patch(theme.neutral(chrome.foreground));
    Look {
        base,
        border: base.patch(theme.neutral(chrome.border)),
        selected: chrome.selected.map_or(base, |key| base.patch(theme.neutral(key))),
    }
}

fn color(style: &Style) -> Hsla {
    style.fg.or(style.bg).map_or_else(Hsla::default, hsla)
}

/// The box: its fill, a one pixel border through the middle of its outer cells, and the "…"
/// where rows are cut above / below.
fn frame(
    ops: &mut Vec<Op>,
    (rect, more_above, more_below): (Rect, bool, bool),
    look: &Look,
    o: Point<Pixels>,
    m: &Metrics,
) {
    let outer = cell_bounds(o, m, rect);
    ops.push(Op::Quad(outer, hsla_bg(&look.base)));
    let line = color(&look.border);
    let (hx, hy) = (m.advance / 2., m.line_height / 2.);
    let (l, t) = (outer.origin.x + hx, outer.origin.y + hy);
    let (w, h) = (outer.size.width - hx * 2., outer.size.height - hy * 2.);
    let edge = px(1.);
    ops.push(Op::Quad(Bounds::new(point(l, t), size(w, edge)), line));
    ops.push(Op::Quad(Bounds::new(point(l, t + h - edge), size(w, edge)), line));
    ops.push(Op::Quad(Bounds::new(point(l, t), size(edge, h)), line));
    ops.push(Op::Quad(Bounds::new(point(l + w - edge, t), size(edge, h)), line));
    let more_at = usize::from(rect.x + rect.width.saturating_sub(3));
    for (shown, row) in [(more_above, rect.y), (more_below, rect.y + rect.height - 1)] {
        if shown {
            let y = o.y + m.line_height * f32::from(row);
            ops.push(Op::Quad(
                Bounds::new(
                    point(o.x + m.advance * more_at as f32, y),
                    size(m.advance, m.line_height),
                ),
                hsla_bg(&look.base),
            ));
            ops.push(Op::Text {
                text: "…".into(),
                col: more_at,
                y,
                style: look.border,
                base: look.base,
            });
        }
    }
}

fn hsla_bg(style: &Style) -> Hsla {
    style.bg.or(style.fg).map_or_else(Hsla::default, hsla)
}

/// `runs` as text ops from cell `col` on the row at `y`, each over `row`; returns the next cell.
fn runs(ops: &mut Vec<Op>, theme: &Theme, runs: &[PopupRun], (mut col, y): (usize, Pixels), row: Style) -> usize {
    for run in runs {
        let style = match run.key {
            Some(key) => row.patch(theme.neutral(key)),
            None => row,
        };
        ops.push(Op::Text {
            text: run.text.clone(),
            col,
            y,
            style,
            base: row,
        });
        col += run.text.width();
    }
    col
}

fn list(ops: &mut Vec<Op>, theme: &Theme, view: &ListView, o: Point<Pixels>, m: &Metrics) {
    let look = look(theme, &view.chrome);
    frame(ops, (view.rect, view.more_above, view.more_below), &look, o, m);
    let inner = view.inner;
    for (r, row) in view.rows.iter().enumerate() {
        let y = o.y + m.line_height * f32::from(inner.y + r as u16);
        let style = if row.selected { look.selected } else { look.base };
        let row_box = Rect::new(inner.x, inner.y + r as u16, inner.width, 1);
        ops.push(Op::Quad(cell_bounds(o, m, row_box), hsla_bg(&style)));
        let col = usize::from(inner.x);
        if let Some(mark) = &row.mark {
            runs(ops, theme, std::slice::from_ref(mark), (col, y), style);
        }
        runs(ops, theme, &row.runs, (col + 2, y), style);
        if let Some(d) = &row.detail {
            let at = col + usize::from(inner.width) - d.text.width();
            runs(ops, theme, std::slice::from_ref(d), (at, y), style);
        }
    }
}

/// The gutter's peek: the title row with its two buttons, the removed and added lines on their
/// diff backgrounds.
fn peek(ops: &mut Vec<Op>, theme: &Theme, v: &PeekView, o: Point<Pixels>, m: &Metrics) {
    let look = look(theme, &v.chrome);
    frame(ops, (v.rect, false, v.more), &look, o, m);
    let inner = v.inner;
    let text = |ops: &mut Vec<Op>, s: &str, col: u16, row: u16, style: Style, base: Style| {
        ops.push(Op::Text {
            text: s.to_string(),
            col: usize::from(col),
            y: o.y + m.line_height * f32::from(row),
            style,
            base,
        });
    };
    let room = v.stage.x.saturating_sub(inner.x);
    let title = look.base.patch(theme.neutral("quickDiff.title"));
    let cut: String = v.title.chars().take(usize::from(room)).collect();
    text(ops, &cut, inner.x, inner.y, title, look.base);
    let action = theme.neutral("quickDiff.action");
    text(ops, PEEK_STAGE, v.stage.x, v.stage.y, action, look.base);
    text(ops, PEEK_CLOSE, v.close.x, v.close.y, look.base, look.base);
    for (i, row) in v.rows.iter().enumerate() {
        let y = inner.y + 1 + i as u16;
        let key = if row.added {
            "diffEditor.insertedLineBackground"
        } else {
            "diffEditor.removedLineBackground"
        };
        let style = look.base.patch(theme.neutral(key));
        let line = Rect::new(inner.x, y, inner.width, 1);
        ops.push(Op::Quad(cell_bounds(o, m, line), hsla_bg(&style)));
        let s = format!("{} {}", if row.added { '+' } else { '-' }, row.text);
        text(ops, &s, inner.x + 1, y, style, style);
    }
}

/// Every popup of `popups` as paint operations, the hover first and the code actions on top, then
/// the lightbulb. `origin` is the workspace's top left.
pub fn popup_ops(theme: &Theme, popups: &EditorPopups, origin: Point<Pixels>, m: &Metrics) -> Vec<Op> {
    let o = origin;
    let mut ops = Vec::new();
    if let Some(v) = &popups.hover {
        let look = look(theme, &v.chrome);
        frame(&mut ops, (v.rect, v.more_above, v.more_below), &look, o, m);
        for (r, row) in v.rows.iter().enumerate() {
            let cy = v.inner.y + r as u16;
            let y = o.y + m.line_height * f32::from(cy);
            match row {
                HoverRow::Rule => {
                    // Across the box, from border to border through the row's middle.
                    let x = o.x + m.advance * (f32::from(v.rect.x) + 0.5);
                    let w = m.advance * (f32::from(v.rect.width) - 1.);
                    ops.push(Op::Quad(
                        Bounds::new(point(x, y + m.line_height / 2.), size(w, px(1.))),
                        color(&look.border),
                    ));
                }
                HoverRow::Text(rs) => {
                    runs(&mut ops, theme, rs, (usize::from(v.inner.x) + 1, y), look.base);
                }
            }
        }
    }
    for v in [&popups.completion, &popups.code_actions].into_iter().flatten() {
        list(&mut ops, theme, v, o, m);
    }
    if let Some(v) = &popups.peek {
        peek(&mut ops, theme, v, o, m);
    }
    if let Some((rect, text)) = &popups.tab_tip {
        let chrome = &Chrome {
            background: "editorHoverWidget.background",
            foreground: "editorHoverWidget.foreground",
            border: "editorHoverWidget.border",
            selected: None,
        };
        let look = look(theme, chrome);
        ops.push(Op::Quad(cell_bounds(o, m, *rect), hsla_bg(&look.base)));
        ops.push(Op::Text {
            text: format!(" {text}"),
            col: usize::from(rect.x),
            y: o.y + m.line_height * f32::from(rect.y),
            style: look.base,
            base: look.base,
        });
    }
    if let Some((_, at)) = popups.bulb {
        let editor = theme.neutral("editor");
        let style = theme
            .neutral("gutter")
            .patch(theme.neutral("editorLightBulb.foreground"));
        ops.push(Op::Text {
            text: jed::gui::BULB.into(),
            col: usize::from(at.x),
            y: o.y + m.line_height * f32::from(at.y),
            style,
            base: editor,
        });
    }
    ops
}

/// Paints `ops`; cell 0 is at `origin`'s x.
pub fn paint(ops: &[Op], origin: Point<Pixels>, m: &Metrics, window: &mut Window, cx: &mut gpui::App) {
    for op in ops {
        match op {
            Op::Quad(bounds, c) => window.paint_quad(fill(*bounds, *c)),
            Op::Text {
                text,
                col,
                y,
                style,
                base,
            } => paint_text(text, *col, style, base, (origin.x, *y), m, window, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jed::gui::{ListRow, Theme};

    fn metrics() -> Metrics {
        Metrics {
            font: gpui::font("Test"),
            font_size: px(14.),
            advance: px(10.),
            line_height: px(20.),
        }
    }

    fn run(text: &str) -> PopupRun {
        PopupRun {
            text: text.into(),
            key: None,
        }
    }

    /// The peek's ops put its title, buttons and `-` / `+` rows at their cells' pixels, the rows
    /// over a full-width quad, and the tab tooltip its text one blank in.
    #[test]
    fn the_peek_and_the_tab_tip_are_painted_at_their_cells_pixels() {
        use jed::gui::{PeekRow, PeekView};
        let chrome = Chrome {
            background: "editorHoverWidget.background",
            foreground: "editorHoverWidget.foreground",
            border: "editorHoverWidget.border",
            selected: None,
        };
        let peek = PeekView {
            rect: Rect::new(2, 3, 30, 5),
            inner: Rect::new(3, 4, 28, 3),
            chrome,
            title: " 1 line deleted".into(),
            stage: Rect::new(14, 4, 14, 1),
            close: Rect::new(28, 4, 3, 1),
            rows: vec![
                PeekRow {
                    added: false,
                    text: "old".into(),
                },
                PeekRow {
                    added: true,
                    text: "new".into(),
                },
            ],
            more: false,
        };
        let popups = EditorPopups {
            peek: Some(peek),
            tab_tip: Some((Rect::new(5, 1, 9, 1), "a.txt".into())),
            ..Default::default()
        };
        let ops = popup_ops(&Theme::dark_plus(true), &popups, point(px(0.), px(0.)), &metrics());
        let texts: Vec<(&str, usize, Pixels)> = ops
            .iter()
            .filter_map(|op| match op {
                Op::Text { text, col, y, .. } => Some((text.as_str(), *col, *y)),
                Op::Quad(..) => None,
            })
            .collect();
        assert_eq!(
            texts,
            [
                (" 1 line del", 3, px(80.)), // cut at the Stage button
                (PEEK_STAGE, 14, px(80.)),
                (PEEK_CLOSE, 28, px(80.)),
                ("- old", 4, px(100.)),
                ("+ new", 4, px(120.)),
                (" a.txt", 5, px(20.)),
            ]
        );
    }

    /// A list's paint ops put its box, mark, label, right-aligned detail and cut mark at the
    /// cells' pixels (workspace origin plus cell times the font's advance and line height).
    #[test]
    fn a_list_is_painted_at_its_cells_pixels() {
        let row = |selected, mark: Option<PopupRun>, label: &str, detail: Option<PopupRun>| ListRow {
            selected,
            mark,
            runs: vec![run(label)],
            detail,
        };
        let view = ListView {
            rect: Rect::new(4, 3, 20, 4),
            inner: Rect::new(5, 4, 18, 2),
            chrome: Chrome {
                background: "editorSuggestWidget.background",
                foreground: "editorSuggestWidget.foreground",
                border: "editorSuggestWidget.border",
                selected: Some("editorSuggestWidget.selectedBackground"),
            },
            rows: vec![
                row(true, Some(run("f")), "alpha", Some(run("int"))),
                row(false, None, "beta", None),
            ],
            top: 0,
            more_above: false,
            more_below: true,
        };
        let popups = EditorPopups {
            completion: Some(view),
            ..Default::default()
        };
        let origin = point(px(100.), px(50.));
        let ops = popup_ops(&Theme::dark_plus(true), &popups, origin, &metrics());
        let texts: Vec<(&str, usize, Pixels)> = ops
            .iter()
            .filter_map(|op| match op {
                Op::Text { text, col, y, .. } => Some((text.as_str(), *col, *y)),
                Op::Quad(..) => None,
            })
            .collect();
        // Window row 4 is y = 50 + 4 * 20. The detail ends at the inside's right edge (cell
        // 5 + 18 = 23): "int" starts at cell 20. The "…" is in the box's last row (6), three
        // cells from its right edge.
        assert_eq!(
            texts,
            [
                ("…", 21, px(170.)),
                ("f", 5, px(130.)),
                ("alpha", 7, px(130.)),
                ("int", 20, px(130.)),
                ("beta", 7, px(150.)),
            ]
        );
        // The first quad is the box: 20 x 4 cells from cell (4, 3).
        let Op::Quad(outer, _) = &ops[0] else {
            panic!("the box first")
        };
        assert_eq!(
            (outer.origin.x, outer.origin.y, outer.size.width, outer.size.height),
            (px(140.), px(110.), px(200.), px(80.))
        );
    }
}
