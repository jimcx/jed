//! A view onto a buffer: its selections and scroll position.

use std::sync::Arc;

use ropey::Rope;

use crate::buffer::change::{Assoc, ChangeSet};
use crate::buffer::pos::{self, ByteIdx};
use crate::column::ColumnBox;
use crate::pairs::AutoClosed;
use crate::selection::{Selection, Selections};
use crate::wrap::Wrap;

/// A view's scroll as the GUI animates it: the model is already at its target, so the animation
/// only changes where `fit` lays the rows out (`View::draw_at`), and restores the target after.
#[derive(Debug, Clone, Default)]
struct ScrollDraw {
    /// Lay the next frames' rows out at this absolute row (`View::top_rows`) instead of the target.
    at: Option<f64>,
    /// The target anchor (line, sub-row, offset, start byte) while laid out at `at`.
    saved: Option<(usize, usize, f32, ByteIdx)>,
    /// The target's absolute row as of the last `fit` (before `at` was applied).
    target: f64,
    /// A pointer scrolled (wheel, thumb drag, touch) since the last `fit`: it never animates.
    pointer: bool,
    /// `pointer` as the last `fit` saw it.
    target_pointer: bool,
    /// A pixel frontend lays this view out (`track_target`): only then does `fit` compute
    /// `target`, which walks the wrap counts; the terminal's frames pay nothing for it.
    track: bool,
}

#[derive(Debug, Clone)]
pub struct View {
    pub selections: Selections,
    top_line: usize,
    /// The sub-row within `top_line` at the top of the view: 0 unless lines are wrapped.
    top_row: usize,
    /// How far the first shown row is scrolled up, as a fraction of a row (0 <= x < 1): a pixel
    /// frontend's smooth scrolling (the GUI draws it as `top_frac * line_height`). The terminal
    /// never sets it. Reset by anything that sets the anchor (reveals, commands, bar clicks),
    /// kept by `fit` and `map_through`; 0 on the first and last row.
    top_frac: f32,
    /// What a frontend's scroll animation reads and drives (`ScrollDraw`).
    draw: ScrollDraw,
    /// Start of `top_line`, so the viewport can follow edits made in other views.
    top_byte: ByteIdx,
    pub left_col: usize,
    /// The widest line drawn so far, written by drawing: how far sideways scrolling goes.
    pub scroll_width: crate::scrollbar::ScrollWidth,
    /// Text area size from the last render, used by page movement.
    pub height: usize,
    pub width: usize,
    /// Whether the last frame wrapped lines, and the revision / tab width its rows were laid
    /// out for: written by drawing, read by scrolling (`scroll_lines`, `TextScroll`).
    pub wrapping: bool,
    pub revision: u64,
    pub tab_width: usize,
    /// Set by commands that move the cursor; the next render scrolls it into view.
    pub reveal_cursor: bool,
    /// Set by Cmd+D and friends: the next render shows this range, centred if it's off screen
    /// (VS Code's `revealRangeInCenterIfOutsideViewport`). Wins over `reveal_cursor`.
    pub reveal_range: Option<(ByteIdx, ByteIdx)>,
    /// Set by add cursor above / below and column select: the next render scrolls just enough
    /// to show this position (the newest cursor, not the primary). Wins over `reveal_cursor`.
    pub reveal_pos: Option<ByteIdx>,
    /// The last column (box) select, so the next one grows the same box.
    pub column: Option<ColumnBox>,
    /// Cmd+U: earlier selection lists, separate from text undo.
    pub cursor_history: CursorHistory,
    /// Closers this view auto-inserted that typing can still step over (`pairs`).
    pub auto_closed: AutoClosed,
    /// The brackets drawn highlighted, cached between frames (`brackets::Matches`).
    pub brackets: crate::brackets::Matches,
    /// The primary selection's text elsewhere in the buffer, drawn highlighted, cached between
    /// frames (`occurrences::Occurrences`).
    pub occurrences: crate::occurrences::Occurrences,
    /// The lines' screen rows at the view's width, kept across edits (`wrap::Wrap`).
    pub wrap: Wrap,
}

/// VS Code's cursor undo stack. Every selection change that isn't part of a text change pushes
/// the list from before it (consecutive duplicates once, at most `CURSOR_HISTORY` entries); any
/// text change, in this view or another on the same buffer, clears it. The app records changes
/// once per input event (`App::sync_views`), comparing against `seen`.
#[derive(Debug, Clone)]
pub struct CursorHistory {
    undo: Vec<CursorState>,
    /// The selections at the end of the last recorded event.
    seen: Selections,
}

/// What Cmd+U restores: the selections and the scroll position that went with them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorState {
    pub selections: Selections,
    pub top_line: usize,
    pub left_col: usize,
}

/// VS Code keeps 50.
const CURSOR_HISTORY: usize = 50;

impl CursorHistory {
    fn new(selections: &Selections) -> Self {
        Self {
            undo: Vec::new(),
            seen: selections.clone(),
        }
    }

    /// The text changed: nothing before it can be restored.
    pub fn reset(&mut self, current: &Selections) {
        self.undo.clear();
        self.seen.clone_from(current);
    }

    /// The first half of a `reset` around a text change: drops the history's share of the
    /// selection list, so the change can edit the list in place instead of copying it.
    fn release(&mut self) {
        self.undo.clear();
        self.seen = Selections::single(Selection::cursor(ByteIdx(0)));
    }

    /// Records a selection change since the last call, if any; `top_line`/`left_col` are the
    /// scroll position from before it. Returns whether the selections changed.
    pub fn record(&mut self, current: &Selections, top_line: usize, left_col: usize) -> bool {
        if self.seen == *current {
            return false;
        }
        let prev = std::mem::replace(&mut self.seen, current.clone());
        if self.undo.last().is_none_or(|s| s.selections != prev) {
            self.undo.push(CursorState {
                selections: prev,
                top_line,
                left_col,
            });
            if self.undo.len() > CURSOR_HISTORY {
                self.undo.remove(0);
            }
        }
        true
    }

    /// Pops the last state; it becomes `seen`, so restoring it isn't recorded as a change.
    pub fn pop(&mut self) -> Option<CursorState> {
        let state = self.undo.pop()?;
        self.seen.clone_from(&state.selections);
        Some(state)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.undo.len()
    }
}

/// A text view's scroll bar: the view with its buffer's text.
pub struct TextScroll<'a> {
    pub view: &'a mut View,
    pub rope: &'a Rope,
}

impl TextScroll<'_> {
    /// The fraction of the first row scrolled up (with `scroll().top`, the pixel thumb's top).
    pub fn top_frac(&self) -> f32 {
        self.view.top_frac()
    }

    /// Puts the (fractional) row `top` at the top: a pixel bar's drag. Drops pending reveals.
    pub fn set_top_f(&mut self, top: f32) {
        let top = top.max(0.0);
        let whole = top.floor();
        let frac = top - whole;
        let whole = whole as usize;
        let (revision, width, tab) = (self.view.revision, self.view.width, self.view.tab_width);
        let (line, row) = if self.view.wrapping && self.view.wrap.cached_total(revision, width, tab).is_some() {
            self.view.wrap.line_at(self.rope, revision, whole, width, tab)
        } else {
            (whole.min(pos::line_count(self.rope) - 1), 0)
        };
        self.view.set_top_frac(self.rope, line, row, frac);
        self.view.reveal_cursor = false;
        self.view.reveal_range = None;
        self.view.reveal_pos = None;
    }
}

impl crate::scrollbar::Scrollable for TextScroll<'_> {
    fn scroll(&self) -> crate::scrollbar::Scroll {
        if self.view.wrapping {
            let (revision, width, tab) = (self.view.revision, self.view.width, self.view.tab_width);
            let total = self.view.wrap.cached_total(revision, width, tab);
            let line = self
                .view
                .wrap
                .cached_row_of_line(revision, self.view.top_line(), width, tab);
            // Drawing primes the counts; without a frame yet, scroll by lines as before.
            if let (Some(total), Some(line)) = (total, line) {
                return crate::scrollbar::Scroll::text(total, self.view.height, line + self.view.top_row());
            }
        }
        crate::scrollbar::Scroll::text(pos::line_count(self.rope), self.view.height, self.view.top_line())
    }

    /// Drops pending reveals: the pointer decides where the view is.
    fn set_top(&mut self, top: usize) {
        let (revision, width, tab) = (self.view.revision, self.view.width, self.view.tab_width);
        // Rows only while the counts are current for this key, matching `scroll`'s fallback to
        // lines: otherwise `top` is a line index (from the line-based `Scroll`), not a row.
        if self.view.wrapping && self.view.wrap.cached_total(revision, width, tab).is_some() {
            let (line, row) = self.view.wrap.line_at(self.rope, revision, top, width, tab);
            self.view.set_top(self.rope, line, row);
        } else {
            self.view.set_top_line(self.rope, top);
        }
        self.view.reveal_cursor = false;
        self.view.reveal_range = None;
        self.view.reveal_pos = None;
    }

    fn frac(&self) -> f32 {
        TextScroll::top_frac(self)
    }

    fn set_top_f(&mut self, top: f32) {
        TextScroll::set_top_f(self, top);
    }
}

impl View {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let selections = Selections::single(Selection::cursor(ByteIdx(0)));
        Self {
            cursor_history: CursorHistory::new(&selections),
            selections,
            top_line: 0,
            top_row: 0,
            top_frac: 0.0,
            draw: ScrollDraw::default(),
            top_byte: ByteIdx(0),
            left_col: 0,
            scroll_width: Default::default(),
            height: 1,
            width: 1,
            wrapping: false,
            revision: 0,
            tab_width: 4,
            reveal_cursor: true,
            reveal_range: None,
            reveal_pos: None,
            column: None,
            auto_closed: AutoClosed::default(),
            brackets: Default::default(),
            occurrences: Default::default(),
            wrap: Wrap::default(),
        }
    }

    pub fn top_line(&self) -> usize {
        self.top_line
    }

    /// The sub-row of `top_line` shown first: 0 unless lines are wrapped.
    pub fn top_row(&self) -> usize {
        self.top_row
    }

    /// The first shown line's start (kept with `top_line`).
    pub fn top_byte(&self) -> ByteIdx {
        self.top_byte
    }

    /// The scrolled-up fraction of the first shown row (see the field).
    pub fn top_frac(&self) -> f32 {
        self.top_frac
    }

    /// The first shown row as an absolute row (rows above it on screen, wrapped rows counted,
    /// plus the offset): the animation's unit. Wrapped, from the counts a frame primed, so
    /// O(lines) of small sums, as the scroll bar's.
    pub fn top_rows(&self) -> f64 {
        let base = if self.wrapping {
            self.wrap
                .cached_row_of_line(self.revision, self.top_line, self.width, self.tab_width)
                .map_or(self.top_line, |r| r + self.top_row)
        } else {
            self.top_line
        };
        base as f64 + f64::from(self.top_frac)
    }

    /// Makes `fit` record `target_rows` from now on (the GUI's `group_layout` calls it).
    pub fn track_target(&mut self) {
        self.draw.track = true;
    }

    /// The absolute row `top_rows` read at the last `fit`, before any `draw_at`.
    pub fn target_rows(&self) -> f64 {
        self.draw.target
    }

    /// Whether the scroll the last `fit` saw came from the pointer (wheel, thumb drag, touch):
    /// those never animate.
    pub fn target_by_pointer(&self) -> bool {
        self.draw.target_pointer
    }

    /// Marks a pointer scroll (the next `fit` reports it in `target_by_pointer`).
    pub fn mark_pointer_scroll(&mut self) {
        self.draw.pointer = true;
    }

    /// Lays the next `fit`s out at absolute row `rows` (`None`: at the target), the model
    /// staying at its target: a frontend animating the scroll draws between where it was and
    /// there. `restore_target` ends a layout.
    pub fn draw_at(&mut self, rows: Option<f64>) {
        self.draw.at = rows;
    }

    /// Puts the target anchor back after a layout at `draw_at`'s row.
    pub fn restore_target(&mut self) {
        if let Some((line, row, frac, byte)) = self.draw.saved.take() {
            (self.top_line, self.top_row, self.top_frac, self.top_byte) = (line, row, frac, byte);
        }
    }

    /// Moves the anchor to absolute row `rows`, clamped to the text.
    fn set_top_rows(&mut self, rope: &Rope, rows: f64) {
        let rows = rows.max(0.0);
        let whole = rows.floor();
        let frac = (rows - whole) as f32;
        let whole = whole as usize;
        let counted = self.wrapping
            && self
                .wrap
                .cached_total(self.revision, self.width, self.tab_width)
                .is_some();
        let (line, row) = if counted {
            self.wrap
                .line_at(rope, self.revision, whole, self.width, self.tab_width)
        } else {
            (whole.min(pos::line_count(rope) - 1), 0)
        };
        self.set_top_frac(rope, line, row, frac);
    }

    /// The rows to lay out: the view's height, and one more while the first row is partly
    /// scrolled up, so the partly visible bottom row exists.
    pub fn draw_rows(&self) -> usize {
        self.height + usize::from(self.top_frac > 0.0)
    }

    /// Sets the first shown (line, sub-row) and the scrolled-up fraction of that row (the scroll
    /// bar's drag), clamped to the text.
    pub fn set_top_frac(&mut self, rope: &Rope, line: usize, row: usize, frac: f32) {
        self.set_top(rope, line, row);
        self.top_frac = frac.clamp(0.0, 0.999);
        self.clamp_frac(rope);
    }

    /// Scrolls `delta` rows, fractional (a pixel wheel: the delta over the line height): whole
    /// rows through [`Self::scroll_lines`], the rest in `top_frac`. Stops at the first row and at
    /// the text's last row, with no offset there.
    pub fn scroll_rows_frac(&mut self, rope: &Rope, delta: f32) {
        self.draw.pointer = true;
        let total = self.top_frac + delta;
        let mut whole = total.floor();
        let mut frac = total - whole;
        if frac >= 1.0 {
            // A tiny negative total rounds `1 - x` up to 1 in f32: that is the next row.
            (whole, frac) = (whole + 1.0, 0.0);
        }
        // Clamped at the first row: fewer than `-whole` rows are above the top (landing on the
        // first row exactly keeps the offset, as `carry_frac` does).
        let clamped = whole < 0.0 && {
            let short = (-whole) as usize - 1;
            if self.wrapping {
                self.rows_up(rope, self.top_line, self.top_row, short) == (0, 0)
            } else {
                self.top_line <= short
            }
        };
        self.scroll_lines(rope, whole as isize);
        self.top_frac = frac;
        if clamped {
            self.top_frac = 0.0;
        }
        self.clamp_frac(rope);
    }

    /// Zeroes `top_frac` on the text's last row (no partial row past the end).
    fn clamp_frac(&mut self, rope: &Rope) {
        if self.top_frac <= 0.0 {
            self.top_frac = 0.0;
            return;
        }
        let at_end = if self.wrapping {
            let (line, row) = (self.top_line, self.top_row);
            self.rows_down(rope, line, row, 1) == (line, row)
        } else {
            self.top_line + 1 >= pos::line_count(rope)
        };
        if at_end {
            self.top_frac = 0.0;
        }
    }

    pub fn set_top_line(&mut self, rope: &Rope, line: usize) {
        self.top_line = line.min(pos::line_count(rope) - 1);
        self.top_row = 0;
        self.top_frac = 0.0;
        self.top_byte = pos::line_start(rope, self.top_line);
    }

    /// Sets the first shown (line, sub-row): wrapped scrolling. Callers take `row` from a layout
    /// or the row walkers, which clamp it.
    pub fn set_top(&mut self, rope: &Rope, line: usize, row: usize) {
        self.set_top_line(rope, line);
        self.top_row = row;
    }

    /// Scrolls `delta` screen rows (the wheel, PageUp / PageDown), or lines while not wrapping;
    /// stops at the first row and the text's last row.
    pub fn scroll_lines(&mut self, rope: &Rope, delta: isize) {
        if !self.wrapping {
            self.set_top_line(rope, self.top_line.saturating_add_signed(delta));
            return;
        }
        let (line, row) = if delta >= 0 {
            self.rows_down(rope, self.top_line, self.top_row, delta.unsigned_abs())
        } else {
            self.rows_up(rope, self.top_line, self.top_row, delta.unsigned_abs())
        };
        self.set_top(rope, line, row);
    }

    /// The (line, row) `count` rows below (`at`, `row`), clamped to the text's last row. Walks
    /// only the lines crossed, not the whole text.
    pub(crate) fn rows_down(&mut self, rope: &Rope, at: usize, row: usize, count: usize) -> (usize, usize) {
        let (revision, width, tab) = (self.revision, self.width, self.tab_width);
        let total = pos::line_count(rope);
        let (mut at, mut remaining) = (at, row + count);
        while at < total {
            let rows = self.wrap.line_rows(rope, revision, at, width, tab);
            if remaining < rows {
                return (at, remaining);
            }
            remaining -= rows;
            at += 1;
        }
        let last = total - 1;
        (last, self.wrap.line_rows(rope, revision, last, width, tab) - 1)
    }

    /// The (line, row) `count` rows above (`at`, `row`), clamped to the first row.
    fn rows_up(&mut self, rope: &Rope, at: usize, row: usize, count: usize) -> (usize, usize) {
        let (revision, width, tab) = (self.revision, self.width, self.tab_width);
        let (mut at, mut row, mut up) = (at, row, count);
        while up > 0 {
            if row >= up {
                row -= up;
                break;
            }
            up -= row;
            if at == 0 {
                row = 0;
                break;
            }
            at -= 1;
            row = self.wrap.line_rows(rope, revision, at, width, tab) - 1;
            up -= 1;
        }
        (at, row)
    }

    /// `head`'s row within its line, from the line's wrap layout.
    fn wrapped_row(&mut self, rope: &Rope, line: usize, head: ByteIdx, tab_width: usize) -> usize {
        let within = head.0.saturating_sub(pos::line_start(rope, line).0);
        self.wrap
            .layout(rope, self.revision, line, self.width, tab_width)
            .row_of(ByteIdx(within))
            .0
    }

    /// Scrolls sideways by `delta` columns (the wheel), stopping when the widest line drawn so
    /// far ends in view; nothing while wrapping (the rows already fit the text width). The
    /// selections stay put and nothing is revealed (the next reveal scrolls back).
    pub fn scroll_columns(&mut self, delta: isize) {
        if self.wrapping {
            return;
        }
        self.left_col = self.scroll_width.scroll(self.left_col, delta, self.width);
    }

    /// Fits the view to a frame: the text area's size in cells and rows (at least 1 each), the
    /// wrap inputs scrolling reads, the top line re-anchored (the buffer may have changed since
    /// the last frame; wrapping keeps its sub-row, clamped to the line's rows at this width),
    /// then the pending `reveal_range`, else `reveal_pos`, else `reveal_cursor`, cleared.
    /// Both frontends call it every frame with the editor's text size.
    pub fn fit(&mut self, text_cols: usize, rows: usize, wrapping: bool, tab_width: usize, rope: &Rope, revision: u64) {
        self.restore_target();
        let height = rows.max(1);
        let width = text_cols.max(1);
        let tab = tab_width;
        // A split resize rewraps the lines: the cursor may have moved off screen, so reveal it again.
        if wrapping && self.width != width {
            self.reveal_cursor = true;
        }
        self.height = height;
        self.width = width;
        self.wrapping = wrapping;
        self.revision = revision;
        self.tab_width = tab;
        let (top_row, frac) = (self.top_row(), self.top_frac);
        self.set_top_line(rope, self.top_line());
        if wrapping {
            let rows = self.wrap.layout(rope, revision, self.top_line(), width, tab).len();
            self.set_top(rope, self.top_line(), top_row.min(rows - 1));
            // The scroll bar reads the total rows without laying the text out itself.
            self.wrap.total_rows(rope, revision, width, tab);
        }
        // The offset stays across frames (a reveal below sets the anchor again, so clears it).
        self.top_frac = frac;
        self.clamp_frac(rope);
        if let Some((start, end)) = self.reveal_range.take() {
            self.reveal_in_center(rope, start, end, tab);
            self.reveal_cursor = false;
        } else if let Some(p) = self.reveal_pos.take() {
            self.scroll_to(rope, p, tab);
            self.reveal_cursor = false;
        } else if self.reveal_cursor {
            self.scroll_to_cursor(rope, tab);
            self.reveal_cursor = false;
        }
        if self.draw.track || self.draw.at.is_some() {
            self.draw.target = self.top_rows();
        }
        self.draw.target_pointer = std::mem::take(&mut self.draw.pointer);
        if let Some(rows) = self.draw.at
            && self.draw.saved.is_none()
            && (rows - self.draw.target).abs() > 1e-6
        {
            self.draw.saved = Some((self.top_line, self.top_row, self.top_frac, self.top_byte));
            self.set_top_rows(rope, rows);
        }
    }

    /// Scrolls just enough to show the primary cursor.
    pub fn scroll_to_cursor(&mut self, rope: &Rope, tab_width: usize) {
        self.scroll_to(rope, self.selections.primary().head, tab_width);
    }

    /// Scrolls just enough to show `head` (clamped to the text: it may be from before an edit).
    /// While wrapping that is the cursor's screen row, and nothing scrolls sideways.
    pub fn scroll_to(&mut self, rope: &Rope, head: ByteIdx, tab_width: usize) {
        let head = ByteIdx(rope.floor_char_boundary(head.0.min(rope.len())));
        let line = pos::line_of(rope, head);
        if self.wrapping {
            let row = self.wrapped_row(rope, line, head, tab_width);
            if (line, row) < (self.top_line, self.top_row) {
                self.set_top(rope, line, row);
            } else {
                let bottom = self.rows_down(rope, self.top_line, self.top_row, self.height.saturating_sub(1));
                if (line, row) > bottom {
                    let (at, sub) = self.rows_up(rope, line, row, self.height.saturating_sub(1));
                    self.set_top(rope, at, sub);
                }
            }
            return;
        }
        if line < self.top_line {
            self.set_top_line(rope, line);
        } else if line >= self.top_line + self.height {
            self.set_top_line(rope, line + 1 - self.height);
        }
        let col = pos::display_col(rope, head, tab_width).0;
        if col < self.left_col {
            self.left_col = col;
        } else if col >= self.left_col + self.width {
            self.left_col = col + 1 - self.width;
        }
    }

    /// Scrolls up, if need be, so `head` is at least `margin` rows below the first shown row (the
    /// rows sticky scroll covers); false when it moved nothing. A `head` above the view stays.
    pub fn keep_below(&mut self, rope: &Rope, head: ByteIdx, margin: usize, tab_width: usize) -> bool {
        let head = ByteIdx(rope.floor_char_boundary(head.0.min(rope.len())));
        let line = pos::line_of(rope, head);
        let before = (self.top_line, self.top_row);
        if self.wrapping {
            let row = self.wrapped_row(rope, line, head, tab_width);
            if (line, row) >= before {
                let (at, sub) = self.rows_up(rope, line, row, margin);
                if (at, sub) < before {
                    self.set_top(rope, at, sub);
                }
            }
        } else if line >= self.top_line && line < self.top_line + margin {
            self.set_top_line(rope, line.saturating_sub(margin));
        }
        (self.top_line, self.top_row) != before
    }

    /// Shows `start..end`: if its first row is off screen, centres it vertically; scrolls
    /// sideways just enough to show its end (nothing while wrapping).
    pub fn reveal_in_center(&mut self, rope: &Rope, start: ByteIdx, end: ByteIdx, tab_width: usize) {
        let line = pos::line_of(rope, start);
        if self.wrapping {
            let row = self.wrapped_row(rope, line, start, tab_width);
            let bottom = self.rows_down(rope, self.top_line, self.top_row, self.height.saturating_sub(1));
            if (line, row) < (self.top_line, self.top_row) || (line, row) > bottom {
                let (at, sub) = self.rows_up(rope, line, row, self.height / 2);
                self.set_top(rope, at, sub);
            }
            return;
        }
        if line < self.top_line || line >= self.top_line + self.height {
            self.set_top_line(rope, line.saturating_sub(self.height / 2));
        }
        let (start_col, end_col) = (
            pos::display_col(rope, start, tab_width).0,
            pos::display_col(rope, end, tab_width).0,
        );
        if end_col >= self.left_col + self.width {
            self.left_col = end_col + 1 - self.width;
        }
        if start_col < self.left_col {
            self.left_col = start_col;
        }
    }

    /// Follows edits made through another view on the same buffer: selections and the
    /// viewport move with the text. `changes` are in the order applied; `rope` is the result
    /// and `revision` its buffer revision (for the wrap cache).
    /// Keeps a pending reveal inside `rope` (the editing view isn't mapped: whoever edited set it).
    pub fn clamp_reveals(&mut self, rope: &Rope) {
        let fit = |p: ByteIdx| ByteIdx(rope.floor_char_boundary(p.0.min(rope.len())));
        self.reveal_pos = self.reveal_pos.map(fit);
        self.reveal_range = self.reveal_range.map(|(a, b)| (fit(a), fit(b)));
    }

    pub fn map_through(&mut self, changes: &[Arc<ChangeSet>], rope: &Rope, revision: u64) {
        let len = rope.len();
        let mappers: Vec<_> = changes.iter().map(|c| c.mapper()).collect();
        // Changes start and end on char boundaries and insert whole strings, so a position on
        // a boundary maps to one: no rope lookup per position (it was most of the cost at 60k
        // selections).
        let map = |p: ByteIdx| {
            let p = mappers.iter().fold(p, |p, m| m.map(p, Assoc::Before)).0.min(len);
            debug_assert_eq!(rope.floor_char_boundary(p), p, "mapped off a char boundary");
            ByteIdx(p)
        };
        self.cursor_history.release();
        // Start before end: positions in order let each mapper step from its last hit instead of
        // searching. Mapping is a function of the position, so a cursor is looked up once.
        self.selections.transform(|s| {
            let start = map(s.start());
            let end = if s.is_empty() { start } else { map(s.end()) };
            let (anchor, head) = if s.head < s.anchor { (end, start) } else { (start, end) };
            Selection {
                anchor,
                head,
                goal: s.goal,
            }
        });
        // A reveal asked for before this edit and not yet drawn follows the text too.
        self.reveal_pos = self.reveal_pos.map(map);
        self.reveal_range = self.reveal_range.map(|(a, b)| (map(a), map(b)));
        let top = map(self.top_byte);
        // The text stays where it was drawn: the offset into the first row is kept.
        let frac = self.top_frac;
        self.set_top_line(rope, pos::line_of(rope, top));
        self.top_frac = frac;
        self.clamp_frac(rope);
        self.wrap.map(changes, rope, revision);
        self.cursor_history.reset(&self.selections);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::Buffer;
    use crate::edit::{self, Settings};
    use crate::scrollbar::Scrollable;

    fn cursor(at: usize) -> Selections {
        Selections::single(Selection::cursor(ByteIdx(at)))
    }

    /// `keep_below` scrolls up until the head has `margin` rows over it, by lines or wrapped rows,
    /// and leaves a head already clear (or above the view) alone.
    #[test]
    fn keep_below_leaves_rows_above_the_head() {
        let text: String = (0..30).map(|i| format!("{}\n", "x".repeat(25 + i % 2))).collect();
        let buf = Buffer::from_str(&text);
        let at = |line: usize| pos::line_start(&buf.rope, line);
        for wrapping in [false, true] {
            let mut v = View::new();
            v.fit(10, 8, wrapping, 4, &buf.rope, buf.revision());
            v.set_top_line(&buf.rope, 10);
            // Wrapped, line 10 is 3 rows (10 columns); its first row is the head here.
            assert!(!v.keep_below(&buf.rope, at(10), 0, 4), "wrapping {wrapping}: no margin");
            assert!(v.keep_below(&buf.rope, at(10), 2, 4), "wrapping {wrapping}");
            let top = (v.top_line(), v.top_row());
            assert!(top < (10, 0));
            if !wrapping {
                assert_eq!(top, (8, 0));
            }
            assert!(!v.keep_below(&buf.rope, at(10), 2, 4), "already clear");
            assert!(!v.keep_below(&buf.rope, at(2), 2, 4), "above the view: left alone");
        }
    }

    /// `fit` writes the frame's size, scrolls to a pending reveal (range before pos before
    /// cursor) and clears them.
    #[test]
    fn fit_reveals_and_clears() {
        let text: String = (0..100).map(|i| format!("line {i}\n")).collect();
        let buf = Buffer::from_str(&text);
        let mut v = View::new();
        v.fit(40, 10, false, 4, &buf.rope, buf.revision());
        assert_eq!((v.width, v.height, v.tab_width), (40, 10, 4));
        v.reveal_cursor = true;
        v.selections = cursor(text.find("line 50").unwrap());
        v.fit(40, 10, false, 4, &buf.rope, buf.revision());
        assert_eq!(v.top_line(), 41, "cursor line 50 at the bottom row");
        assert!(!v.reveal_cursor);
        let at = ByteIdx(text.find("line 80").unwrap());
        v.reveal_pos = Some(at);
        v.reveal_range = Some((ByteIdx(text.find("line 20").unwrap()), at));
        v.reveal_cursor = true;
        v.fit(40, 10, false, 4, &buf.rope, buf.revision());
        assert_eq!(v.top_line(), 15, "the range wins, centred");
        assert!(
            v.reveal_range.is_none() && !v.reveal_cursor,
            "range taken, cursor flag cleared"
        );
        v.reveal_pos = Some(ByteIdx(0));
        v.fit(40, 0, false, 4, &buf.rope, buf.revision());
        assert_eq!((v.top_line(), v.height), (0, 1), "a zero size counts as 1");
    }

    /// The top line is clamped when an edit shrank the buffer; wrapping that changes width
    /// reveals the cursor again.
    #[test]
    fn fit_reanchors_and_rewraps() {
        let mut buf = Buffer::from_str(&"x\n".repeat(50));
        let mut v = View::new();
        v.fit(20, 5, false, 4, &buf.rope, buf.revision());
        v.set_top_line(&buf.rope, 40);
        buf = Buffer::from_str("a\nb\n");
        v.fit(20, 5, false, 4, &buf.rope, buf.revision());
        assert!(v.top_line() <= 2);
        let long = Buffer::from_str(&format!("{}\n{}\n", "w".repeat(100), "z"));
        let mut w = View::new();
        w.fit(40, 2, true, 4, &long.rope, long.revision());
        w.selections = cursor(long.rope.len() - 1);
        w.fit(30, 2, true, 4, &long.rope, long.revision());
        assert!(w.top_line() > 0 || w.top_row() > 0, "resize revealed the cursor");
        assert!(!w.reveal_cursor);
    }

    /// Two views on one buffer: edits (and undo) through `a` keep `b` on the same text.
    #[test]
    fn other_view_follows_edits_and_undo() {
        let mut buf = Buffer::from_str("one\ntwo\nthree\n");
        let mut a = View::new();
        let mut b = View::new();
        a.selections = cursor(0);
        b.selections = Selections::new(
            vec![Selection::cursor(ByteIdx(4)), Selection::new(ByteIdx(8), ByteIdx(13))],
            0,
        );
        b.set_top_line(&buf.rope, 1);

        edit::paste(&mut buf, &mut a, "zero\n", false, &[]);
        b.map_through(&buf.take_applied(), &buf.rope, buf.revision());
        let heads: Vec<usize> = b.selections.iter().map(|s| s.head.0).collect();
        assert_eq!(heads, vec![9, 18], "both cursors after the insert moved");
        assert_eq!(b.top_line(), 2, "viewport still starts at `two`");

        edit::run(crate::command::Command::Undo, &mut buf, &mut a, &Settings::default());
        b.map_through(&buf.take_applied(), &buf.rope, buf.revision());
        let got: Vec<(usize, usize)> = b.selections.iter().map(|s| (s.anchor.0, s.head.0)).collect();
        assert_eq!(got, vec![(4, 4), (8, 13)]);
        assert_eq!(b.top_line(), 1);
    }

    /// `map_through` keeps the wrap cache current across edits too, and incrementally: after the
    /// edit `line_rows` has the new count without laying the whole text out again (one sweep).
    #[test]
    fn map_through_maps_the_wrap_cache() {
        let mut buf = Buffer::from_str("aaaa bbbb\ncc\n");
        let mut a = View::new();
        let mut b = View::new();
        a.selections = cursor(0);
        b.selections = cursor(0);
        let rev0 = buf.revision();
        // Lay out b's wrap cache: line 0 is two rows at width 5.
        assert_eq!(b.wrap.line_rows(&buf.rope, rev0, 0, 5, 4), 2);
        assert_eq!(b.wrap.sweeps(), 1);

        // Type at the start of line 0 so it grows to three rows, without changing the line count.
        edit::paste(&mut buf, &mut a, "zzzz", false, &[]);
        b.map_through(&buf.take_applied(), &buf.rope, buf.revision());

        assert_eq!(b.wrap.line_rows(&buf.rope, buf.revision(), 0, 5, 4), 3);
        assert_eq!(
            b.wrap.sweeps(),
            1,
            "map_through mapped the wrap cache, no whole-text layout"
        );
    }

    #[test]
    fn deleting_text_under_another_cursor_keeps_it_valid() {
        let mut buf = Buffer::from_str("héllo world");
        let mut a = View::new();
        let mut b = View::new();
        b.selections = cursor(3); // after "hé"
        a.selections = Selections::single(Selection::new(ByteIdx(0), ByteIdx(5)));
        edit::run(
            crate::command::Command::DeleteLeft,
            &mut buf,
            &mut a,
            &Settings::default(),
        );
        b.map_through(&buf.take_applied(), &buf.rope, buf.revision());
        assert_eq!(b.selections.primary().head, ByteIdx(0));
        assert_eq!(buf.rope.to_string(), "o world");
    }

    /// Backward selections keep their direction when mapped; the other view's Cmd+U history
    /// is cleared by the edit.
    #[test]
    fn mapping_keeps_direction_and_clears_cursor_history() {
        let mut buf = Buffer::from_str("abc def ghi");
        let mut a = View::new();
        let mut b = View::new();
        a.selections = cursor(0);
        b.selections = Selections::new(
            vec![
                Selection::new(ByteIdx(7), ByteIdx(4)),
                Selection::new(ByteIdx(8), ByteIdx(11)),
            ],
            0,
        );
        b.cursor_history.record(&cursor(1), 0, 0);
        assert_eq!(b.cursor_history.len(), 1);
        edit::insert_char(&mut buf, &mut a, 'X', &Settings::default());
        b.map_through(&buf.take_applied(), &buf.rope, buf.revision());
        let got: Vec<(usize, usize)> = b.selections.iter().map(|s| (s.anchor.0, s.head.0)).collect();
        assert_eq!(got, vec![(8, 5), (9, 12)]);
        assert_eq!(b.cursor_history.len(), 0);
        assert!(
            !b.cursor_history.record(&b.selections, 0, 0),
            "the mapped list is the one seen"
        );
    }

    #[test]
    fn insert_at_another_cursor_leaves_it_before() {
        let mut buf = Buffer::from_str("ab");
        let mut a = View::new();
        let mut b = View::new();
        a.selections = cursor(1);
        b.selections = cursor(1);
        edit::insert_char(&mut buf, &mut a, 'X', &Settings::default());
        b.map_through(&buf.take_applied(), &buf.rope, buf.revision());
        assert_eq!(b.selections.primary().head, ByteIdx(1));
        assert_eq!(a.selections.primary().head, ByteIdx(2));
    }

    #[test]
    fn map_through_moves_a_pending_reveal_with_the_text() {
        let mut buf = Buffer::from_str("hello world\n");
        let mut a = View::new();
        let mut b = View::new();
        a.selections = cursor(0);
        b.selections = cursor(0);
        b.reveal_pos = Some(ByteIdx(6));
        b.reveal_range = Some((ByteIdx(6), ByteIdx(11)));
        edit::paste(&mut buf, &mut a, "zz", false, &[]);
        b.map_through(&buf.take_applied(), &buf.rope, buf.revision());
        assert_eq!(b.reveal_pos, Some(ByteIdx(8)));
        assert_eq!(b.reveal_range, Some((ByteIdx(8), ByteIdx(13))));
    }

    #[test]
    fn cursor_history_records_changes_once_and_caps() {
        let mut v = View::new();
        let h = &mut v.cursor_history;
        assert!(!h.record(&cursor(0), 0, 0), "unchanged");
        assert!(h.record(&cursor(3), 0, 0));
        assert!(h.record(&cursor(0), 5, 0));
        assert!(h.record(&cursor(3), 0, 0));
        assert_eq!(h.len(), 3);
        assert_eq!(h.pop().unwrap().selections, cursor(0));
        assert!(!h.record(&cursor(0), 0, 0), "restoring isn't a change");
        let s = h.pop().unwrap();
        assert_eq!((s.selections, s.top_line), (cursor(3), 5), "with the scroll from then");
        for i in 0..100 {
            h.record(&cursor(10 + i), i, 0);
        }
        assert_eq!(h.len(), CURSOR_HISTORY);
        // The oldest entries were dropped: the newest 50 pop back in order.
        let mut copy = h.clone();
        for i in (50..100).rev() {
            let s = copy.pop().unwrap();
            assert_eq!((s.selections, s.top_line), (cursor(10 + i - 1), i));
        }
        assert!(copy.pop().is_none());
        h.reset(&cursor(1));
        assert_eq!(h.len(), 0);
        assert!(h.pop().is_none());
    }

    /// Cmd+D's reveal: a range already on screen doesn't scroll; one above or below is centred;
    /// sideways it scrolls just enough to show the range's end, then its start.
    #[test]
    fn reveal_in_center_centres_off_screen_ranges() {
        let text: String = (0..100).map(|i| format!("{i:<3}{}\n", "x".repeat(i))).collect();
        let rope = Rope::from_str(&text);
        let at = |line: usize, col: usize| ByteIdx(pos::line_start(&rope, line).0 + col);
        let mut v = View::new();
        (v.height, v.width) = (10, 20);
        v.set_top_line(&rope, 20);
        v.reveal_in_center(&rope, at(29, 0), at(29, 2), 4);
        assert_eq!((v.top_line(), v.left_col), (20, 0), "on screen: no scroll");
        v.reveal_in_center(&rope, at(30, 0), at(30, 2), 4);
        assert_eq!(v.top_line(), 25, "below: centred");
        v.reveal_in_center(&rope, at(5, 0), at(5, 2), 4);
        assert_eq!(v.top_line(), 0, "above, near the top: as far as it goes");
        v.reveal_in_center(&rope, at(50, 0), at(50, 1), 4);
        assert_eq!(v.top_line(), 45);
        // Sideways: the end shows at the right edge; a range wider than the view shows its start.
        v.reveal_in_center(&rope, at(50, 30), at(50, 35), 4);
        assert_eq!(v.left_col, 16);
        v.reveal_in_center(&rope, at(50, 5), at(50, 40), 4);
        assert_eq!(v.left_col, 5);
        assert_eq!(v.top_line(), 45, "same line: no vertical scroll");
    }

    /// The wheel's sideways scroll: the selections untouched, stopping one column past the
    /// widest line drawn so far.
    #[test]
    fn scroll_columns_stops_at_the_widest_line() {
        let mut v = View::new();
        v.width = 20;
        v.scroll_columns(4);
        assert_eq!(v.left_col, 0, "nothing wider than the view drawn yet");
        v.scroll_width.measure(30);
        for _ in 0..5 {
            v.scroll_columns(4);
        }
        assert_eq!(
            v.left_col, 11,
            "the widest line's end in view, one blank column after it"
        );
        v.scroll_columns(-4);
        assert_eq!(v.left_col, 7);
        assert_eq!(v.selections.primary().head, ByteIdx(0));
        assert!(v.reveal_cursor, "scrolling sideways doesn't touch the reveal");
    }

    /// A view wrapping lines at `width` columns and `height` rows (the fields drawing writes).
    fn wrapped(width: usize, height: usize) -> View {
        let mut v = View::new();
        (v.width, v.height, v.wrapping, v.tab_width) = (width, height, true, 4);
        v
    }

    /// The wheel and PageUp / PageDown scroll screen rows while wrapping, over line breaks, and
    /// stop at the first and last rows.
    #[test]
    fn scroll_lines_walks_wrapped_rows_and_stops_at_the_ends() {
        // At width 5: two rows, one row, two rows.
        let rope = Rope::from_str("aaaa bbbb\ncc\ndddd eeee\n");
        let mut v = wrapped(5, 2);
        v.scroll_lines(&rope, 1);
        assert_eq!((v.top_line(), v.top_row()), (0, 1));
        v.scroll_lines(&rope, 1);
        assert_eq!((v.top_line(), v.top_row()), (1, 0), "over to the next line");
        v.scroll_lines(&rope, 2);
        assert_eq!((v.top_line(), v.top_row()), (2, 1), "the last row");
        v.scroll_lines(&rope, 10);
        assert_eq!((v.top_line(), v.top_row()), (3, 0), "clamped at the last row");
        v.scroll_lines(&rope, -1);
        assert_eq!((v.top_line(), v.top_row()), (2, 1));
        v.scroll_lines(&rope, -3);
        assert_eq!((v.top_line(), v.top_row()), (0, 1), "back over a whole line");
        v.scroll_lines(&rope, -10);
        assert_eq!((v.top_line(), v.top_row()), (0, 0), "clamped at the top");
    }

    /// Revealing a cursor below the view scrolls to its row (the last visible row is its row),
    /// above to its row at the top; nothing scrolls sideways while wrapping.
    #[test]
    fn scroll_to_reveals_the_cursor_row_without_sideways_scroll() {
        let rope = Rope::from_str("aaaa bbbb\ncc\ndddd eeee\n");
        let mut v = wrapped(5, 2);
        v.left_col = 3;
        v.scroll_to(&rope, ByteIdx(pos::line_end(&rope, 2).0), 4);
        assert_eq!((v.top_line(), v.top_row()), (2, 0), "the end's row at the bottom");
        assert_eq!(v.left_col, 3, "no sideways scroll while wrapping");
        v.scroll_to(&rope, ByteIdx(pos::line_start(&rope, 1).0), 4);
        assert_eq!((v.top_line(), v.top_row()), (1, 0), "above: it becomes the top row");
        v.scroll_to(&rope, ByteIdx(0), 4);
        assert_eq!((v.top_line(), v.top_row()), (0, 0));
        v.scroll_to(&rope, ByteIdx(pos::line_end(&rope, 0).0), 4);
        assert_eq!(
            (v.top_line(), v.top_row()),
            (0, 0),
            "a row already on screen: no scroll"
        );
        v.scroll_width.measure(30);
        v.scroll_columns(4);
        assert_eq!(v.left_col, 3, "the sideways wheel does nothing while wrapping");
    }

    /// Cmd+D's centre reveal works on rows: an off-screen row is centred, a row above goes as
    /// far up as it can.
    #[test]
    fn reveal_in_center_centres_off_screen_rows() {
        let rope = Rope::from_str("aaaa bbbb\ncc\ndddd eeee\n");
        let mut v = wrapped(5, 2);
        v.left_col = 3;
        let at = |line: usize, col: usize| ByteIdx(pos::line_start(&rope, line).0 + col);
        v.reveal_in_center(&rope, at(0, 0), at(0, 0), 4);
        assert_eq!((v.top_line(), v.top_row()), (0, 0), "on screen: no scroll");
        v.reveal_in_center(&rope, at(2, 0), at(2, 0), 4);
        assert_eq!((v.top_line(), v.top_row()), (1, 0), "below: one row up");
        assert_eq!(v.left_col, 3, "no sideways scroll while wrapping");
        v.reveal_in_center(&rope, at(0, 1), at(0, 1), 4);
        assert_eq!(
            (v.top_line(), v.top_row()),
            (0, 0),
            "above, near the top: as far as it goes"
        );
    }

    /// The scroll bar is over rows while wrapping: its top is the row (not the line), and a
    /// drag lands on the (line, row) of that global row.
    #[test]
    fn the_text_scroll_bar_uses_rows() {
        let rope = Rope::from_str("aaaa bbbb\ncc\ndddd eeee\n");
        let mut v = wrapped(5, 2);
        assert_eq!(v.wrap.total_rows(&rope, 0, 5, 4), 6, "drawing primes the counts");
        {
            let scroll = TextScroll {
                view: &mut v,
                rope: &rope,
            }
            .scroll();
            assert_eq!((scroll.top, scroll.max_top, scroll.height), (0, 5, 2));
        }
        v.set_top(&rope, 1, 0); // line 1's first row is global row 2
        {
            let scroll = TextScroll {
                view: &mut v,
                rope: &rope,
            }
            .scroll();
            assert_eq!(scroll.top, 2, "the top is the row, not the line");
        }
        {
            let mut bar = TextScroll {
                view: &mut v,
                rope: &rope,
            };
            crate::scrollbar::Scrollable::set_top(&mut bar, 4);
        }
        assert_eq!((v.top_line(), v.top_row()), (2, 1), "the last row");
        {
            let mut bar = TextScroll {
                view: &mut v,
                rope: &rope,
            };
            crate::scrollbar::Scrollable::set_top(&mut bar, 99);
        }
        assert_eq!((v.top_line(), v.top_row()), (3, 0), "clamped");
        assert!(!v.reveal_cursor, "the pointer decides where the view is");
    }

    /// Before the first wrapped frame primes the counts, the scroll bar reads lines and a drag
    /// sets the line (not a row), so `scroll` and `set_top` agree on the units.
    #[test]
    fn the_scroll_bar_falls_back_to_lines_before_the_first_wrapped_frame() {
        let rope = Rope::from_str("aaaa bbbb\ncc\ndddd eeee\n");
        let mut v = wrapped(5, 2);
        {
            let scroll = TextScroll {
                view: &mut v,
                rope: &rope,
            }
            .scroll();
            assert_eq!((scroll.max_top, scroll.top), (3, 0), "four lines, no rows primed yet");
        }
        {
            let mut bar = TextScroll {
                view: &mut v,
                rope: &rope,
            };
            crate::scrollbar::Scrollable::set_top(&mut bar, 2);
        }
        assert_eq!((v.top_line(), v.top_row()), (2, 0), "a line index, not a global row");
    }

    fn tall() -> Buffer {
        Buffer::from_str(&(0..100).map(|i| format!("line {i}\n")).collect::<String>())
    }

    #[test]
    fn scroll_rows_frac_carries_whole_rows_and_clamps_both_ends() {
        let buf = tall();
        let mut v = View::new();
        v.fit(40, 10, false, 4, &buf.rope, buf.revision());
        v.scroll_rows_frac(&buf.rope, 2.5);
        assert_eq!((v.top_line(), v.top_frac()), (2, 0.5));
        v.scroll_rows_frac(&buf.rope, 0.75);
        assert_eq!(v.top_line(), 3, "the fractions carried a row");
        assert!((v.top_frac() - 0.25).abs() < 1e-5);
        v.scroll_rows_frac(&buf.rope, -0.5);
        assert_eq!(v.top_line(), 2, "and back");
        assert!((v.top_frac() - 0.75).abs() < 1e-5);
        v.scroll_rows_frac(&buf.rope, -50.0);
        assert_eq!((v.top_line(), v.top_frac()), (0, 0.0), "no offset on the first row");
        v.scroll_rows_frac(&buf.rope, -0.3);
        assert_eq!((v.top_line(), v.top_frac()), (0, 0.0));
        // Gliding into the first row keeps the offset when not clamped there.
        v.scroll_rows_frac(&buf.rope, 1.0);
        v.scroll_rows_frac(&buf.rope, -0.5);
        assert_eq!(v.top_line(), 0);
        assert!((v.top_frac() - 0.5).abs() < 1e-5, "{}", v.top_frac());
        v.scroll_rows_frac(&buf.rope, -0.75);
        assert_eq!((v.top_line(), v.top_frac()), (0, 0.0), "clamped at the first row");
        v.scroll_rows_frac(&buf.rope, 5.0);
        v.scroll_rows_frac(&buf.rope, -1e-9);
        assert_eq!((v.top_line(), v.top_frac()), (5, 0.0), "never an offset of a whole row");
        v.scroll_rows_frac(&buf.rope, -50.0);
        v.scroll_rows_frac(&buf.rope, 1000.3);
        assert_eq!((v.top_line(), v.top_frac()), (100, 0.0), "no partial row past the last");
    }

    #[test]
    fn draw_rows_has_one_more_row_while_partly_scrolled() {
        let buf = tall();
        let mut v = View::new();
        v.fit(40, 10, false, 4, &buf.rope, buf.revision());
        assert_eq!(v.draw_rows(), 10);
        v.scroll_rows_frac(&buf.rope, 3.25);
        v.fit(40, 10, false, 4, &buf.rope, buf.revision());
        assert_eq!((v.height, v.draw_rows()), (10, 11), "page movement still sees 10");
        assert_eq!((v.top_line(), v.top_frac()), (3, 0.25), "fit keeps the offset");
        // Anything that sets the anchor lands row-aligned.
        v.set_top_line(&buf.rope, 7);
        assert_eq!((v.top_frac(), v.draw_rows()), (0.0, 10));
        v.scroll_rows_frac(&buf.rope, 0.5);
        v.reveal_cursor = true;
        v.selections = cursor(0);
        v.fit(40, 10, false, 4, &buf.rope, buf.revision());
        assert_eq!((v.top_line(), v.top_frac()), (0, 0.0), "a reveal clears it");
    }

    #[test]
    fn scroll_rows_frac_walks_wrapped_rows() {
        // Line 0 is three rows at width 5, line 1 one row, line 2 two.
        let buf = Buffer::from_str("aaaa bbbb cccc\nx\nyyyy zzzz\n");
        let mut v = View::new();
        v.fit(5, 2, true, 4, &buf.rope, buf.revision());
        v.scroll_rows_frac(&buf.rope, 1.5);
        assert_eq!((v.top_line(), v.top_row(), v.top_frac()), (0, 1, 0.5));
        v.scroll_rows_frac(&buf.rope, 1.75);
        assert_eq!((v.top_line(), v.top_row()), (1, 0), "carried into the next line");
        assert!((v.top_frac() - 0.25).abs() < 1e-5);
        v.fit(5, 2, true, 4, &buf.rope, buf.revision());
        assert_eq!((v.top_line(), v.top_row()), (1, 0), "fit keeps the wrapped anchor");
        v.scroll_rows_frac(&buf.rope, 100.0);
        assert_eq!((v.top_line(), v.top_row(), v.top_frac()), (3, 0, 0.0));
        v.scroll_rows_frac(&buf.rope, -100.5);
        assert_eq!((v.top_line(), v.top_row(), v.top_frac()), (0, 0, 0.0));
    }

    #[test]
    fn map_through_keeps_the_offset_so_the_text_stays_put() {
        let mut buf = tall();
        let mut a = View::new();
        let mut b = View::new();
        b.fit(40, 10, false, 4, &buf.rope, buf.revision());
        b.scroll_rows_frac(&buf.rope, 20.4);
        a.selections = cursor(0);
        // Two lines typed above b's top: its anchor follows, the fraction stays.
        edit::paste(&mut buf, &mut a, "new 1\nnew 2\n", false, &[]);
        b.map_through(&buf.take_applied(), &buf.rope, buf.revision());
        assert_eq!(b.top_line(), 22);
        assert!((b.top_frac() - 0.4).abs() < 1e-5);
        assert!(buf.rope.to_string().lines().nth(22).unwrap().starts_with("line 20"));
    }

    #[test]
    fn text_scroll_places_a_fractional_top() {
        let buf = tall();
        let mut v = View::new();
        v.fit(40, 10, false, 4, &buf.rope, buf.revision());
        let mut bar = TextScroll {
            view: &mut v,
            rope: &buf.rope,
        };
        bar.set_top_f(12.25);
        assert_eq!((bar.view.top_line(), bar.top_frac()), (12, 0.25));
        bar.set_top_f(1e6);
        assert_eq!((bar.view.top_line(), bar.top_frac()), (100, 0.0));
    }
}
