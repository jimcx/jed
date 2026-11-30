//! A diff tab (`diff_view::DiffTab`) as neutral rows for both frontends (the terminal paints them in
//! `ui::diff`, jed-gui natively): `diff_rows` lays out: a header row (the sides' titles, the number of changes),
//! then the aligned rows — two columns (old | new) when the tab is at least
//! `diff_view::SIDE_BY_SIDE_MIN` wide, else one (a change's `-` lines above its `+` lines). Each
//! side has its own line numbers; removed lines on `diffEditor.removedLineBackground`, inserted
//! ones on `insertedLineBackground`, the changed part of a changed pair (common ends trimmed)
//! on `removedTextBackground` / `insertedTextBackground`, the other side of a lone line filled
//! with `diffEditor.diagonalFill`. Each side's syntax colours (`Lines::spans`, from the load) are
//! token foregrounds under those backgrounds (VS Code), walked with one index per side over the
//! visible rows; a side without spans is plain. Each change's first row ends
//! with a ` Stage ` / ` Unstage ` button when the view stages, and an unstaged view's with a red
//! ` Revert ` on the index (left) side. The header ends with ` Open File ` (the file at the
//! cursor's line) left of the number of changes, and on a file-history entry's tab a ` Restore `
//! button left of that. Only the visible rows are drawn.
//!
//! Layout draws onto a `Canvas`, a grid of neutral styled cells, which `diff_rows` returns as
//! `editor_rows::Run`s per row (blank cells of the base style have none). Styles are the theme's
//! `neutral` ones, patched as the layers go; the frontends convert at paint time. Rows, runs and
//! the `DiffHit` are in the cells of the `area` asked for (`Run::col` counts from its left).

use std::ops::Range;

use jtui::style::Style;
use ratatui::layout::{Position, Rect};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::blame;
use crate::buffer::Buffer;
use crate::buffer::pos::{self, DisplayCol};
use crate::diff_view::{self, DiffTab, Kind, Lines, Row};
use crate::editor_rows::{Run, RunKind};
use crate::git::stage::Side;
use crate::layout::{BlockHit, DiffHit};
use crate::review_blocks::{self, BlockLine, Kind as BlockKind, Spot};
use crate::search::Matcher;
use crate::syntax::Span;
use crate::theme::Theme;

/// The Revert button's label.
const REVERT: &str = " Revert ";
/// A compare tab's buttons moving a change to the right / left side.
const TO_RIGHT: &str = " → ";
const TO_LEFT: &str = " ← ";
/// The header's button opening the file (`git.toggleChanges`).
const OPEN_FILE: &str = " Open File ";
/// A file-history entry's tab: restores the file to the entry (`fileHistory.restore`).
const RESTORE: &str = " Restore ";
/// A commit diff tab's button: the file at the commit (`git.openFileAtCommit`).
const OPEN_VERSION: &str = " Open Version ";
/// A review diff's floating button on a selection's last line (`review.comment`).
const COMMENT: &str = " + Comment ";

/// What `diff_rows` lays out: the rows of the area (the header first), the caret and the hit data.
#[derive(Debug, Clone)]
pub struct DiffRows {
    pub area: Rect,
    /// The area's background and default colours.
    pub base: Style,
    /// One entry per row of the area, its runs in increasing column order (`Run::col` from the
    /// area's left); blank cells of the base style are left out.
    pub rows: Vec<Vec<Run>>,
    /// The caret's cell (absolute, as `area`), when focused and in view.
    pub cursor: Option<(u16, u16)>,
    /// The buttons, columns and blocks for the mouse (absolute, as `area`).
    pub hit: DiffHit,
}

/// Lays `d` out in `area`: see the module doc. Only the visible rows are drawn.
#[allow(clippy::too_many_arguments)]
pub fn diff_rows(
    d: &mut DiffTab,
    theme: &Theme,
    tab_width: usize,
    focused: bool,
    find: Option<&Matcher>,
    now: i64,
    blame: Option<&Buffer>,
    area: Rect,
) -> DiffRows {
    let mut canvas = Canvas::new(area);
    let (hit, cursor) = lay_out(&mut canvas, area, d, theme, tab_width, focused, find, now, blame);
    let base = theme.neutral("editor");
    DiffRows {
        area,
        base,
        rows: canvas.runs(base),
        cursor: cursor.map(|p| (p.x, p.y)),
        hit,
    }
}

/// One cell: where its symbol is in the canvas's text (`BLANK`: a space, `HIDDEN`: the second
/// half of a wide symbol) and its style.
#[derive(Clone, Copy)]
struct Cell {
    at: u32,
    len: u16,
    style: Style,
}

const BLANK: u16 = 0;
const HIDDEN: u16 = u16::MAX;

/// A grid of neutral styled cells over `area`, written like a ratatui buffer (`set_style` patches
/// a rect, `set_stringn` puts graphemes and patches their cells) so the layout code reads the
/// same; symbols live in one shared string, not one allocation per cell.
struct Canvas {
    area: Rect,
    text: String,
    cells: Vec<Cell>,
}

impl Canvas {
    fn new(area: Rect) -> Canvas {
        let blank = Cell {
            at: 0,
            len: BLANK,
            style: Style::new(),
        };
        Canvas {
            area,
            text: String::new(),
            cells: vec![blank; usize::from(area.width) * usize::from(area.height)],
        }
    }

    fn index(&self, x: u16, y: u16) -> Option<usize> {
        let a = self.area;
        (x >= a.x && y >= a.y && x < a.right() && y < a.bottom())
            .then(|| usize::from(y - a.y) * usize::from(a.width) + usize::from(x - a.x))
    }

    /// Patches `style` over the cells of `rect` (the part inside the canvas).
    fn set_style(&mut self, rect: Rect, style: Style) {
        let rect = rect.intersection(self.area);
        for y in rect.top()..rect.bottom() {
            for x in rect.left()..rect.right() {
                if let Some(i) = self.index(x, y) {
                    self.cells[i].style = self.cells[i].style.patch(style);
                }
            }
        }
    }

    /// Patches `style` over one cell.
    fn style_cell(&mut self, x: u16, y: u16, style: Style) {
        if let Some(i) = self.index(x, y) {
            self.cells[i].style = self.cells[i].style.patch(style);
        }
    }

    /// Puts `text`'s graphemes at (`x`, `y`), at most `max` cells and to the canvas's right edge
    /// (control characters and zero-width ones skipped), their cells patched with `style`; the
    /// cells a wide symbol covers are reset. Returns where the next cell would be.
    fn set_stringn(&mut self, x: u16, y: u16, text: impl AsRef<str>, max: usize, style: Style) -> (u16, u16) {
        let mut x = x;
        let mut remaining = self
            .area
            .right()
            .saturating_sub(x)
            .min(max.min(usize::from(u16::MAX)) as u16);
        for g in text.as_ref().graphemes(true) {
            if g.contains(char::is_control) {
                continue;
            }
            let w = g.width() as u16;
            if w == 0 {
                continue;
            }
            if w > remaining {
                break;
            }
            remaining -= w;
            let Some(i) = self.index(x, y) else { break };
            let (at, len) = if g == " " {
                (0, BLANK)
            } else {
                let at = self.text.len() as u32;
                self.text.push_str(g);
                (at, g.len().min(usize::from(HIDDEN) - 1) as u16)
            };
            let cell = &mut self.cells[i];
            *cell = Cell {
                at,
                len,
                style: cell.style.patch(style),
            };
            for k in 1..w {
                if let Some(j) = self.index(x + k, y) {
                    self.cells[j] = Cell {
                        at: 0,
                        len: HIDDEN,
                        style: Style::new(),
                    };
                }
            }
            x += w;
        }
        (x, y)
    }

    /// The rows as runs: equal-styled neighbours merged, blank cells of the `base` style left out.
    fn runs(&self, base: Style) -> Vec<Vec<Run>> {
        let width = usize::from(self.area.width);
        let mut rows = Vec::with_capacity(usize::from(self.area.height));
        for line in self.cells.chunks(width.max(1)).take(usize::from(self.area.height)) {
            let mut runs: Vec<Run> = Vec::new();
            let mut end = 0;
            for (col, cell) in line.iter().enumerate() {
                let symbol = match cell.len {
                    HIDDEN => continue,
                    BLANK => " ",
                    n => &self.text[cell.at as usize..cell.at as usize + usize::from(n)],
                };
                if cell.len == BLANK && cell.style == base {
                    continue;
                }
                match runs.last_mut() {
                    Some(last) if last.style == cell.style && col == end => last.text.push_str(symbol),
                    _ => runs.push(Run {
                        col,
                        text: symbol.to_string(),
                        style: cell.style,
                        kind: RunKind::Text,
                    }),
                }
                end = col + symbol.width().max(1);
            }
            rows.push(runs);
        }
        rows
    }
}

/// The colours, looked up once per frame.
struct Styles {
    base: Style,
    selection: Style,
    current: Style,
    gutter: Style,
    gutter_active: Style,
    removed: Style,
    inserted: Style,
    removed_text: Style,
    inserted_text: Style,
    fill: Style,
    control: Style,
    /// Find matches (the find widget open over the tab): the selected one, the others (on an
    /// unchanged, a removed and an added line: the editor's colour hardly shows on the diff
    /// backgrounds).
    find_match: Style,
    find_highlight: Style,
    find_highlight_removed: Style,
    find_highlight_inserted: Style,
    /// Per `syntax::KEYS` index: the token's foreground (and modifiers), never a background.
    tokens: Vec<Style>,
}

/// The gutter bars of a review diff: each block's lines (`line - span ..= line`) on its side, in
/// the order they win where they overlap (open threads, the comment box, drafts, resolved
/// threads). A handful per file, so a row looks through all of them.
struct LineMarks(Vec<(bool, std::ops::RangeInclusive<usize>, Style)>);

impl LineMarks {
    fn new(list: &[review_blocks::ThreadBlock], theme: &Theme) -> LineMarks {
        use review_blocks::Role;
        let mut marks: Vec<_> = list
            .iter()
            .map(|t| {
                let (rank, key) = match t.role {
                    Role::Thread if t.resolved => (3, "review.lineMarker.resolved"),
                    Role::Thread | Role::Comment => (0, "review.lineMarker"),
                    Role::Composer { .. } => (1, "review.composer.lineMarker"),
                    Role::Draft => (2, "review.draft.lineMarker"),
                };
                (
                    rank,
                    (t.right, t.line.saturating_sub(t.span)..=t.line, theme.neutral(key)),
                )
            })
            .collect();
        marks.sort_by_key(|m| m.0);
        LineMarks(marks.into_iter().map(|m| m.1).collect())
    }

    /// The bar's colour beside `line` of a side (`right`: the work tree's), if any.
    fn at(&self, right: bool, line: Option<usize>) -> Option<Style> {
        let line = line?;
        self.0.iter().find(|m| m.0 == right && m.1.contains(&line)).map(|m| m.2)
    }
}

/// The gutter bar's glyph, in the column between a line number and the text.
const LINE_MARK: &str = "▎";

/// One side's syntax colours over the visible rows: its lines are visited in increasing order,
/// so one index walks its spans (a binary search for the first line only).
struct Walk<'a> {
    lines: &'a Lines,
    at: Option<usize>,
}

impl<'a> Walk<'a> {
    fn new(lines: &'a Lines) -> Walk<'a> {
        Walk { lines, at: None }
    }

    /// Line `line`'s text, where it starts in the side's text and the spans from the first one
    /// ending after that start.
    fn line(&mut self, line: usize) -> Line<'a> {
        let (lines, start) = (self.lines, self.lines.start(line));
        let spans = lines.spans();
        let mut i = self.at.unwrap_or_else(|| lines.first_span(line));
        while i < spans.len() && spans[i].end.0 <= start {
            i += 1;
        }
        self.at = Some(i);
        Line {
            text: lines.line(line),
            start,
            spans: &spans[i..],
        }
    }
}

/// A line to draw: its text, its start in its side's text and the spans from there on.
struct Line<'a> {
    text: &'a str,
    start: usize,
    spans: &'a [Span],
}

/// Lays the diff tab out in `area` (absolute cells; the caller's cells, the `DiffHit` and the
/// caret in them): fits it (`DiffTab::fit`), draws its header, titles and buttons and only the
/// visible rows onto `out`. `focused` gives the caret's cell, `find` (the find widget's query,
/// while it is open over the tab) highlights its matches. `blame` (inline blame on, a review
/// diff): the file's buffer, whose blame of the caret's right-side line follows its text as the
/// editor draws it.
#[allow(clippy::too_many_arguments)]
fn lay_out(
    out: &mut Canvas,
    area: Rect,
    d: &mut DiffTab,
    theme: &Theme,
    tab_width: usize,
    focused: bool,
    find: Option<&Matcher>,
    now: i64,
    blame: Option<&Buffer>,
) -> (DiffHit, Option<Position>) {
    let st = Styles {
        base: theme.neutral("editor"),
        current: theme.neutral("editor").patch(theme.neutral("editor.lineHighlight")),
        gutter: theme.neutral("gutter"),
        gutter_active: theme.neutral("gutter").patch(theme.neutral("gutter.active")),
        removed: theme
            .neutral("editor")
            .patch(theme.neutral("diffEditor.removedLineBackground")),
        inserted: theme
            .neutral("editor")
            .patch(theme.neutral("diffEditor.insertedLineBackground")),
        removed_text: theme.neutral("diffEditor.removedTextBackground"),
        inserted_text: theme.neutral("diffEditor.insertedTextBackground"),
        fill: theme.neutral("editor").patch(theme.neutral("diffEditor.diagonalFill")),
        control: theme.neutral("editor.whitespace.control"),
        find_match: theme.neutral("editor.findMatch"),
        find_highlight: theme.neutral("editor.findMatchHighlight"),
        find_highlight_removed: theme.neutral("diffEditor.removedFindMatchHighlight"),
        find_highlight_inserted: theme.neutral("diffEditor.insertedFindMatchHighlight"),
        selection: theme.neutral("editor.selection"),
        tokens: theme.token_neutral().iter().map(|s| Style { bg: None, ..*s }).collect(),
    };
    out.set_style(area, st.base);
    let mut hit = DiffHit::default();
    if area.height == 0 || area.width < 4 {
        return (hit, None);
    }
    let inline = d.fit(area.width, area.height, tab_width);
    let caret = d.caret;
    let blame = blame.and_then(|buf| blame_label(d, buf));
    let body = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    hit.rows = body;

    // The header: the sides' titles over their columns, the number of changes at the right.
    let header = theme.neutral("diffEditor.header");
    out.set_style(Rect { height: 1, ..area }, header);
    let changes = d.doc.as_ref().map(|doc| doc.hunks.len());
    // The last load's failure (the old diff stays shown), else the number of changes.
    let conversation = d.conv.is_some();
    let summary = match (changes, &d.error) {
        _ if conversation => String::new(),
        (Some(_), Some(e)) => format!(" ⚠ {e} "),
        (Some(1), None) => " 1 change ".to_string(),
        (Some(n), None) => format!(" {n} changes "),
        (None, _) => String::new(),
    };
    let (left_title, right_title) = d.titles();
    let half = (area.width - 1) / 2;
    if conversation {
        out.set_stringn(area.x, area.y, format!(" {}", d.title()), area.width as usize, header);
    } else if inline {
        let title = format!(" {left_title} ↔ {right_title}");
        out.set_stringn(area.x, area.y, &title, area.width as usize, header);
    } else {
        out.set_stringn(area.x, area.y, format!(" {left_title}"), half as usize, header);
        out.set_stringn(
            area.x + half + 1,
            area.y,
            format!(" {right_title}"),
            half as usize,
            header,
        );
    }
    let sw = summary.width() as u16;
    if sw + 20 < area.width {
        out.set_stringn(area.x + area.width - sw, area.y, &summary, sw as usize, header);
    }
    // Open File left of the summary (VS Code's diff editor toolbar), over the right title's end.
    let ow = OPEN_FILE.width() as u16;
    let right_end = area.x + area.width - if sw + 20 < area.width { sw } else { 0 };
    if d.compare.is_none() && !conversation && right_end >= area.x + ow + 20 {
        let rect = Rect::new(right_end - ow, area.y, ow, 1);
        out.set_stringn(
            rect.x,
            rect.y,
            OPEN_FILE,
            ow as usize,
            header.patch(theme.neutral("quickDiff.action")),
        );
        hit.open_file = Some(rect);
        let rw = RESTORE.width() as u16;
        if d.pair.snapshot().is_some() && rect.x >= area.x + rw + 20 {
            let r = Rect::new(rect.x - rw, area.y, rw, 1);
            out.set_stringn(
                r.x,
                r.y,
                RESTORE,
                rw as usize,
                header.patch(theme.neutral("diffEditor.revertAction")),
            );
            hit.restore = Some(r);
        }
        let vw = OPEN_VERSION.width() as u16;
        if matches!(d.pair.right, crate::diff_view::Text::Commit(_)) && rect.x >= area.x + vw + 20 {
            let r = Rect::new(rect.x - vw, area.y, vw, 1);
            out.set_stringn(
                r.x,
                r.y,
                OPEN_VERSION,
                vw as usize,
                header.patch(theme.neutral("quickDiff.action")),
            );
            hit.open_version = Some(r);
        }
    }

    let message = |out: &mut Canvas, text: &str| {
        if body.height > 0 {
            out.set_stringn(
                body.x + 1,
                body.y,
                text,
                body.width as usize - 1,
                theme.neutral("sideBar.dim"),
            );
        }
    };
    let Some(doc) = d.doc.clone() else {
        message(out, d.error.as_deref().unwrap_or("Loading…"));
        return (hit, None);
    };
    if doc.binary {
        message(out, "Binary file: the diff isn't shown");
        return (hit, None);
    }
    let aligned = doc.aligned(inline);
    if aligned.rows.is_empty() {
        message(out, "Both sides are empty");
        return (hit, None);
    }
    let top = d.top;
    let blocks = d.threads.blocks();
    // The first aligned row in view (a window starting inside a block starts below it).
    let first_row = match blocks.locate(top) {
        Spot::Row(r) => r,
        Spot::Block { index, .. } => blocks.list()[index].after_row + 1,
    };
    let block_width = crate::review_blocks::block_width(body.width as usize);
    let mut block_lines: Option<(usize, Vec<BlockLine>)> = None;
    let base = d.thread.as_ref().map_or(0, |t| t.base);
    let digits = (doc.left.len().max(doc.right.len()) + base).to_string().len().max(3);
    let button = match d.pair.staging() {
        Some(Side::Unstaged) => Some(" Stage "),
        Some(Side::Staged) => Some(" Unstage "),
        None => None,
    };
    // Revert: only working tree changes against the index.
    let revertible = d.pair == diff_view::Pair::UNSTAGED;
    let compare = d.compare.is_some();
    let starts = &aligned.starts;
    let mut next_start = starts.partition_point(|&r| r < first_row);
    let mut cursor_cell = None;
    // The comment box's caret, when one is open (it has the keys: the diff's caret is hidden).
    let mut composer_cell = None;
    let composing = d
        .threads
        .list()
        .iter()
        .any(|t| matches!(t.role, review_blocks::Role::Composer { .. }));
    // A review diff's selection: its last line (one ending at a line's start doesn't include
    // it) gets the Comment button, unless a comment box is open.
    let comment_on = (d.pair.is_review() && !caret.is_empty() && !composing).then(|| {
        let (lo, hi) = caret.ordered();
        if hi.0 > lo.0 && hi.1 == 0 { hi.0 - 1 } else { hi.0 }
    });
    let marks = LineMarks::new(d.threads.list(), theme);
    let (mut left_walk, mut right_walk) = (Walk::new(&doc.left), Walk::new(&doc.right));
    // The text's columns (as `draw_inline` / `draw_half` lay them out; side by side the narrower
    // side) and the widest line drawn, for sideways scrolling.
    d.text_width = if inline {
        body.width.saturating_sub(2 * digits as u16 + 4)
    } else {
        let room = |w: u16| w.saturating_sub(digits as u16 + 2);
        room(half).min(room(body.width - half - 1))
    } as usize;
    hit.text_x = if inline {
        [body.x + 2 * digits as u16 + 4; 2]
    } else {
        [body.x + digits as u16 + 2, body.x + half + 1 + digits as u16 + 2]
    };
    hit.divider = (!inline).then_some(body.x + half);
    let mut widest = 0;
    for (i, spot) in blocks.walk(top, body.height as usize, aligned.rows.len()).enumerate() {
        let y = body.y + i as u16;
        let index = match spot {
            Spot::Row(r) => r,
            Spot::Block { index: bi, offset } => {
                let t = blocks.list()[bi].thread;
                let lines = match &mut block_lines {
                    Some((b, lines)) if *b == bi => lines,
                    slot => {
                        let fresh =
                            review_blocks::lines(&d.threads.list()[t], d.threads.is_collapsed(t), block_width, now);
                        &mut slot.insert((bi, fresh)).1
                    }
                };
                let Some(line) = lines.get(offset) else { continue };
                let block = &d.threads.list()[t];
                draw_block_line(out, body, y, line, block, block_width, theme);
                let x = body.x + review_blocks::INDENT as u16;
                let w = (block_width as u16).min(body.width.saturating_sub(review_blocks::INDENT as u16));
                if let review_blocks::Role::Composer { caret, .. } = block.role
                    && line.kind == BlockKind::Body
                {
                    // The caret in the box: its row is body row `offset - 2` (the toolbar is row 1).
                    let text = block.comments.first().map_or("", |c| c.1.as_str());
                    let (row, col) = review_blocks::composer_caret(text, caret, block_width.saturating_sub(2));
                    if row + 2 == offset {
                        composer_cell = Some((x + 2 + col as u16, y));
                    }
                }
                match hit.blocks.last_mut() {
                    Some(b) if b.thread == t && b.rect.y + b.rect.height == y => b.rect.height += 1,
                    _ => hit.blocks.push(BlockHit {
                        thread: t,
                        rect: Rect::new(x, y, w, 1),
                        toggle: None,
                        first: offset,
                    }),
                }
                if line.kind == BlockKind::Header && !matches!(block.role, review_blocks::Role::Composer { .. }) {
                    let cols = review_blocks::toggle_cols(block_width);
                    let tw = (cols.end.min(w as usize)).saturating_sub(cols.start) as u16;
                    if let Some(b) = hit.blocks.last_mut() {
                        b.toggle = Some(Rect::new(x + cols.start as u16, y, tw, 1));
                    }
                }
                continue;
            }
        };
        let row = &aligned.rows[index];
        let current = index == d.cursor;
        if conversation {
            // A conversation's rows are blank spacers; the caret's is marked.
            if current {
                out.set_style(Rect::new(body.x, y, body.width, 1), st.current);
                out.set_stringn(body.x, y, " ▸", body.width as usize, st.gutter_active);
            }
            continue;
        }
        let at_caret;
        // An unchanged row edited since the load draws as changed (`Doc::kind`).
        let kind = doc.kind(row);
        let parts = (kind == Kind::Changed)
            .then(|| diff_view::changed_parts(doc.left.line(row.left.unwrap()), doc.right.line(row.right.unwrap())));
        // The row's width and the widths of the lines under the Stage and the Revert buttons.
        let (_, w, under) = if inline {
            let line = match kind {
                Kind::Removed => left_walk.line(row.left.unwrap_or_default()),
                _ => right_walk.line(row.right.unwrap_or_default()),
            };
            let (right, l) = (kind != Kind::Removed, line_no(row));
            let sel = caret.on_line(right, l, line.text.len());
            let mark = marks.at(right, Some(l));
            let found = finds(find, &caret, right, l, line.text);
            let (cell, w) = draw_inline(
                out,
                body,
                y,
                row,
                kind,
                line,
                (digits, base),
                d.left_col,
                tab_width,
                &st,
                current,
                sel,
                mark,
                &found,
            );
            at_caret = (right == caret.right).then_some(cell);
            (cell, w, (w, w))
        } else {
            let left = Rect::new(body.x, y, half, 1);
            let right = Rect::new(body.x + half + 1, y, body.width - half - 1, 1);
            let side = |rect, line, removed: bool, part, sel, found| {
                let mark = marks.at(!removed, if removed { row.left } else { row.right });
                let ctx = Half {
                    finds: found,
                    rect,
                    sel,
                    mark,
                    line,
                    digits,
                    left_col: d.left_col,
                    tab_width,
                    current,
                };
                (ctx, removed, part)
            };
            let left_line = row.left.map(|l| (l, left_walk.line(l)));
            let right_line = row.right.map(|l| (l, right_walk.line(l)));
            let on = |right: bool, l: Option<usize>| {
                let lines = if right { &doc.right } else { &doc.left };
                l.and_then(|l| caret.on_line(right, l, lines.line(l).len()))
            };
            let found = |right: bool, line: &Option<(usize, Line)>| {
                line.as_ref()
                    .map_or_else(Vec::new, |(l, text)| finds(find, &caret, right, *l, text.text))
            };
            let (left_found, right_found) = (found(false, &left_line), found(true, &right_line));
            let (l, lr, lp) = side(
                left,
                left_line,
                true,
                parts.as_ref().map(|p| p.0.clone()),
                on(false, row.left),
                left_found,
            );
            let (r, rr, rp) = side(
                right,
                right_line,
                false,
                parts.map(|p| p.1),
                on(true, row.right),
                right_found,
            );
            let at_left = draw_half(out, &l, kind, lr, lp, &st);
            let at_right = draw_half(out, &r, kind, rr, rp, &st);
            // The cell at `body.x + half` is the centre line (a border: `borders` draws it).
            let cell = if row.right.is_some() { at_right.0 } else { at_left.0 };
            at_caret = Some(if caret.right { at_right.0 } else { at_left.0 });
            (cell, at_left.1.max(at_right.1), (at_right.1, at_left.1))
        };
        widest = widest.max(w);
        // Inline blame: `GAP` cells after the caret's line, cut with "…" at the edge, nothing
        // when too little room is left or its start is scrolled off to the left (the editor's).
        if current
            && inline
            && let Some((label, id)) = &blame
            && let Some((tx, y)) = at_caret
        {
            let start = w + blame::GAP;
            let keep = if id.is_some() { blame::HASH_LEN } else { 0 };
            let end = d.left_col + d.text_width;
            if start >= d.left_col
                && let Some(shown) = blame::fit_keeping(label, keep, end.saturating_sub(start))
            {
                let row_style = if kind == Kind::Same { st.current } else { st.inserted };
                let style = row_style.patch(theme.neutral("git.blame.editorDecorationForeground"));
                let x = tx + (start - d.left_col) as u16;
                let room = (body.x + body.width).saturating_sub(x);
                out.set_stringn(x, y, &shown, room as usize, style);
                if let Some(id) = id {
                    // The hash's cells (less a cut's "…"): dimmer, and a click opens the commit.
                    let cells = shown.chars().take(keep).filter(|&c| c != '…').count();
                    let cells = cells.min(room as usize) as u16;
                    let hash = style.patch(theme.neutral("git.blame.hash"));
                    for dx in 0..cells {
                        out.style_cell(x + dx, y, hash);
                    }
                    hit.blame_hash = Some((Rect::new(x, y, cells, 1), id.to_string()));
                }
            }
        }
        if current {
            // The caret: its column in its side's text, when that is in view.
            let text = if caret.right {
                doc.right.line(caret.head.0)
            } else {
                doc.left.line(caret.head.0)
            };
            let col = pos::col_before_in(text, caret.head.1, tab_width).0;
            cursor_cell = match at_caret {
                Some((x, y)) if col >= d.left_col && col - d.left_col < d.text_width.max(1) => {
                    Some((x + (col - d.left_col) as u16, y))
                }
                _ => None,
            };
        }
        // The Comment button floats over the right end of the caret side's column.
        if let Some(last) = comment_on
            && (if caret.right { row.right } else { row.left }) == Some(last)
        {
            let w = COMMENT.width() as u16;
            let (start, end) = if inline {
                (body.x, body.x + body.width)
            } else if caret.right {
                (body.x + half + 1, body.x + body.width)
            } else {
                (body.x, body.x + half)
            };
            if end - start > w + 12 {
                let rect = Rect::new(end - w, y, w, 1);
                out.set_stringn(rect.x, y, COMMENT, w as usize, theme.neutral("review.composer.button"));
                hit.comment = Some(rect);
            }
        }
        // The change's buttons on its first row: Stage / Unstage at the row's right end; Revert
        // (an unstaged view) at the left column's right end, or left of Stage inline.
        if let Some(label) = button
            && starts.get(next_start) == Some(&index)
        {
            next_start += 1;
            let k = row.hunk.unwrap_or_default();
            let w = label.width() as u16;
            let rw = REVERT.width() as u16;
            if body.width > w + 24 {
                let rect = Rect::new(body.x + body.width - w, y, w, 1);
                out.set_stringn(rect.x, y, label, w as usize, theme.neutral("quickDiff.action"));
                hit.buttons.push((rect, k));
                // The button covers the line's last columns (the right side's): scrolling
                // reaches past them.
                widest = widest.max(under.0 + w as usize);
            }
            let revert = match (revertible, inline) {
                (false, _) => None,
                (true, false) if half > rw + 12 => Some(Rect::new(body.x + half - rw, y, rw, 1)),
                (true, true) if body.width > w + rw + 25 => Some(Rect::new(body.x + body.width - w - rw - 1, y, rw, 1)),
                _ => None,
            };
            if let Some(rect) = revert {
                out.set_stringn(rect.x, y, REVERT, rw as usize, theme.neutral("diffEditor.revertAction"));
                hit.reverts.push((rect, k));
                // Side by side over the left side's end; inline left of Stage, over both.
                let over = if inline { w + rw + 1 } else { rw };
                widest = widest.max(under.1 + over as usize);
            }
        } else if compare && starts.get(next_start) == Some(&index) {
            next_start += 1;
            let k = row.hunk.unwrap_or_default();
            let aw = TO_RIGHT.width() as u16;
            let key = theme.neutral("diffEditor.revertAction");
            // `←` then `→`: side by side at the left column's right end, next to the divider (the
            // right column's line number stays visible); inline at the row's right end.
            let spots = if inline {
                (body.width > 2 * aw + 25).then(|| {
                    let x = body.x + body.width - aw;
                    (x, x - aw - 1)
                })
            } else {
                (half > 2 * aw + 12 && body.width - half - 1 > 12).then(|| {
                    let x = body.x + half - aw;
                    (x, x - aw)
                })
            };
            if let Some((right_x, left_x)) = spots {
                for (x, label, to_right) in [(right_x, TO_RIGHT, true), (left_x, TO_LEFT, false)] {
                    let rect = Rect::new(x, y, aw, 1);
                    out.set_stringn(x, y, label, aw as usize, key);
                    hit.moves.push((rect, k, to_right));
                }
                // Over the end of the line under them: inline both lines', else the left side's.
                let over = if inline { 2 * aw + 1 } else { 2 * aw };
                widest = widest.max(under.1 + over as usize);
            }
        }
    }
    d.scroll_width.measure(widest);
    let cursor = composer_cell
        .or(cursor_cell.filter(|_| !composing))
        .filter(|_| focused)
        .map(|(x, y)| Position { x, y });
    (hit, cursor)
}

/// One row of a thread block: the frame in `review.thread.border`, headers in
/// `review.thread.header` (`review.thread.resolved` for a resolved thread), comments in
/// `review.thread.text`. A draft's frame and header are `review.draft.*`; a comment box's frame is
/// `review.composer.border` and its buttons `review.composer.button`.
fn draw_block_line(
    out: &mut Canvas,
    body: Rect,
    y: u16,
    line: &BlockLine,
    block: &review_blocks::ThreadBlock,
    width: usize,
    theme: &Theme,
) {
    use review_blocks::Role;
    let x = body.x + review_blocks::INDENT as u16;
    let room = body
        .width
        .saturating_sub(review_blocks::INDENT as u16)
        .min(width as u16) as usize;
    let text = theme.neutral("review.thread.text");
    let (border, head) = match block.role {
        Role::Thread | Role::Comment => (
            theme.neutral("review.thread.border"),
            theme.neutral(if block.resolved {
                "review.thread.resolved"
            } else {
                "review.thread.header"
            }),
        ),
        Role::Draft => (
            theme.neutral("review.draft.border"),
            theme.neutral("review.draft.header"),
        ),
        Role::Composer { .. } => (
            theme.neutral("review.composer.border"),
            theme.neutral("review.thread.header"),
        ),
    };
    out.set_style(Rect::new(x, y, room as u16, 1), text);
    match line.kind {
        BlockKind::Header | BlockKind::Reply => {
            out.set_stringn(x, y, &line.text, room, head);
            // The corner in the frame's colour (the text starts with `┌` / `├`).
            let corner = if line.kind == BlockKind::Header { "┌" } else { "├" };
            out.set_stringn(x, y, corner, 1.min(room), border);
            if line.kind == BlockKind::Header
                && let Some(cols) = review_blocks::outdated_cols(block, line)
            {
                // The forge's "outdated" tag, dimmed.
                let w = cols.len().min(room.saturating_sub(cols.start));
                out.set_style(
                    Rect::new(x + cols.start as u16, y, w as u16, 1),
                    theme.neutral("sideBar.dim"),
                );
            }
        }
        BlockKind::Footer => {
            out.set_stringn(x, y, &line.text, room, border);
        }
        BlockKind::Code => {
            // A suggestion's line: the inserted lines' background.
            out.set_style(
                Rect::new(x, y, room as u16, 1),
                theme.neutral("diffEditor.insertedLineBackground"),
            );
            out.set_stringn(
                x,
                y,
                &line.text,
                room,
                text.patch(theme.neutral("diffEditor.insertedLineBackground")),
            );
            out.set_stringn(x, y, "│", 1.min(room), border);
        }
        BlockKind::Body | BlockKind::Buttons | BlockKind::Toolbar => {
            out.set_stringn(x, y, &line.text, room, text);
            out.set_stringn(x, y, "│", 1.min(room), border);
            if line.kind == BlockKind::Toolbar
                && let Role::Composer { kind, .. } = block.role
            {
                let style = theme.neutral("review.composer.tool");
                for (cols, _) in review_blocks::composer_tool_cols(kind, width) {
                    let w = cols.len().min(room.saturating_sub(cols.start));
                    out.set_style(Rect::new(x + cols.start as u16, y, w as u16, 1), style);
                }
            } else if line.kind == BlockKind::Buttons
                && let Role::Composer { submit, now, .. } = block.role
            {
                let style = theme.neutral("review.composer.button");
                for (cols, _) in review_blocks::composer_button_cols(submit, now, width) {
                    let w = cols.len().min(room.saturating_sub(cols.start));
                    out.set_style(Rect::new(x + cols.start as u16, y, w as u16, 1), style);
                }
            } else if line.kind == BlockKind::Buttons && matches!(block.role, Role::Thread | Role::Comment) {
                let style = theme.neutral("review.thread.button");
                for (cols, _, _) in review_blocks::thread_buttons(block) {
                    let w = cols.len().min(room.saturating_sub(cols.start));
                    out.set_style(Rect::new(x + cols.start as u16, y, w as u16, 1), style);
                }
            }
        }
    }
}

/// One side of a side-by-side row.
struct Half<'a> {
    rect: Rect,
    /// The line's number and what to draw of it; `None`: filler.
    line: Option<(usize, Line<'a>)>,
    digits: usize,
    left_col: usize,
    tab_width: usize,
    current: bool,
    /// The selected bytes of the line, and whether its line break is selected.
    sel: Option<(Range<usize>, bool)>,
    /// A review comment's bar beside the number.
    mark: Option<Style>,
    /// The find matches in the line (`true`: the selected one).
    finds: Vec<(Range<usize>, bool)>,
}

/// Draws one side of a row (its number, then its text; filler when it has no line). Returns
/// where its text starts and the line's width (0 for filler).
fn draw_half(
    out: &mut Canvas,
    h: &Half,
    kind: Kind,
    removed: bool,
    part: Option<Range<usize>>,
    st: &Styles,
) -> ((u16, u16), usize) {
    let Rect { x, y, width, .. } = h.rect;
    let text_x = x + (h.digits as u16 + 2).min(width);
    let Some((line, text)) = &h.line else {
        out.set_stringn(x, y, "╱".repeat(width as usize), width as usize, st.fill);
        return ((text_x, y), 0);
    };
    let bg = match kind {
        Kind::Same if h.current => st.current,
        Kind::Same => st.base,
        _ if removed => st.removed,
        _ => st.inserted,
    };
    out.set_stringn(x, y, " ".repeat(width as usize), width as usize, bg);
    let number = if h.current { st.gutter_active } else { st.gutter };
    let number = Style { bg: bg.bg, ..number };
    out.set_stringn(x, y, format!("{:>w$} ", line + 1, w = h.digits), width as usize, number);
    if let Some(m) = h.mark
        && (h.digits as u16) < width
    {
        out.set_stringn(x + h.digits as u16, y, LINE_MARK, 1, number.patch(m));
    }
    let highlight = part.map(|p| (p, if removed { st.removed_text } else { st.inserted_text }));
    let room = width.saturating_sub(text_x - x);
    let w = draw_text(
        out,
        (text_x, y, room),
        text,
        h.left_col,
        h.tab_width,
        bg,
        highlight,
        h.sel.clone(),
        &h.finds,
        st,
    );
    ((text_x, y), w)
}

/// Draws a row of the one-column layout: both line numbers, `-` / `+`, the text. Returns where
/// its text starts and the line's width.
#[allow(clippy::too_many_arguments)]
fn draw_inline(
    out: &mut Canvas,
    body: Rect,
    y: u16,
    row: &Row,
    kind: Kind,
    line: Line,
    (digits, base): (usize, usize),
    left_col: usize,
    tab_width: usize,
    st: &Styles,
    current: bool,
    sel: Option<(Range<usize>, bool)>,
    mark: Option<Style>,
    found: &[(Range<usize>, bool)],
) -> ((u16, u16), usize) {
    let (bg, sign) = match kind {
        Kind::Removed => (st.removed, "-"),
        Kind::Added | Kind::Changed => (st.inserted, "+"),
        Kind::Same if current => (st.current, " "),
        Kind::Same => (st.base, " "),
    };
    let width = body.width as usize;
    out.set_stringn(body.x, y, " ".repeat(width), width, bg);
    let number = if current { st.gutter_active } else { st.gutter };
    let number = Style { bg: bg.bg, ..number };
    let n = |l: Option<usize>| l.map_or(String::new(), |l| (l + 1 + base).to_string());
    let gutter = format!("{:>w$} {:>w$} ", n(row.left), n(row.right), w = digits);
    let (gx, _) = out.set_stringn(body.x, y, &gutter, width, number);
    // The bar goes in the space after the second number.
    if let Some(m) = mark
        && gx > body.x
    {
        out.set_stringn(gx - 1, y, LINE_MARK, 1, number.patch(m));
    }
    let (sx, _) = out.set_stringn(
        gx,
        y,
        format!("{sign} "),
        width.saturating_sub((gx - body.x) as usize),
        bg,
    );
    let room = body.width.saturating_sub(sx - body.x);
    let w = draw_text(out, (sx, y, room), &line, left_col, tab_width, bg, None, sel, found, st);
    ((sx, y), w)
}

/// A line's text from display column `left_col`, `width` cells at most, through
/// `pos::display_grapheme` (tabs, control characters) as the editor draws it: the token colours
/// of its spans over `style`, then `highlight`'s background over a byte range, the find matches
/// (`found`, in order), the selection, and the selected match over that. Returns the line's whole
/// width (the part past the edge only measured).
#[allow(clippy::too_many_arguments)]
fn draw_text(
    out: &mut Canvas,
    (x, y, width): (u16, u16, u16),
    line: &Line,
    left_col: usize,
    tab_width: usize,
    style: Style,
    highlight: Option<(Range<usize>, Style)>,
    sel: Option<(Range<usize>, bool)>,
    found: &[(Range<usize>, bool)],
    st: &Styles,
) -> usize {
    let width = width as usize;
    let mut col = 0usize;
    let mut k = 0;
    let mut fi = 0;
    // The other matches' colour for the line's background (`style`: a removed, an added or an
    // unchanged line's).
    let other_match = if style == st.removed {
        st.find_highlight_removed
    } else if style == st.inserted {
        st.find_highlight_inserted
    } else {
        st.find_highlight
    };
    for (off, g) in line.text.grapheme_indices(true) {
        let (shown, w) = pos::display_grapheme(g, DisplayCol(col), tab_width);
        if col < left_col {
            col += w;
            continue;
        }
        if col + w > left_col + width {
            return pos::col_after(&line.text[off..], DisplayCol(col), tab_width).0;
        }
        let mut s = style;
        let at = line.start + off;
        while k < line.spans.len() && line.spans[k].end.0 <= at {
            k += 1;
        }
        if let Some(span) = line.spans.get(k)
            && span.start.0 <= at
        {
            s = s.patch(st.tokens[span.highlight.index()]);
        }
        if let Some((range, h)) = &highlight
            && range.contains(&off)
        {
            s = s.patch(*h);
        }
        if g.starts_with(|c: char| c.is_control()) && g != "\t" {
            s = s.patch(st.control);
        }
        while fi < found.len() && found[fi].0.end <= off {
            fi += 1;
        }
        let in_match = found.get(fi).filter(|(r, _)| r.contains(&off));
        if let Some((_, false)) = in_match {
            s = s.patch(other_match);
        }
        if let Some((range, _)) = &sel
            && range.contains(&off)
        {
            s = s.patch(st.selection);
        }
        if let Some((_, true)) = in_match {
            s = s.patch(st.find_match);
        }
        out.set_stringn(x + (col - left_col) as u16, y, &shown, w, s);
        col += w;
    }
    // A selected line break: one cell past the text.
    if let Some((_, true)) = sel
        && col >= left_col
        && col - left_col < width
    {
        out.set_stringn(x + (col - left_col) as u16, y, " ", 1, style.patch(st.selection));
    }
    col
}

/// A review diff's inline blame label and commit: the caret's line on the right side, when the
/// selection stays on it and the file's buffer still has that line's text (an edit whose diff
/// isn't read yet: none until it is).
fn blame_label(d: &DiffTab, buf: &Buffer) -> Option<(String, Option<git2::Oid>)> {
    let caret = d.caret;
    if !d.pair.is_review() || !caret.right || caret.anchor.0 != caret.head.0 {
        return None;
    }
    let (line, rope) = (caret.head.0, &buf.rope);
    if line >= pos::line_count(rope) {
        return None;
    }
    let (start, end) = (pos::line_start(rope, line), pos::line_end(rope, line));
    if rope.slice(start.0..end.0) != d.side_text(true, line) {
        return None;
    }
    let shown = buf.blame.line(rope, line)?;
    let id = match shown {
        blame::Line::Committed(c) => Some(c.id),
        blame::Line::Uncommitted => None,
        blame::Line::Pending => return None,
    };
    Some((blame::label(shown, crate::history::now_ms()), id))
}

/// The line number a row draws inline.
fn line_no(row: &Row) -> usize {
    match row.kind() {
        Kind::Removed => row.left.unwrap_or_default(),
        _ => row.right.unwrap_or_default(),
    }
}

/// The find matches in line `line` of a side (`right`), its text `text`: each marked selected
/// when it is exactly the caret's selection. None without a query.
fn finds(
    find: Option<&Matcher>,
    caret: &crate::diff_caret::Caret,
    right: bool,
    line: usize,
    text: &str,
) -> Vec<(Range<usize>, bool)> {
    let Some(m) = find else { return Vec::new() };
    let (lo, hi) = caret.ordered();
    let selected = (caret.right == right && lo.0 == line && hi.0 == line).then_some(lo.1..hi.1);
    let mut out = Vec::new();
    m.each_in_line(text.as_bytes(), |s, e| {
        out.push((s..e, selected == Some(s..e)));
        true
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use jtui::style::Rgb;

    fn red() -> Style {
        Style::new().fg(Rgb::hex(0xff0000))
    }

    fn canvas(w: u16) -> Canvas {
        Canvas::new(Rect::new(3, 2, w, 1))
    }

    fn texts(c: &Canvas, base: Style) -> Vec<(usize, String)> {
        c.runs(base)[0].iter().map(|r| (r.col, r.text.clone())).collect()
    }

    #[test]
    fn canvas_merges_equal_styles_and_leaves_blank_base_cells_out() {
        let mut c = canvas(12);
        c.set_stringn(3, 2, "ab", 10, red());
        c.set_stringn(5, 2, "cd", 10, red());
        c.set_stringn(9, 2, "e", 10, Style::new());
        // The red neighbours are one run; the blank base cells in between are not runs.
        assert_eq!(texts(&c, Style::new()), [(0, "abcd".to_string()), (6, "e".to_string())]);
        // A blank cell of another style is a run of its own.
        c.set_style(Rect::new(7, 2, 1, 1), Style::new().bg(Rgb::hex(0x00ff00)));
        assert_eq!(
            texts(&c, Style::new()),
            [(0, "abcd".to_string()), (4, " ".to_string()), (6, "e".to_string())]
        );
    }

    #[test]
    fn canvas_wide_symbols_take_two_columns_once() {
        let mut c = canvas(8);
        c.set_stringn(3, 2, "a漢b", 8, red());
        c.set_stringn(7, 2, "x", 8, Style::new());
        // Nothing doubled: the hidden half is no run text, and the next run starts at column 4.
        let runs = c.runs(Style::new());
        assert_eq!(runs[0][0].text, "a漢b");
        assert_eq!(runs[0][0].text.width(), 4);
        assert_eq!((runs[0][1].col, runs[0][1].text.as_str()), (4, "x"));
    }

    #[test]
    fn canvas_skips_controls_and_clips_wide_symbols_at_the_edge() {
        let mut c = canvas(3);
        // The tab is dropped; the wide symbol that doesn't fit in the last column is not drawn.
        let end = c.set_stringn(3, 2, "\ta\t漢漢", 3, red());
        assert_eq!(end, (6, 2));
        assert_eq!(texts(&c, Style::new()), [(0, "a漢".to_string())]);
        // Writing past the canvas's right edge or below it draws nothing.
        let mut c = canvas(3);
        c.set_stringn(6, 2, "zz", 5, red());
        c.set_stringn(3, 9, "zz", 5, red());
        assert!(c.runs(Style::new())[0].is_empty());
    }

    #[test]
    fn canvas_patches_like_a_buffer() {
        let bg = Style::new().bg(Rgb::hex(0x00ff00));
        let mut c = canvas(4);
        c.set_style(Rect::new(3, 2, 4, 1), bg);
        c.set_stringn(3, 2, "ab", 4, red());
        let runs = c.runs(Style::new());
        // The text keeps the row's background and gains its foreground; the rest is the background.
        assert_eq!(runs[0][0].style, bg.patch(red()));
        assert_eq!(runs[0][0].text, "ab");
        assert_eq!(runs[0][1].style, bg);
        // A style set over text already there is patched in: the foreground survives.
        let mut c2 = canvas(4);
        c2.set_stringn(3, 2, "ab", 4, red());
        c2.set_style(Rect::new(3, 2, 4, 1), bg);
        c2.style_cell(4, 2, Style::new().add_modifier(jtui::style::Mods::BOLD));
        let runs = c2.runs(Style::new());
        assert_eq!(runs[0][0].style, red().patch(bg));
        assert_eq!(runs[0][0].text, "a");
        assert_eq!(runs[0][1].style.fg, red().fg);
        assert!(runs[0][1].style.mods.contains(jtui::style::Mods::BOLD));
        // Cells of the base style that are blank are left out.
        assert_eq!(c.runs(bg)[0].len(), 1);
    }
}
