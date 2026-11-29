//! The editor as a gpui `Element`: it measures the font's cell, asks the `App` for the visible
//! rows (`editor_layout`, the same row model the terminal UI paints) and paints them as quads and
//! shaped text on a fixed grid, then reports what it drew (`Frame`) back to the `Root` for the
//! mouse and the input method. Each run is shaped at its cell with a forced advance, so
//! proportional fallback glyphs and wide characters can't drift the grid.

use gpui::{
    App, Bounds, DispatchPhase, Element, ElementId, Entity, Font, GlobalElementId, Hsla, InspectorElementId, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, SharedString,
    StrikethroughStyle, TextAlign, TextRun, UnderlineStyle, Window, fill, point, px, relative, size,
};
use jed::gui::jtui::style::{Mods, Rgb, Style};
use jed::gui::{CursorStyle, EditorGrid, EditorRows, Run};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::root::{Pointer, Root};

/// The font's cell: what the grid is measured in.
#[derive(Clone)]
pub struct Metrics {
    pub font: Font,
    pub font_size: Pixels,
    /// The width of one cell (the advance of `m`).
    pub advance: Pixels,
    pub line_height: Pixels,
}

impl Metrics {
    /// Measures `family` at `size` points. A family that can't be resolved falls back as gpui
    /// does; a degenerate measure falls back to a plausible cell, never zero.
    pub fn measure(window: &Window, family: &str, size: f32) -> Metrics {
        let font = gpui::font(SharedString::from(family.to_string()));
        let font_size = px(size);
        let system = window.text_system();
        let id = system.resolve_font(&font);
        let advance = system.em_advance(id, font_size).unwrap_or(font_size * 0.6);
        let height = system.ascent(id, font_size) - system.descent(id, font_size);
        Metrics {
            font,
            font_size,
            advance: advance.max(px(1.)),
            line_height: height.ceil().max(font_size),
        }
    }

    /// The (columns, rows) that fit `bounds`, at least one each.
    pub fn cells(&self, bounds: Bounds<Pixels>) -> (usize, usize) {
        let cols = (bounds.size.width / self.advance).floor().max(1.) as usize;
        let rows = (bounds.size.height / self.line_height).floor().max(1.) as usize;
        (cols, rows)
    }
}

/// What the last paint laid out, kept by the `Root` to turn pixels into cells and cells into
/// pixels (clicks, drags, the input method's popup).
#[derive(Clone)]
pub struct Frame {
    pub bounds: Bounds<Pixels>,
    pub metrics: Metrics,
    pub grid: EditorGrid,
    /// The primary cursor's cell in the text area.
    pub cursor: Option<(usize, usize)>,
}

impl Frame {
    /// The cell (gutter included, from the area's top left) under `p`; negative above or left of
    /// the area.
    pub fn cell_at(&self, p: Point<Pixels>) -> (i32, i32) {
        let d = p - self.bounds.origin;
        (
            (d.x / self.metrics.advance).floor() as i32,
            (d.y / self.metrics.line_height).floor() as i32,
        )
    }

    /// The top left pixel of text-area cell (`col`, `row`).
    pub fn text_cell_origin(&self, col: usize, row: usize) -> Point<Pixels> {
        let m = &self.metrics;
        self.bounds.origin
            + point(
                m.advance * (self.grid.gutter_cols + col) as f32,
                m.line_height * row as f32,
            )
    }
}

/// The editor's element: fills its parent, paints the `Root`'s active text tab.
pub struct EditorElement {
    root: Entity<Root>,
}

impl EditorElement {
    pub fn new(root: Entity<Root>) -> Self {
        Self { root }
    }

    /// Reports the pointer over the editor to the root, in cells: presses and the wheel inside
    /// the bounds, moves and the release anywhere (a drag leaves the window's edge).
    fn listen(&self, frame: &Frame, window: &mut Window) {
        let (root, f) = (self.root.clone(), frame.clone());
        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && ev.button == MouseButton::Left && f.bounds.contains(&ev.position) {
                root.update(cx, |r, cx| {
                    r.pointer(Pointer::Down, ev.position, ev.modifiers, window, cx)
                });
            }
        });
        let (root, f) = (self.root.clone(), frame.clone());
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            let dragging = ev.pressed_button == Some(MouseButton::Left);
            if dragging || f.bounds.contains(&ev.position) {
                let kind = if dragging { Pointer::Drag } else { Pointer::Moved };
                root.update(cx, |r, cx| r.pointer(kind, ev.position, ev.modifiers, window, cx));
            }
        });
        let (root, f) = (self.root.clone(), frame.clone());
        window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && ev.button == MouseButton::Left {
                let _ = &f;
                root.update(cx, |r, cx| {
                    r.pointer(Pointer::Up, ev.position, ev.modifiers, window, cx)
                });
            }
        });
        let (root, f) = (self.root.clone(), frame.clone());
        window.on_mouse_event(move |ev: &ScrollEvent, phase, _window, cx| {
            if phase == DispatchPhase::Bubble && f.bounds.contains(&ev.position) {
                // Positive is content moving down (scrolling up).
                let lines = match ev.delta {
                    ScrollDelta::Lines(l) => l.y,
                    ScrollDelta::Pixels(p) => p.y / f.metrics.line_height,
                };
                root.update(cx, |r, cx| r.wheel(lines, ev.position, ev.modifiers, cx));
            }
        });
    }
}

/// What `prepaint` hands to `paint`.
pub struct Laid {
    frame: Frame,
    rows: Option<EditorRows>,
    cursor_color: Hsla,
    /// The theme's `editor` style: the background of a view that isn't text.
    editor: Style,
    cursor_style: CursorStyle,
}

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = Laid;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = gpui::Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Laid {
        let (family, font_size) = {
            let s = &self.root.read(cx).app.settings;
            (s.font_family.clone(), s.font_size)
        };
        let metrics = Metrics::measure(window, &family, font_size);
        let (cols, height) = metrics.cells(bounds);
        let (rows, cursor_color, cursor_style, editor) = self.root.update(cx, |root, _| {
            let rows = root.app.editor_layout(cols, height);
            let theme = &root.app.theme;
            let editor = theme.neutral("editor");
            let color = theme
                .neutral("editorCursor.foreground")
                .fg
                .or(editor.fg)
                .map_or_else(Hsla::default, hsla);
            (rows, color, root.app.settings.cursor_style, editor)
        });
        let grid = EditorGrid {
            gutter_cols: rows.as_ref().map_or(0, |r| r.gutter_cols),
            text_cols: rows.as_ref().map_or(cols, |r| r.text_cols),
            rows: height,
        };
        let frame = Frame {
            bounds,
            metrics,
            grid,
            cursor: rows.as_ref().and_then(|r| r.cursor),
        };
        Laid {
            frame,
            rows,
            cursor_color,
            editor,
            cursor_style,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        laid: &mut Laid,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.root.read(cx).focus.clone();
        window.handle_input(&focus, gpui::ElementInputHandler::new(bounds, self.root.clone()), cx);
        let frame = laid.frame.clone();
        self.root.update(cx, |root, _| root.frame = Some(frame.clone()));
        self.listen(&frame, window);

        match &laid.rows {
            Some(rows) => paint_rows(rows, laid, window, cx),
            // Not a text tab: the other tab kinds are later subtasks.
            None => window.paint_quad(fill(bounds, laid.editor.bg.map_or_else(Hsla::default, hsla))),
        }
        self.root.update(cx, |root, _| root.app.after_frame());
    }
}

/// A theme colour as gpui's.
fn hsla(c: Rgb) -> Hsla {
    gpui::rgb(u32::from(c.0) << 16 | u32::from(c.1) << 8 | u32::from(c.2)).into()
}

/// A style's colours with `base` for what it leaves open: (foreground, background if any).
/// Reversed swaps them, the editor's own colours standing in for an open side (a theme with
/// neither gives transparent black: colours come from the theme only).
fn colors(style: &Style, base: &Style) -> (Hsla, Option<Hsla>) {
    let fg = style.fg.or(base.fg).map_or_else(Hsla::default, hsla);
    if style.mods.contains(Mods::REVERSED) {
        let swapped_fg = style.bg.or(base.bg).map_or_else(Hsla::default, hsla);
        return (swapped_fg, Some(fg));
    }
    (fg, style.bg.map(hsla))
}

/// `text` split into the pieces shaped on their own: each grapheme that isn't one single-width
/// char (a wide char, a cluster) alone, the rest in stretches. Each is (the cell it starts at,
/// its text, its cells wide, forced to that width as one cell).
fn pieces(text: &str) -> Vec<(usize, &str, usize, bool)> {
    let mut out = Vec::new();
    let mut cell = 0;
    // Where the stretch of plain chars being collected starts: (byte, cell).
    let mut stretch: Option<(usize, usize)> = None;
    for (at, g) in text.grapheme_indices(true) {
        if g.width() == 1 && g.chars().count() == 1 {
            stretch.get_or_insert((at, cell));
            cell += 1;
            continue;
        }
        if let Some((byte, start)) = stretch.take() {
            out.push((start, &text[byte..at], cell - start, true));
        }
        let w = g.width().max(1);
        out.push((cell, g, w, false));
        cell += w;
    }
    if let Some((byte, start)) = stretch {
        out.push((start, &text[byte..], cell - start, true));
    }
    out
}

/// Paints `text` starting at cell `col` of the row at `y`: its background (when it has one), then
/// the glyphs. `text_x` is the x of cell 0.
#[allow(clippy::too_many_arguments)]
fn paint_text(
    text: &str,
    col: usize,
    style: &Style,
    base: &Style,
    (text_x, y): (Pixels, Pixels),
    m: &Metrics,
    window: &mut Window,
    cx: &mut App,
) {
    let (fg, bg) = colors(style, base);
    let cells = text.width();
    let x = text_x + m.advance * col as f32;
    if let Some(bg) = bg
        && (style.mods.contains(Mods::REVERSED) || style.bg != base.bg)
    {
        let bounds = gpui::Bounds::new(point(x, y), size(m.advance * cells as f32, m.line_height));
        window.paint_quad(fill(bounds, bg));
    }
    let underline = (style.mods.contains(Mods::UNDERLINED) || style.underline.is_some()).then(|| UnderlineStyle {
        thickness: px(1.),
        color: Some(style.underline.map_or(fg, hsla)),
        // A coloured underline is a squiggle (diagnostics, spelling).
        wavy: style.underline.is_some(),
    });
    let strikethrough = style.mods.contains(Mods::CROSSED_OUT).then(|| StrikethroughStyle {
        thickness: px(1.),
        color: Some(fg),
    });
    let mut font = m.font.clone();
    if style.mods.contains(Mods::BOLD) {
        font = font.bold();
    }
    if style.mods.contains(Mods::ITALIC) {
        font = font.italic();
    }
    for (cell, piece, width, one_cell) in pieces(text) {
        if underline.is_none() && piece.trim().is_empty() {
            continue;
        }
        let run = TextRun {
            len: piece.len(),
            font: font.clone(),
            color: fg,
            background_color: None,
            underline,
            strikethrough,
        };
        // One cell of advance per char, or the piece's own width for a single wide grapheme.
        let force = if one_cell { m.advance } else { m.advance * width as f32 };
        let line =
            window
                .text_system()
                .shape_line(SharedString::from(piece.to_string()), m.font_size, &[run], Some(force));
        let at = point(x + m.advance * cell as f32, y);
        // A paint failure is a missing glyph at worst; the frame goes on.
        let _ = line.paint(at, m.line_height, TextAlign::Left, None, window, cx);
    }
}

/// The grapheme of `run` drawn at text column `col`, if it covers it.
fn char_at(run: &Run, col: usize) -> Option<&str> {
    let mut at = run.col;
    for g in run.text.graphemes(true) {
        let w = g.width().max(1);
        if (at..at + w).contains(&col) {
            return Some(g);
        }
        at += w;
    }
    None
}

/// Paints the whole layout: backgrounds, gutter, rulers, runs, then the primary cursor.
fn paint_rows(rows: &EditorRows, laid: &Laid, window: &mut Window, cx: &mut App) {
    let f = &laid.frame;
    let m = &f.metrics;
    let origin = f.bounds.origin;
    let width = f.bounds.size.width;
    let text_x = origin.x + m.advance * rows.gutter_cols as f32;
    window.paint_quad(fill(f.bounds, rows.base.bg.map_or_else(Hsla::default, hsla)));
    let ruler_color = rows.ruler_style.fg.or(rows.ruler_style.bg).map(hsla);
    for (i, row) in rows.rows.iter().enumerate() {
        let y = origin.y + m.line_height * i as f32;
        if row.style.bg.is_some() && row.style.bg != rows.base.bg {
            let bounds = gpui::Bounds::new(point(origin.x, y), size(width, m.line_height));
            window.paint_quad(fill(bounds, row.style.bg.map_or_else(Hsla::default, hsla)));
        }
        if let Some((text, style)) = &row.number {
            paint_text(
                text,
                0,
                &rows.base.patch(*style),
                &rows.base,
                (origin.x, y),
                m,
                window,
                cx,
            );
        }
        if let Some((glyph, style)) = &row.marker {
            let col = rows.gutter_cols.saturating_sub(1);
            paint_text(
                glyph,
                col,
                &rows.base.patch(*style),
                &rows.base,
                (origin.x, y),
                m,
                window,
                cx,
            );
        }
        // Rulers show only where no text is.
        if let Some(color) = ruler_color {
            for &col in &rows.rulers {
                let covered = row.runs.iter().any(|r| r.col <= col && col < r.col + r.text.width());
                if !covered {
                    let bounds =
                        gpui::Bounds::new(point(text_x + m.advance * col as f32, y), size(px(1.), m.line_height));
                    window.paint_quad(fill(bounds, color));
                }
            }
        }
        for run in &row.runs {
            paint_text(&run.text, run.col, &run.style, &rows.base, (text_x, y), m, window, cx);
        }
    }
    if let Some((col, row)) = rows.cursor {
        let at = f.text_cell_origin(col, row);
        match laid.cursor_style {
            CursorStyle::Line => {
                window.paint_quad(fill(
                    gpui::Bounds::new(at, size(px(2.), m.line_height)),
                    laid.cursor_color,
                ));
            }
            CursorStyle::Underline => {
                window.paint_quad(fill(
                    gpui::Bounds::new(at + point(px(0.), m.line_height - px(2.)), size(m.advance, px(2.))),
                    laid.cursor_color,
                ));
            }
            CursorStyle::Block => {
                window.paint_quad(fill(
                    gpui::Bounds::new(at, size(m.advance, m.line_height)),
                    laid.cursor_color,
                ));
                // The character under it, in the editor's background.
                let under = rows
                    .rows
                    .get(row)
                    .and_then(|r| r.runs.iter().find_map(|run| char_at(run, col)));
                if let Some(g) = under {
                    let inverse = Style {
                        fg: rows.base.bg,
                        ..Style::new()
                    };
                    paint_text(
                        g,
                        col,
                        &inverse,
                        &rows.base,
                        (text_x, origin.y + m.line_height * row as f32),
                        m,
                        window,
                        cx,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_one_piece_and_wide_chars_stand_alone() {
        assert_eq!(pieces("hello"), vec![(0, "hello", 5, true)]);
        assert_eq!(
            pieces("a世b"),
            vec![(0, "a", 1, true), (1, "世", 2, false), (3, "b", 1, true)]
        );
        assert_eq!(pieces(""), vec![]);
        // A combining mark makes a cluster of its own, one cell wide.
        assert_eq!(pieces("e\u{301}x"), vec![(0, "e\u{301}", 1, false), (1, "x", 1, true)]);
    }

    #[test]
    fn colours_reverse_with_the_editor_colours_for_open_sides() {
        let base = Style::new().fg(Rgb(1, 1, 1)).bg(Rgb(2, 2, 2));
        let (fg, bg) = colors(&Style::new().fg(Rgb(9, 9, 9)), &base);
        assert_eq!((fg, bg), (hsla(Rgb(9, 9, 9)), None));
        let reversed = Style::new().add_modifier(Mods::REVERSED);
        let (fg, bg) = colors(&reversed, &base);
        assert_eq!((fg, bg), (hsla(Rgb(2, 2, 2)), Some(hsla(Rgb(1, 1, 1)))));
    }
}
