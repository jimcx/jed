//! An editor group's scroll bars and marks column as frontend-neutral cells: the geometry the app
//! lays out (`GroupBars`), the scroll each bar shows and the marks beside it (`App::group_bar_views`),
//! and the cells themselves as `Run`s (`vertical_rows`, `horizontal_rows`, `mark_rows`). The TUI
//! paints the same cells into its buffer through `jtui::scrollbar_draw`; jed-gui paints these runs.
//! The marks' computation lives here too, so neither frontend keeps its own copy.

use ratatui::layout::Rect;

use jtui::scrollbar_draw::{Look, Mark, ScrollBarHit};
use jtui::style::Style;

use crate::buffer::Buffer;
use crate::canvas::Canvas;
use crate::diff_view::DiffTab;
use crate::editor_rows::Run;
use crate::git::HunkKind;
use crate::layout::{BarHit, CellPos, CellRect, ScrollTarget};
use crate::mouse_target::BarPoint;
use crate::scrollbar::Scroll;
use crate::theme::Theme;
use crate::view::View;

/// How `target`'s thumb looks: dragged, under the pointer, or neither.
pub fn look(dragged: Option<ScrollTarget>, hover: Option<ScrollTarget>, target: ScrollTarget) -> Look {
    if dragged == Some(target) {
        Look::Active
    } else if hover == Some(target) {
        Look::Hover
    } else {
        Look::Normal
    }
}

/// The pointer at cell (`x`, `y`) on a bar's drawn `hit`: both frontends resolve it the same way
/// (the TUI's hit map, the GUI's frame geometry).
pub fn bar_point(target: ScrollTarget, hit: ScrollBarHit, x: u16, y: u16) -> BarPoint {
    let (along, len) = match target {
        ScrollTarget::Columns(_) => (x.saturating_sub(hit.track.x), hit.track.width),
        _ => (y.saturating_sub(hit.track.y), hit.track.height),
    };
    BarPoint {
        target,
        along,
        len,
        thumb: hit.thumb.map(|t| t.contains(along)),
    }
}

/// Where one bar goes in a group's editor area, and what it scrolls. `area` is the whole bar (a
/// diff tab's header row included); `track` is the part the thumb moves on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarPlace {
    pub target: ScrollTarget,
    pub area: Rect,
    pub track: Rect,
}

/// A group's bars and marks column, carved off `area` before its rows are laid out: the content
/// area left for them, the bars' places, and whether the horizontal bar's row was reserved (the
/// marks column's projection counts that row back in).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupBars {
    pub content: Rect,
    /// Whether the last row was kept for the horizontal bar (`take_row` may still have refused a
    /// too-short editor; the relayout check reads this, not the row).
    pub hbar: bool,
    pub vertical: Option<BarPlace>,
    pub marks: Option<Rect>,
    pub horizontal: Option<BarPlace>,
}

/// A bar as drawn for this frame: its scroll, its look and its cells (rows of runs relative to
/// `area`, blank base cells left out).
#[derive(Debug, Clone)]
pub struct BarView {
    /// The GUI's pixel bar (a text tab's vertical one): what its thumb is drawn from, in place
    /// of the cells' (`rows` then hold the track alone).
    pub px: Option<PxThumb>,
    pub target: ScrollTarget,
    pub area: CellRect,
    pub track: CellRect,
    pub base: Style,
    pub hit: BarHit,
    pub rows: Vec<Vec<Run>>,
}

/// A pixel bar's thumb inputs: the scroll, the fraction of a row the first row is scrolled up
/// and the look; `Scroll::thumb_px` places it on the track in pixels.
#[derive(Debug, Clone, Copy)]
pub struct PxThumb {
    pub scroll: Scroll,
    pub frac: f32,
    pub look: Look,
}

/// The marks column as drawn for this frame, as `BarView` is a bar.
#[derive(Debug, Clone)]
pub struct MarksView {
    pub area: CellRect,
    pub base: Style,
    pub rows: Vec<Vec<Run>>,
}

impl MarksView {
    /// Whether cell (`x`, `y`) is in the marks column.
    pub fn at(&self, x: u16, y: u16) -> bool {
        self.area.contains(CellPos { x, y })
    }
}

impl BarView {
    /// Whether cell (`x`, `y`) is on the bar's track (the part the thumb moves on).
    pub fn on_track(&self, x: u16, y: u16) -> bool {
        self.hit.track.contains(CellPos { x, y })
    }

    /// Whether cell (`x`, `y`) is anywhere on the bar (a diff tab's header row included).
    pub fn in_area(&self, x: u16, y: u16) -> bool {
        self.area.contains(CellPos { x, y })
    }
}

/// Every bar and the marks column a group draws.
#[derive(Debug, Clone, Default)]
pub struct GroupBarViews {
    pub vertical: Option<BarView>,
    pub marks: Option<MarksView>,
    pub horizontal: Option<BarView>,
    /// The sideways bar's decision (`GroupBars::hbar`) changed once the rows were laid out: the
    /// rows must be laid out again with the other reserve, as the TUI's second draw does.
    pub relayout: bool,
}

impl GroupBarViews {
    /// The bar that scrolls `target`, if this group has it.
    pub fn bar(&self, target: ScrollTarget) -> Option<&BarView> {
        [self.vertical.as_ref(), self.horizontal.as_ref()]
            .into_iter()
            .flatten()
            .find(|b| b.target == target)
    }
}

fn slider(look: Look, base: Style, theme: &Theme) -> Style {
    let key = match look {
        Look::Normal => "scrollbarSlider.background",
        Look::Hover => "scrollbarSlider.hoverBackground",
        Look::Active => "scrollbarSlider.activeBackground",
    };
    base.patch(theme.neutral(key))
}

/// The cells of a vertical bar: the whole `area` on `base` (a diff tab's header row in `header`),
/// then the thumb on `track` in `look`'s colour, a half block where it starts or ends mid-cell.
pub fn vertical_rows(
    area: Rect,
    track: Rect,
    scroll: Scroll,
    look: Look,
    base: Style,
    header: Option<Style>,
    theme: &Theme,
) -> Vec<Vec<Run>> {
    let mut canvas = Canvas::new(area);
    canvas.set_style(area, base);
    if let Some(h) = header {
        canvas.set_style(Rect { height: 1, ..area }, h);
    }
    canvas.set_style(track, base);
    let scroll = Scroll {
        shown: scroll.shown || look == Look::Active,
        ..scroll
    };
    if let (Some(t), Some(halves)) = (scroll.vthumb(track.height), scroll.vthumb_halves(track.height)) {
        let style = slider(look, base, theme);
        let half = Style {
            fg: style.bg,
            bg: base.bg,
            ..style
        };
        let (first, end) = (halves.start, halves.start + halves.len);
        for c in t.start..t.start + t.len {
            let y = track.y + c;
            let (top, bottom) = (2 * c >= first && 2 * c < end, 2 * c + 1 >= first && 2 * c + 1 < end);
            match (top, bottom) {
                (true, true) => canvas.set_style(Rect::new(track.x, y, 1, 1), style),
                (true, false) => {
                    canvas.set_stringn(track.x, y, "▀", 1, half);
                }
                _ => {
                    canvas.set_stringn(track.x, y, "▄", 1, half);
                }
            }
        }
    }
    canvas.runs(base)
}

/// The cells of a horizontal bar (one row): the whole `area` on `base`, then the thumb on `track`
/// as lower-half blocks in `look`'s colour.
pub fn horizontal_rows(
    area: Rect,
    track: Rect,
    scroll: Scroll,
    look: Look,
    base: Style,
    theme: &Theme,
) -> Vec<Vec<Run>> {
    let mut canvas = Canvas::new(area);
    canvas.set_style(area, base);
    canvas.set_style(track, base);
    let scroll = Scroll {
        shown: scroll.shown || look == Look::Active,
        ..scroll
    };
    if let Some(t) = scroll.thumb(track.width) {
        let style = slider(look, base, theme);
        let half = Style {
            fg: style.bg,
            bg: base.bg,
            ..style
        };
        for x in track.x + t.start..track.x + t.start + t.len {
            canvas.set_stringn(x, area.y, "▄", 1, half);
        }
    }
    canvas.runs(base)
}

/// The cells of the marks column: the whole `area` on `base` (a diff tab's header row in
/// `header`), then each mark's rows on `track` in its theme key's foreground colour, projected
/// through `scroll`.
pub fn mark_rows(
    area: Rect,
    track: Rect,
    scroll: Scroll,
    base: Style,
    header: Option<Style>,
    theme: &Theme,
    marks: &[Mark],
) -> Vec<Vec<Run>> {
    let mut canvas = Canvas::new(area);
    canvas.set_style(area, base);
    if let Some(h) = header {
        canvas.set_style(Rect { height: 1, ..area }, h);
    }
    canvas.set_style(track, base);
    if track.height == 0 {
        return canvas.runs(base);
    }
    let mut last: Option<(&str, Style)> = None;
    for mark in marks.iter().filter(|m| !m.lines.is_empty()) {
        let fill = match last {
            Some((key, fill)) if key == mark.key => fill,
            _ => {
                let fill = match theme.neutral(mark.key).fg {
                    Some(colour) => base.patch(Style::new().bg(colour)),
                    None => base,
                };
                last = Some((mark.key, fill));
                fill
            }
        };
        let first = scroll.cell(track.height, mark.lines.start);
        let last_cell = scroll.cell(track.height, mark.lines.end - 1);
        if first == last_cell {
            canvas.set_style(Rect::new(track.x, track.y + first, 1, 1), fill);
        } else {
            canvas.set_style(
                Rect {
                    y: track.y + first,
                    height: last_cell - first + 1,
                    ..track
                },
                fill,
            );
        }
    }
    canvas.runs(base)
}

/// A text tab's mark lines (`quick_diff`'s changes, staged or not): the lines of each change, or
/// the screen rows they take while wrapping.
pub fn text_marks(buf: &Buffer, view: &mut View, wrapping: bool) -> Vec<Mark> {
    let (revision, width, tab_width) = (view.revision, view.width, view.tab_width);
    buf.quick_diff
        .marks()
        .iter()
        .filter_map(|m| {
            let lines = buf.quick_diff.lines_of(&buf.rope, m)?;
            let lines = if wrapping {
                let start = view
                    .wrap
                    .row_of_line(&buf.rope, revision, lines.start, width, tab_width);
                let end = view.wrap.row_of_line(&buf.rope, revision, lines.end, width, tab_width);
                start..end
            } else {
                lines
            };
            Some(Mark {
                lines,
                key: m.theme_key(),
            })
        })
        .collect()
}

/// A diff tab's hunks as the marks column draws them: the rows of each hunk, from where it starts
/// in the aligned rows (review tabs count the thread blocks' rows too).
pub fn diff_marks(d: &DiffTab) -> Vec<Mark> {
    let starts = &d.aligned().starts;
    d.hunks()
        .iter()
        .enumerate()
        .filter_map(|(k, h)| {
            let start = *starts.get(k)?;
            let rows = if d.inline {
                h.old.len() + h.new.len()
            } else {
                h.old.len().max(h.new.len())
            };
            let key = match h.kind() {
                HunkKind::Added => "editorGutter.addedBackground",
                HunkKind::Deleted => "editorGutter.deletedBackground",
                HunkKind::Modified => "editorGutter.modifiedBackground",
            };
            let v = d.threads.blocks();
            Some(Mark {
                lines: v.visual_of_row(start)..v.visual_of_row(start + rows),
                key,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jtui::style::Rgb;
    use unicode_width::UnicodeWidthStr;

    fn theme() -> Theme {
        Theme::dark_plus(true)
    }

    /// The painted cells as (column, row, style), row by row.
    fn cells(rows: &[Vec<Run>]) -> Vec<(usize, usize, Style)> {
        let mut out = Vec::new();
        for (y, row) in rows.iter().enumerate() {
            for run in row {
                for col in run.col..run.col + run.text.width().max(1) {
                    out.push((col, y, run.style));
                }
            }
        }
        out
    }

    fn style_at(cells: &[(usize, usize, Style)], x: usize, y: usize) -> Option<Style> {
        cells.iter().find(|(cx, cy, _)| *cx == x && *cy == y).map(|c| c.2)
    }

    #[test]
    fn a_vertical_thumb_takes_the_look_s_colour_and_its_track_the_base() {
        let t = theme();
        let area = Rect::new(0, 0, 1, 10);
        let base = Style::new().bg(Rgb::hex(0x000001));
        for (look, want) in [
            (Look::Normal, Rgb::hex(0x424242)),
            (Look::Hover, Rgb::hex(0x4F4F4F)),
            (Look::Active, Rgb::hex(0x5E5E5E)),
        ] {
            let scroll = Scroll::rows(40, 10, 0);
            let rows = vertical_rows(area, area, scroll, look, base, None, &t);
            let thumb = scroll.thumb(10).expect("a thumb");
            let cells = cells(&rows);
            assert_eq!(
                style_at(&cells, 0, usize::from(thumb.start)).and_then(|s| s.bg),
                Some(want),
                "{look:?}"
            );
            assert_ne!(
                style_at(&cells, 0, 9).and_then(|s| s.bg),
                Some(want),
                "{look:?}: the track below the thumb stays plain"
            );
        }
    }

    #[test]
    fn a_thumb_that_ends_mid_row_is_a_half_block() {
        let t = theme();
        let area = Rect::new(0, 0, 1, 10);
        let base = Style::new().bg(Rgb::hex(0x000001));
        // A scroll whose half-row thumb starts on an odd half: the first cell is half covered.
        let halves = (1..500)
            .map(|top| Scroll::rows(1000, 7, top))
            .find_map(|s| {
                let t = s.vthumb_halves(10)?;
                (t.start % 2 == 1).then_some(t)
            })
            .expect("a half-row start");
        let scroll = (1..500)
            .map(|top| Scroll::rows(1000, 7, top))
            .find(|s| s.vthumb_halves(10).is_some_and(|t| t.start % 2 == 1))
            .unwrap();
        let rows = vertical_rows(area, area, scroll, Look::Normal, base, None, &t);
        let texts: Vec<_> = rows[0].iter().map(|r| r.text.as_str()).collect();
        assert!(
            texts.iter().any(|t| *t == "▀" || *t == "▄"),
            "a half block is drawn: {halves:?} {texts:?}"
        );
    }

    #[test]
    fn a_horizontal_thumb_is_lower_half_blocks() {
        let t = theme();
        let area = Rect::new(0, 0, 10, 1);
        let base = Style::new().bg(Rgb::hex(0x000001));
        let scroll = Scroll::rows(40, 10, 0);
        let rows = horizontal_rows(area, area, scroll, Look::Normal, base, &t);
        let thumb = scroll.thumb(10).expect("a thumb");
        let first = rows[0]
            .iter()
            .find(|r| r.col == usize::from(thumb.start))
            .expect("the thumb");
        assert!(first.text.chars().all(|c| c == '▄'), "{:?}", first.text);
        assert_eq!(first.style.fg, Some(Rgb::hex(0x424242)));
    }

    #[test]
    fn marks_colour_their_rows_with_the_key_s_foreground() {
        let t = theme();
        let area = Rect::new(0, 0, 1, 10);
        let base = Style::new().bg(Rgb::hex(0x000001));
        let key = "editorGutter.addedBackground";
        let marks = [Mark { lines: 2..3, key }, Mark { lines: 5..5, key }];
        let rows = mark_rows(area, area, Scroll::rows(10, 10, 0), base, None, &t, &marks);
        let cells = cells(&rows);
        assert_eq!(style_at(&cells, 0, 2).and_then(|s| s.bg), Some(Rgb::hex(0x487E02)));
        assert_ne!(style_at(&cells, 0, 1).and_then(|s| s.bg), Some(Rgb::hex(0x487E02)));
        assert_eq!(style_at(&cells, 0, 5), None, "an empty range draws nothing");
    }

    #[test]
    fn a_dragged_thumb_is_drawn_even_when_nothing_scrolls() {
        let t = theme();
        let area = Rect::new(0, 0, 1, 10);
        let base = Style::new();
        let s = Scroll {
            shown: false,
            ..Scroll::rows(5, 10, 0)
        };
        assert_eq!(s.thumb(10), None, "not shown: no thumb");
        let rows = vertical_rows(area, area, s, Look::Active, base, None, &t);
        assert!(rows.iter().any(|r| !r.is_empty()), "a dragged thumb is drawn anyway");
    }

    /// Paints the neutral runs back into a grid (base first, then each run's glyphs).
    fn grid(rows: &[Vec<Run>], area: Rect, base: Style) -> Vec<Vec<(String, Style)>> {
        let width = usize::from(area.width);
        let mut out = vec![vec![(" ".to_string(), base); width]; usize::from(area.height)];
        for (y, row) in rows.iter().enumerate() {
            for run in row {
                for (col, ch) in (run.col..).zip(run.text.chars()) {
                    if let Some(cell) = out.get_mut(y).and_then(|r| r.get_mut(col)) {
                        *cell = (ch.to_string(), run.style);
                    }
                }
            }
        }
        out
    }

    /// Every cell of the neutral runs matches what `jtui::scrollbar_draw` paints for the same
    /// bar: the GUI's bars are the TUI's cells.
    fn assert_same_cells(rows: &[Vec<Run>], area: Rect, base: Style, cells: &ratatui::buffer::Buffer) {
        let painted = grid(rows, area, base);
        for (y, row) in painted.iter().enumerate() {
            for (x, (symbol, style)) in row.iter().enumerate() {
                let cell = &cells[(area.x + x as u16, area.y + y as u16)];
                let want = style.to_ratatui(true);
                assert_eq!(cell.symbol(), symbol.as_str(), "cell ({x}, {y})");
                assert_eq!(
                    cell.fg,
                    want.fg.unwrap_or(ratatui::style::Color::Reset),
                    "cell ({x}, {y}) fg"
                );
                assert_eq!(
                    cell.bg,
                    want.bg.unwrap_or(ratatui::style::Color::Reset),
                    "cell ({x}, {y}) bg"
                );
            }
        }
    }

    #[test]
    fn the_neutral_bars_paint_the_tui_s_cells() {
        use jtui::scrollbar_draw::{render, render_marks, render_row};
        use ratatui::buffer::Buffer as Cells;

        // Thumbs that start or end on a half row: a `▄` at the start, a `▀` at the end.
        let half_cell = |start: bool| {
            (1..1000)
                .map(|top| Scroll::rows(1000, 7, top))
                .find(|s| {
                    s.vthumb_halves(10).is_some_and(|t| {
                        if start {
                            t.start % 2 == 1
                        } else {
                            t.start % 2 == 0 && (t.start + t.len) % 2 == 1
                        }
                    })
                })
                .expect("a half-row thumb")
        };
        let t = theme();
        let area = Rect::new(2, 3, 1, 10);
        for (look, scroll) in [
            (Look::Normal, Scroll::rows(40, 10, 0)),
            (Look::Hover, Scroll::rows(40, 10, 5)),
            (Look::Active, Scroll::rows(40, 10, 30)),
            (Look::Normal, Scroll::text(4, 10, 2)),
            (Look::Normal, half_cell(true)),
            (Look::Hover, half_cell(false)),
        ] {
            let base = t.neutral("editor");
            let rows = vertical_rows(area, area, scroll, look, base, None, &t);
            let mut cells = Cells::empty(area);
            render(&mut cells, area, scroll, look, t.get("editor"), &t);
            assert_same_cells(&rows, area, base, &cells);
        }
        // A diff tab's header row.
        let area = Rect::new(2, 3, 1, 10);
        let track = Rect {
            y: 4,
            height: 9,
            ..area
        };
        let scroll = Scroll::rows(40, 9, 3);
        let base = t.neutral("editor");
        let header = t.neutral("diffEditor.header");
        let rows = vertical_rows(area, track, scroll, Look::Normal, base, Some(header), &t);
        let mut cells = Cells::empty(area);
        cells.set_style(area, t.get("editor"));
        cells.set_style(Rect { height: 1, ..area }, t.get("diffEditor.header"));
        render(&mut cells, track, scroll, Look::Normal, t.get("editor"), &t);
        assert_same_cells(&rows, area, base, &cells);

        // The horizontal bar.
        let area = Rect::new(4, 7, 20, 1);
        let scroll = Scroll::rows(200, 20, 40);
        let base = t.neutral("editor");
        let rows = horizontal_rows(area, area, scroll, Look::Hover, base, &t);
        let mut cells = Cells::empty(area);
        render_row(&mut cells, area, scroll, Look::Hover, t.get("editor"), &t);
        assert_same_cells(&rows, area, base, &cells);

        // The marks column.
        let area = Rect::new(9, 1, 1, 10);
        let marks = [
            Mark {
                lines: 0..3,
                key: "editorGutter.addedBackground",
            },
            Mark {
                lines: 5..9,
                key: "editorGutter.deletedBackground",
            },
        ];
        let scroll = Scroll::rows(20, 10, 0);
        let base = t.neutral("editor");
        let rows = mark_rows(area, area, scroll, base, None, &t, &marks);
        let mut cells = Cells::empty(area);
        render_marks(&mut cells, area, scroll, t.get("editor"), &t, &marks);
        assert_same_cells(&rows, area, base, &cells);
    }

    #[test]
    fn look_reads_the_drag_then_the_hover() {
        let target = ScrollTarget::Group(1u64);
        assert_eq!(look(Some(target), Some(target), target), Look::Active);
        assert_eq!(look(None, Some(target), target), Look::Hover);
        assert_eq!(look(None, None, ScrollTarget::Group(2u64)), Look::Normal);
    }
}
