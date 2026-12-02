//! Where an editor popup goes, in cells and with no drawing: `cell_of` finds a buffer position's
//! cell in a view's text area, `diff_cell_of` the same on a review diff, `place` the popup's rect
//! around it (clipped to the editor), `tip_rect` the tab tooltip's row, `bulb_rect` the code
//! action lightbulb's two gutter cells. The terminal's `ui` places with these; the GUI's
//! `app/gui_popups.rs` maps its model anchors with `cell_of` / `diff_cell_of` / `bulb_rect`.

use ratatui::layout::Rect;
use ropey::Rope;

use crate::buffer::pos::{self, ByteIdx};
use crate::view::View;

/// Which side of the anchor's row a popup goes on when it fits there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Above (the hover, as VS Code).
    Above,
    /// Below (the completion list).
    Below,
}

/// The cell of `at` on a review diff tab laid out as `hit` (`diff_rows`' hit, in the cells it was
/// laid out in): the row showing `at`'s line, in the right side's text column; `None` when that
/// row is off screen.
pub fn diff_cell_of(
    rope: &Rope,
    d: &crate::diff_view::DiffTab,
    hit: &crate::layout::DiffHit,
    at: ByteIdx,
    tab_width: usize,
) -> Option<(u16, u16)> {
    let line = pos::line_of(rope, at);
    let rows = d.rows();
    let mut shown = d.threads.blocks().walk(d.top, hit.rows.height as usize, rows.len());
    let row = shown.position(|s| matches!(s, crate::review_blocks::Spot::Row(r) if rows[r].right == Some(line)))?;
    let col = pos::display_col(rope, at, tab_width).0;
    let x = (col.saturating_sub(d.left_col) as u16).min(hit.rows.width.saturating_sub(1));
    Some((hit.text_x[1] + x, hit.rows.y + row as u16))
}

/// The screen cell of `at` in `view`, whose text was drawn in `text`; `None` when its row is
/// off screen. While wrapping, `at`'s row is one of its line's rows (`wrap::Layout`) and its
/// screen row counts the wrapped rows above it; otherwise a line is one row. A column scrolled
/// off to either side is pulled to the text's edge.
pub fn cell_of(rope: &Rope, view: &mut View, text: Rect, at: ByteIdx, tab_width: usize) -> Option<(u16, u16)> {
    if text.width == 0 || text.height == 0 {
        return None;
    }
    let line = pos::line_of(rope, at);
    if view.wrapping && view.width > 0 {
        let (revision, width) = (view.revision, view.width);
        let start = pos::line_start(rope, line);
        let (sub, within, row_col) = {
            let layout = view.wrap.layout(rope, revision, line, width, tab_width);
            let (sub, within) = layout.row_of(ByteIdx(at.0.saturating_sub(start.0)));
            (sub, within, layout.rows()[sub].col.0)
        };
        let row = crate::ui::row_screen_row(view, rope, revision, line, sub, tab_width)?;
        let x = (row_col + within.0).min(text.width as usize - 1);
        return Some((text.x + x as u16, text.y + row as u16));
    }
    let top = view.top_line();
    if line < top || line >= top + text.height as usize {
        return None;
    }
    let col = pos::display_col(rope, at, tab_width).0;
    let x = col.saturating_sub(view.left_col).min(text.width as usize - 1);
    Some((text.x + x as u16, text.y + (line - top) as u16))
}

/// Where a `width` × `height` popup (border included) goes for the anchor cell in `area`: on the
/// `prefer` side of the anchor's row if it fits there, else on the other side if it fits there,
/// else on the side with more room, its height cut to that. Its left edge is at the anchor,
/// moved left to stay in `area` (its width cut to `area`'s). `None` without room for a border
/// and one row.
pub fn place(area: Rect, (ax, ay): (u16, u16), width: u16, height: u16, prefer: Side) -> Option<Rect> {
    let above = ay.saturating_sub(area.y);
    let below = (area.y + area.height).saturating_sub(ay + 1);
    let (first, second) = match prefer {
        Side::Above => ((Side::Above, above), (Side::Below, below)),
        Side::Below => ((Side::Below, below), (Side::Above, above)),
    };
    let (side, room) = if first.1 >= height {
        first
    } else if second.1 >= height {
        second
    } else if first.1 >= second.1 {
        first
    } else {
        second
    };
    let height = height.min(room);
    let width = width.min(area.width);
    if height < 3 || width < 3 {
        return None;
    }
    let y = match side {
        Side::Above => ay - height,
        Side::Below => ay + 1,
    };
    let x = ax.min(area.x + area.width - width).max(area.x);
    Some(Rect { x, y, width, height })
}

/// What `bulb_rect` needs of a group: its editor and text areas, whether it wraps, and the
/// line the lightbulb is on.
#[derive(Debug, Clone, Copy)]
pub struct BulbSpot {
    pub editor: Rect,
    pub text: Rect,
    pub wrapping: bool,
    pub line: usize,
}

/// The lightbulb's cells: over the gutter's first two cells (a space and the widest numbers'
/// first digit) in the row of `spot.line`. `None` without a gutter that wide or with the line
/// off screen.
pub fn bulb_rect(view: &mut View, rope: &Rope, revision: u64, tab_width: usize, spot: BulbSpot) -> Option<Rect> {
    let BulbSpot {
        editor,
        text,
        wrapping,
        line,
    } = spot;
    if text.x < editor.x + 2 {
        return None;
    }
    let row = if wrapping {
        crate::ui::line_screen_row(view, rope, revision, line, tab_width)
    } else {
        line.checked_sub(view.top_line())
    }?;
    (row < text.height as usize).then(|| Rect::new(editor.x, text.y + row as u16, 2, 1))
}

/// Where the tab tooltip of `width_text` cells (plus a blank either side) goes: one row under a
/// tab bar `bar` (above it for a bar at the bottom of the screen in the touch layout, which would
/// otherwise cover the status bar's neighbour), starting at the tab's `x0`, moved left to stay in
/// `screen` and cut at its edge. `None` when there is no room.
pub fn tip_rect(screen: Rect, bar: Rect, x0: u16, width_text: usize, touch_bottom: bool) -> Option<Rect> {
    let y = if touch_bottom {
        bar.y.checked_sub(1)?
    } else {
        bar.y + bar.height.max(1)
    };
    if y >= screen.bottom() || screen.width < 3 {
        return None;
    }
    let width = (width_text as u16 + 2).min(screen.width);
    let x = x0.min(screen.right().saturating_sub(width)).max(screen.x);
    Some(Rect { x, y, width, height: 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tip_goes_under_its_tab_and_stays_in_the_screen() {
        let screen = Rect::new(0, 0, 40, 10);
        let bar = Rect::new(0, 2, 40, 1);
        assert_eq!(tip_rect(screen, bar, 5, 10, false), Some(Rect::new(5, 3, 12, 1)));
        // Too far right: moved left; too long: cut.
        assert_eq!(tip_rect(screen, bar, 35, 10, false), Some(Rect::new(28, 3, 12, 1)));
        assert_eq!(tip_rect(screen, bar, 5, 100, false), Some(Rect::new(0, 3, 40, 1)));
        // A bottom bar in the touch layout: above it; none under the screen's last row.
        assert_eq!(tip_rect(screen, bar, 5, 10, true), Some(Rect::new(5, 1, 12, 1)));
        assert_eq!(tip_rect(screen, Rect::new(0, 9, 40, 1), 5, 10, false), None);
    }

    #[test]
    fn placement_prefers_its_side_then_the_other_then_the_roomier() {
        let area = Rect::new(10, 0, 40, 20);
        // Room above row 8 for 6 rows: above, left edge at the anchor.
        assert_eq!(place(area, (15, 8), 12, 6, Side::Above), Some(Rect::new(15, 2, 12, 6)));
        // Not above row 3 (3 rows): below.
        assert_eq!(place(area, (15, 3), 12, 6, Side::Above), Some(Rect::new(15, 4, 12, 6)));
        assert_eq!(place(area, (15, 3), 12, 6, Side::Below), Some(Rect::new(15, 4, 12, 6)));
        // Below doesn't fit at row 17: above.
        assert_eq!(
            place(area, (15, 17), 12, 6, Side::Below),
            Some(Rect::new(15, 11, 12, 6))
        );
        // Fits neither side (8 above, 11 below): the roomier, cut.
        assert_eq!(
            place(area, (15, 8), 12, 15, Side::Above),
            Some(Rect::new(15, 9, 12, 11))
        );
        // Near the right edge: moved left; too wide: cut to the area.
        assert_eq!(place(area, (45, 8), 12, 6, Side::Above), Some(Rect::new(38, 2, 12, 6)));
        assert_eq!(place(area, (45, 8), 60, 6, Side::Above), Some(Rect::new(10, 2, 40, 6)));
        // No room for a border and a row.
        assert_eq!(place(Rect::new(0, 0, 40, 3), (5, 1), 12, 6, Side::Above), None);
    }

    #[test]
    fn anchor_cells_follow_the_view() {
        let rope = Rope::from_str("ab\n\tcd\nlast\n");
        let mut view = View::new();
        let text = Rect::new(5, 1, 10, 2);
        assert_eq!(cell_of(&rope, &mut view, text, ByteIdx(1), 4), Some((6, 1)));
        assert_eq!(
            cell_of(&rope, &mut view, text, ByteIdx(4), 4),
            Some((9, 2)),
            "after a tab"
        );
        assert_eq!(cell_of(&rope, &mut view, text, ByteIdx(7), 4), None, "below the view");
        view.left_col = 3;
        assert_eq!(
            cell_of(&rope, &mut view, text, ByteIdx(1), 4),
            Some((5, 1)),
            "pulled to the edge"
        );
    }

    /// While wrapping a position's screen cell counts its line's rows: a byte on a continuation
    /// row is on the screen row below the first one, at the line's indentation plus its column
    /// within the row, and a top scrolled into the line's rows moves them up.
    #[test]
    fn anchor_cells_follow_the_wrapped_rows() {
        let rope = Rope::from_str("  aaaa bbbb cccc\ndddd\n");
        let mut view = View::new();
        (view.width, view.height) = (6, 6);
        view.wrapping = true;
        let text = Rect::new(3, 1, 10, 6);
        // Line 0 is three rows at width 6: "  aaaa " / "bbbb " / "cccc" (each continuation
        // row starting at its two-space indentation).
        assert_eq!(cell_of(&rope, &mut view, text, ByteIdx(4), 4), Some((7, 1)));
        assert_eq!(
            cell_of(&rope, &mut view, text, ByteIdx(7), 4),
            Some((5, 2)),
            "the second row's first byte, in its indentation"
        );
        assert_eq!(
            cell_of(&rope, &mut view, text, ByteIdx(9), 4),
            Some((7, 2)),
            "two columns into the second row's text"
        );
        assert_eq!(
            cell_of(&rope, &mut view, text, ByteIdx(15), 4),
            Some((8, 3)),
            "the last grapheme"
        );
        assert_eq!(
            cell_of(&rope, &mut view, text, ByteIdx(16), 4),
            Some((9, 3)),
            "the line's end is on its last row"
        );
        // Past the text's width: pulled to its edge.
        assert_eq!(
            cell_of(&rope, &mut view, Rect::new(3, 1, 6, 6), ByteIdx(16), 4),
            Some((8, 3))
        );

        // Scrolled into the line's second row: the first row is off screen.
        view.set_top(&rope, 0, 1);
        assert_eq!(cell_of(&rope, &mut view, text, ByteIdx(4), 4), None);
        assert_eq!(cell_of(&rope, &mut view, text, ByteIdx(7), 4), Some((5, 1)));
        assert_eq!(cell_of(&rope, &mut view, text, ByteIdx(16), 4), Some((9, 2)));
    }
}
