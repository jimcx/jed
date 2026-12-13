//! The editor as rows of styled runs, frontend-neutral: what both the terminal and the GUI draw.
//! `editor_rows` fits the view, then walks the visible rows once, layering per grapheme the syntax
//! colours, semantic tokens, matched brackets, squiggles, rendered whitespace, selection
//! occurrences, find matches, selections, secondary cursors, merge conflicts (block backgrounds,
//! marker labels, the action row) and the cursor line's inline blame. It holds no app state and
//! draws nothing: `ui::editor` paints the rows into the ratatui buffer, jed-gui into its window.
//!
//! Positions are cells (text columns from the text area's left edge, rows from the area's top);
//! styles are the neutral `jtui::style::Style` (`theme.neutral(key)`), already patched together.
//! Only the data on screen is read: the selections, matches and marks are looked up with one
//! binary search for the viewport and walked with one index each (60k selections stay cheap), and
//! adjacent graphemes of equal style are merged into one `Run`.

use std::borrow::Cow;

use jtui::style::Style;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::blame;
use crate::buffer::pos::{self, ByteIdx, DisplayCol};
use crate::buffer::{Buffer, BufferId};
use crate::conflict::Choice;
use crate::diagnostics::{self, Severity};
use crate::edit::{CursorStyle, RenderWhitespace, SemanticHighlighting, Settings};
use crate::find::FindWidget;
use crate::layout::MergeButton;
use crate::search::Match;
use crate::theme::Theme;
use crate::ui::semantic;
use crate::ui::walk::{PointWalk, SortedWalk};
use crate::view::View;

/// What else the editor shows besides the buffer.
pub struct Overlay<'a> {
    /// Shows the terminal cursor (the focused group, nothing else open).
    pub focused: bool,
    /// The find widget, when it's open on this view and its matches are for this text.
    pub find: Option<&'a FindWidget>,
    /// Which spaces and tabs are drawn as `·` / `→` (`App::render_whitespace`).
    pub whitespace: RenderWhitespace,
    /// Inline blame is on (`app.blame.on`): the primary cursor line's blame after its text.
    pub blame: bool,
    /// Long lines wrap at the text width (`App::word_wrap`), drawn on screen rows.
    pub wrapping: bool,
    /// Sticky scroll (`sticky_scroll`): given the buffer, the first text line drawn and how many
    /// lines at most, the lines of the enclosing scopes to pin over the top rows, outermost first.
    /// Called once per layout, after the view is fitted.
    pub sticky: Option<StickyLines<'a>>,
}

/// What `Overlay::sticky` calls: `(buffer, top line, most lines)` to the lines to pin.
pub type StickyLines<'a> = &'a dyn Fn(&Buffer, usize, usize) -> Vec<usize>;

/// Sticky scroll pins at most this many lines (VS Code's `maxLineCount`), and at most half the
/// editor's rows.
pub const STICKY_MAX: usize = 5;

impl<'a> Overlay<'a> {
    /// The overlay for buffer `id`'s tab (`buf`): the find widget when it's `find_here` (this is the
    /// active group), visible and its matches are for this text; no whitespace glyphs on a log or
    /// a commit (a buffer with no file that isn't untitled: read, not edited). Both frontends
    /// build theirs here.
    #[allow(clippy::too_many_arguments)]
    pub fn for_tab(
        focused: bool,
        find: &'a FindWidget,
        find_here: bool,
        id: BufferId,
        buf: &Buffer,
        whitespace: RenderWhitespace,
        blame: bool,
        wrapping: bool,
    ) -> Self {
        Overlay {
            focused,
            find: (find_here && find.visible && find.is_current(id, buf.revision())).then_some(find),
            whitespace: if !buf.has_file() && !buf.is_untitled() {
                RenderWhitespace::None
            } else {
                whitespace
            },
            blame,
            wrapping,
            sticky: None,
        }
    }
}

/// Spaces and tabs only, as VS Code's renderer (other Unicode spaces aren't whitespace here).
fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// The action row after a conflict's `<<<<<<<` line: its buttons' labels and what they do
/// (VS Code's Accept Current / Incoming / Both, then Compare).
const MERGE_ACTIONS: [(&str, MergeButton); 4] = [
    (" Accept Current ", MergeButton::Accept(Choice::Current)),
    (" Accept Incoming ", MergeButton::Accept(Choice::Incoming)),
    (" Accept Both ", MergeButton::Accept(Choice::Both)),
    (" Compare ", MergeButton::Compare),
];

/// Where a line's leading whitespace ends and its trailing whitespace starts (byte offsets into
/// the line; a blank line is all leading and all trailing). Only for the modes that need them.
fn whitespace_bounds(mode: RenderWhitespace, line: &str) -> (usize, usize) {
    match mode {
        RenderWhitespace::Boundary => (
            line.len() - line.trim_start_matches(is_blank).len(),
            line.trim_end_matches(is_blank).len(),
        ),
        RenderWhitespace::Trailing => (0, line.trim_end_matches(is_blank).len()),
        _ => (0, line.len()),
    }
}

/// Whether the grapheme `g` at byte `off` of `line` is whitespace drawn as `·` / `→` in `mode`
/// (VS Code's `renderWhitespace`): `bounds` from `whitespace_bounds`, `selected` whether it's in
/// a selection. `boundary` leaves out a single space between two non-whitespace chars.
fn shows_whitespace(
    mode: RenderWhitespace,
    line: &str,
    off: usize,
    g: &str,
    (lead_end, trail_start): (usize, usize),
    selected: bool,
) -> bool {
    let tab = g == "\t";
    if !tab && g != " " {
        return false;
    }
    match mode {
        RenderWhitespace::None => false,
        RenderWhitespace::All => true,
        RenderWhitespace::Selection => selected,
        RenderWhitespace::Trailing => off >= trail_start,
        RenderWhitespace::Boundary => {
            // Space and tab are ASCII, so the neighbouring bytes tell.
            let blank_at = |i: Option<usize>| {
                i.and_then(|i| line.as_bytes().get(i))
                    .is_some_and(|b| matches!(b, b' ' | b'\t'))
            };
            tab || off < lead_end || off >= trail_start || blank_at(off.checked_sub(1)) || blank_at(Some(off + 1))
        }
    }
}

/// The gutter's width for `rope`: its line numbers (at least 3 digits) and a space each side.
fn gutter_width(rope: &ropey::Rope) -> u16 {
    (pos::line_count(rope).to_string().len().max(3) + 2) as u16
}

/// The text width `render` gives `rope` in an editor area `width` columns wide (the gutter
/// excluded): what a commit tab is rendered for before it's drawn.
pub fn text_width(width: u16, rope: &ropey::Rope) -> usize {
    width.saturating_sub(gutter_width(rope)).max(1) as usize
}

/// One screen row the editor draws: a whole line, or one of its wrapped rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct VisualRow {
    /// The 0-based line.
    line: usize,
    /// The row within the line (0 when not wrapping, 0..`rows` when it is).
    sub: usize,
    /// How many screen rows the line has at the view's width (1 when not wrapping).
    rows: usize,
    /// The row's first byte, within the line's content (0 when not wrapping).
    start: usize,
    /// The byte past the row's last grapheme, within the line's content (0 when not wrapping).
    end: usize,
    /// The display column the row's text starts at: the indentation on continuation rows.
    col: usize,
}

/// The screen rows `view` shows, top first: while wrapping, a line's rows from `top_row`, then
/// the next line's from its first row. Only the rows laid out here are drawn (and the overlays'
/// byte range covers only them); the rows' break points come from `view.wrap`.
fn visual_rows(
    rope: &ropey::Rope,
    view: &mut View,
    revision: u64,
    wrapping: bool,
    total: usize,
    tab: usize,
) -> Vec<VisualRow> {
    let draw = view.draw_rows();
    let mut out = Vec::with_capacity(draw);
    let mut line = view.top_line();
    let mut sub = if wrapping { view.top_row() } else { 0 };
    while out.len() < draw && line < total {
        let (rows, start, end, col) = if wrapping {
            let layout = view.wrap.layout(rope, revision, line, view.width, tab);
            let sub = sub.min(layout.len() - 1);
            let row = layout.rows()[sub];
            (layout.len(), row.start.0, layout.row_end(sub).0, row.col.0)
        } else {
            (1, 0, 0, 0)
        };
        let current = sub.min(rows - 1);
        out.push(VisualRow {
            line,
            sub: current,
            rows,
            start,
            end,
            col,
        });
        sub = current + 1;
        if sub >= rows {
            line += 1;
            sub = 0;
        }
    }
    out
}

/// One styled piece of a row's text: `text` starts at cell `col` of the text area (cells scrolled
/// off to the left are already cut) and covers as many cells as it is wide. Equal-styled
/// neighbours are merged, so a row has a handful of runs, not one per grapheme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub col: usize,
    /// What to show: rendered whitespace is already `·` / `→   `, a control character its
    /// `display_grapheme` form.
    pub text: String,
    /// The final style, the row's patched with each layer's.
    pub style: Style,
    pub kind: RunKind,
}

/// What a `Run` is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    /// The line's own text.
    Text,
    /// The one blank cell past the line's end that a selection over the line break, a secondary
    /// cursor there or a squiggle on an empty line paints.
    Eol,
    /// A merge conflict marker's label (`(Current Change)`, …).
    Label,
    /// A merge conflict action-row button (`MergeButtonCell` says what it does).
    Button,
    /// Inline blame's label, after the hash.
    Blame,
    /// Inline blame's commit hash (a click opens the commit).
    BlameHash,
}

/// One screen row of the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The 0-based line.
    pub line: usize,
    /// The row within the line (0 when not wrapping).
    pub sub: usize,
    /// How many rows the line has at the view's width.
    pub wrap_rows: usize,
    /// The row's background and defaults (the editor's, the cursor line's highlight, a merge
    /// block's), for the whole row including the gutter.
    pub style: Style,
    /// The line number text (` {:>digits} `, `gutter_cols` wide) with its style (the row's
    /// background in it), on a line's first row only.
    pub number: Option<(String, Style)>,
    /// Quick diff's marker glyph in the gutter's last column, with its style.
    pub marker: Option<(&'static str, Style)>,
    /// The text and what follows it, in increasing column order.
    pub runs: Vec<Run>,
}

/// A merge conflict action-row button as laid out, in text-area cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MergeButtonCell {
    pub row: usize,
    pub col: usize,
    pub cells: usize,
    pub button: MergeButton,
    /// The conflict's start (its `<<<<<<<`).
    pub conflict: ByteIdx,
}

/// The inline blame's hash and the full commit id a click on it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlameHashCell {
    pub row: usize,
    pub col: usize,
    pub cells: usize,
    pub id: String,
}

/// What `editor_rows` laid out.
#[derive(Debug, Clone, PartialEq)]
pub struct EditorRows {
    /// The gutter's width in cells and the digits its line numbers have.
    pub gutter_cols: usize,
    pub digits: usize,
    /// The text area's width in cells (the area minus the gutter).
    pub text_cols: usize,
    /// The editor's base style (the area's background).
    pub base: Style,
    /// The visible rows, top first (fewer than asked at the end of the buffer).
    pub rows: Vec<Row>,
    /// Sticky scroll's pinned lines (outermost first), drawn over `rows[..sticky.len()]` at whole
    /// row positions (not shifted by `top_frac`); empty when off. `cursor` is `None` under them.
    pub sticky: Vec<Row>,
    /// How far the first row is scrolled up, as a fraction of a row (`View::top_frac`): a pixel
    /// frontend draws everything that far up and clips; `rows` then has one extra, partly
    /// visible, row at the bottom.
    pub top_frac: f32,
    /// The view's scroll target in absolute rows (`View::target_rows`) and whether the pointer
    /// set it (`View::target_by_pointer`): what a frontend animating scrolls compares between
    /// frames. `top_frac` and `rows` are of the row it laid out (the target, or `draw_at`'s).
    pub target_rows: f64,
    pub target_by_pointer: bool,
    /// What the scroll belongs to (buffer, revision, size, wrapping): an animation only runs
    /// between frames with the same key, so switching tabs, editing and resizing jump.
    pub scroll_key: u64,
    /// The visible ruler columns (text-area cells) and their style: drawn only in cells that
    /// show no text.
    pub rulers: Vec<usize>,
    pub ruler_style: Style,
    /// The primary cursor's (column in the text area, row), when the view is focused and it's
    /// on screen.
    pub cursor: Option<(usize, usize)>,
    /// The widest line measured (sideways scrolling), 0 while wrapping.
    pub widest: usize,
    pub merge_buttons: Vec<MergeButtonCell>,
    pub blame_hash: Option<BlameHashCell>,
}

/// Appends `text` (`w` cells wide in the buffer's own measure) at `col` to `runs`, merging it into
/// the last run when that is text of the same style ending exactly at `col`. `end` is the column
/// the last run ends at.
fn push_cell(runs: &mut Vec<Run>, end: &mut usize, col: usize, text: &str, w: usize, style: Style) {
    let tw = text.width();
    if tw == w
        && col == *end
        && let Some(last) = runs.last_mut()
        && last.kind == RunKind::Text
        && last.style == style
    {
        last.text.push_str(text);
    } else {
        runs.push(Run {
            col,
            text: text.to_string(),
            style,
            kind: RunKind::Text,
        });
    }
    *end = col + tw;
}

/// Lays out the editor in `cols` × `height` cells (the gutter included): fits `view` to the text
/// area (`View::fit`, which also scrolls to reveal what was asked), then builds the visible rows.
/// Also measures the widest line for sideways scrolling.
pub fn editor_rows(
    buf: &mut Buffer,
    view: &mut View,
    theme: &Theme,
    s: &Settings,
    overlay: Overlay,
    cols: usize,
    height: usize,
) -> EditorRows {
    let focused = overlay.focused;
    let s = &s.for_buffer(buf);
    let tab = s.tab_width;
    let rope = &buf.rope;
    let total = pos::line_count(rope);
    let digits = total.to_string().len().max(3);
    let gutter_w = gutter_width(rope) as usize;
    let text_cols = cols.saturating_sub(gutter_w);

    let wrapping = overlay.wrapping;
    let revision = buf.revision();
    // What a reveal asks to show, to keep it clear of the pinned lines below.
    let revealed = view
        .reveal_range
        .map(|r| r.0)
        .or(view.reveal_pos)
        .or_else(|| view.reveal_cursor.then(|| view.selections.primary().head));
    view.fit(text_cols, height, wrapping, tab, rope, revision);
    // Sticky scroll's lines, from the fitted top line. A reveal scrolls further up while the
    // pinned lines would cover what it showed (each step can pin more, so asked again).
    let mut sticky_lines = Vec::new();
    if let Some(lines) = overlay.sticky {
        let max = (height / 2).min(STICKY_MAX);
        sticky_lines = lines(buf, view.top_line(), max);
        for _ in 0..=STICKY_MAX {
            match revealed {
                Some(at) if view.keep_below(rope, at, sticky_lines.len(), tab) => {
                    sticky_lines = lines(buf, view.top_line(), max);
                }
                _ => break,
            }
        }
    }
    // The rows to draw, top first: a wrapped line takes several. Their byte range is what the
    // byte-range overlays below look at, so nothing off screen is walked.
    let rows = visual_rows(rope, view, revision, wrapping, total, tab);
    // Sideways scrolling is off while wrapping: the rows already fit the text width.
    let left = if wrapping { 0 } else { view.left_col };

    let n = |key: &str| theme.neutral(key);
    let base = n("editor");
    let current_line_style = base.patch(n("editor.lineHighlight"));
    let selection = n("editor.selection");
    // Secondary cursors as the terminal draws the primary: a block reversed, a bar or an
    // underline as an underlined cell (the char stays readable).
    let secondary_cursor = n(match s.cursor_style {
        CursorStyle::Block => "editor.cursor.secondary",
        CursorStyle::Line | CursorStyle::Underline => "editor.cursor.secondaryUnderline",
    });
    let find_match = n("editor.findMatch");
    let find_highlight = n("editor.findMatchHighlight");
    let control = n("editor.whitespace.control");
    let whitespace = overlay.whitespace;
    let whitespace_fg = n("editorWhitespace.foreground");
    let gutter = n("gutter");
    let gutter_active = n("gutter.active");

    let primary = view.selections.primary().head;
    let cursor_line = pos::line_of(rope, primary);
    // Inline blame: the cursor line's label (one binary search), unless the primary selection
    // spans lines.
    let blame = overlay
        .blame
        .then(|| {
            let sel = view.selections.primary();
            if pos::line_of(rope, sel.start()) != pos::line_of(rope, sel.end()) {
                return None;
            }
            let line = buf.blame.line(rope, cursor_line)?;
            let id = match line {
                blame::Line::Committed(c) => Some(c.id),
                blame::Line::Uncommitted => None,
                // No label until the commit is known.
                blame::Line::Pending => return None,
            };
            Some((blame::label(line, crate::history::now_ms()), id))
        })
        .flatten();
    let blame_style = n("git.blame.editorDecorationForeground");
    let hash_style = blame_style.patch(n("git.blame.hash"));
    let mut blame_hash: Option<BlameHashCell> = None;
    let last_line = (view.top_line() + view.draw_rows()).min(total - 1);
    // Only the data on screen: there may be tens of thousands of selections and matches. While
    // wrapping, a line can extend past the view, so the range is the first drawn row's start to
    // the last drawn row's end.
    let (visible_start, visible_end) = if wrapping {
        let start = rows.first().map_or_else(
            || pos::line_start(rope, view.top_line()),
            |r| ByteIdx(pos::line_start(rope, r.line).0 + r.start),
        );
        let end = rows
            .last()
            .map_or(start, |r| ByteIdx(pos::line_start(rope, r.line).0 + r.end));
        (start, end.max(start))
    } else {
        (pos::line_start(rope, view.top_line()), pos::line_end(rope, last_line))
    };
    // The primary selection's text elsewhere (cached: searched only when it or the text changes).
    let needle = s
        .selection_highlight
        .then(|| crate::occurrences::needle(rope, view.selections.primary()))
        .flatten();
    view.occurrences.refresh(rope, revision, needle);
    let sels = view.selections.overlapping(visible_start, visible_end);
    #[cfg(test)]
    tests::LAST_VISIBLE_SELECTIONS.set(sels.len());
    // Matched brackets at the cursors on screen (cached in the view: recomputed only when the
    // text or those cursors change).
    let bracket_marks: Vec<ByteIdx> = if s.match_brackets {
        let heads: Vec<ByteIdx> = sels.iter().map(|s| s.head).collect();
        view.brackets.get(rope, &buf.syntax, buf.revision(), &heads).to_vec()
    } else {
        Vec::new()
    };
    let bracket_match = n("editor.bracketMatch");
    let mut brackets = PointWalk::new(&bracket_marks, |m| *m);

    // Syntax colours: the token's foreground, under selection / find backgrounds. From the
    // buffer's highlight cache (no query unless the tree changed or the view left the cached
    // lines); a commit's are git's (`CommitDoc::spans`).
    let lines = view.top_line()..last_line + 1;
    let spans: Vec<(ByteIdx, ByteIdx, Style)> = match &buf.commit {
        Some(c) => c
            .spans(rope, lines)
            .into_iter()
            .map(|(start, end, key)| (start, end, n(key)))
            .collect(),
        None => {
            let token_styles = theme.token_neutral();
            buf.syntax
                .spans(rope, lines)
                .iter()
                .map(|s| (s.start, s.end, token_styles[s.highlight.index()]))
                .collect()
        }
    };
    let mut tokens = SortedWalk::new(&spans, |s| s.0, |s| s.1);

    // Selections are sorted and bytes are visited in order, so one index walks them (and their
    // heads, which are sorted too: the secondary cursors are the heads but the primary's).
    let mut heads = PointWalk::new(sels, |s| s.head);
    let mut selected_at = SortedWalk::new(sels, |s| s.start(), |s| s.end());
    // Find matches on screen (from the widget's cache), walked the same way. The one that is
    // the primary selection is the current match.
    let view_range = visible_start..visible_end;
    let matches: &[Match] = overlay.find.map_or(&[], |f| f.matches_in(view_range.clone()));
    let mut match_walk = SortedWalk::new(matches, |m| m.start, |m| m.end);
    let occurrences = view.occurrences.matches_in(view_range.clone());
    let mut occurrence_walk = SortedWalk::new(occurrences, |m| m.start, |m| m.end);
    let occurrence_highlight = n("editor.selectionHighlight");
    let mut in_match = |b: ByteIdx| {
        let m = match_walk.at(b)?;
        let sel = view.selections.primary();
        Some(m.start == sel.start() && m.end == sel.end())
    };

    // Diagnostics on screen: the marks overlapping the viewport (binary search: there may be
    // thousands), flattened into runs (the most severe wins) and walked with one index. An empty
    // range is drawn under the char there, the one before at a line end, or the cell past an
    // empty line's end.
    let squiggles = Severity::ALL.map(|s| n(s.theme_key()));
    let spell_squiggle = n("editorSpell.foreground");
    let mut peek = pos::Peek::new(rope);
    // The spell checker's marks (their own colour) are flattened apart from the servers': a real
    // diagnostic wins where they overlap.
    let marks = buf.diagnostics.overlapping(view_range.start, view_range.end);
    let runs = diagnostics::runs(marks, |m| diagnostics::extent(rope, &mut peek, m));
    let spelling = buf.spell.marks.overlapping(view_range.start, view_range.end);
    let spell_runs = diagnostics::runs(spelling, |m| diagnostics::extent(rope, &mut peek, m));
    let mut run_walk = SortedWalk::new(&runs, |r| r.start, |r| r.end);
    let mut spell_walk = SortedWalk::new(&spell_runs, |r| r.start, |r| r.end);
    let mut squiggle_at = |b: ByteIdx| {
        run_walk
            .at(b)
            .map(|r| squiggles[r.severity as usize])
            .or_else(|| spell_walk.at(b).map(|_| spell_squiggle))
    };

    // The language server's semantic tokens on screen (binary search, then one index; a token with
    // no theme style leaves tree-sitter's colour) and the regions it marked inactive (clangd's
    // compiled-out code), whose foreground is dimmed over everything. Off: neither is read.
    let semantic_on = s.semantic_highlighting == SemanticHighlighting::On;
    let (sem_tokens, sem_inactive) = if semantic_on {
        (
            buf.semantic.overlapping(view_range.start, view_range.end),
            buf.semantic.overlapping_inactive(view_range.start, view_range.end),
        )
    } else {
        (&[][..], &[][..])
    };
    let sem_styles = (!sem_tokens.is_empty()).then(|| semantic::Styles::new(theme));
    let mut sem_walk = SortedWalk::new(sem_tokens, |t| t.start, |t| t.end);
    let mut semantic_at = |b: ByteIdx| {
        let t = sem_walk.at(b)?;
        sem_styles.as_ref()?.get(t.kind, t.mods)
    };
    let mut inactive_walk = SortedWalk::new(sem_inactive, |r| r.start, |r| r.end);
    let mut inactive_at = |b: ByteIdx| inactive_walk.at(b).is_some();

    // Quick diff's markers on screen (by line, increasing), in the gutter's last column.
    let markers = buf.quick_diff.visible(rope, view.top_line(), last_line);
    let mut qi = 0;
    let has_marker_col = gutter_w > 1 && cols > gutter_w;

    // Merge conflicts on screen: each block line's background (the markers' lines too) and the
    // labels after the `<<<<<<<`, `|||||||` and `>>>>>>>` lines, the first with the action row.
    // Both walk the visible conflicts in order (one index each), never the buffer per byte.
    let conflicts = buf.conflicts.scan(rope, revision);
    let (current_header, current_content) = (n("merge.currentHeaderBackground"), n("merge.currentContentBackground"));
    let (incoming_header, incoming_content) = (
        n("merge.incomingHeaderBackground"),
        n("merge.incomingContentBackground"),
    );
    let (common_header, common_content) = (n("merge.commonHeaderBackground"), n("merge.commonContentBackground"));
    let mut conflict_walk = SortedWalk::new(conflicts, |c| c.start, |c| c.end);
    let mut merge_at = |b: ByteIdx| -> Option<Style> {
        let c = conflict_walk.at(b)?;
        Some(if b < c.current.start {
            current_header
        } else if b < c.current.end {
            current_content
        } else if c.base.as_ref().is_some_and(|base| b < base.start) {
            common_header
        } else if b < c.base.as_ref().map_or(c.current.end, |base| base.end) {
            common_content
        } else if b < c.incoming.start {
            incoming_header
        } else if b < c.incoming.end {
            incoming_content
        } else {
            incoming_header
        })
    };
    /// A marker line's label and, on the `<<<<<<<` line, the conflict whose action row it gets.
    struct Marker {
        line: usize,
        label: &'static str,
        conflict: Option<ByteIdx>,
    }
    let view_end = pos::line_end(rope, last_line);
    let mut marker_rows: Vec<Marker> = Vec::new();
    for conflict in conflicts
        .iter()
        .filter(|c| c.start <= view_end && c.end > view_range.start)
    {
        marker_rows.push(Marker {
            line: pos::line_of(rope, conflict.start),
            label: "(Current Change)",
            conflict: Some(conflict.start),
        });
        if conflict.base.is_some() {
            marker_rows.push(Marker {
                line: pos::line_of(rope, conflict.current.end),
                label: "(Common Ancestor)",
                conflict: None,
            });
        }
        marker_rows.push(Marker {
            line: pos::line_of(rope, conflict.incoming.end),
            label: "(Incoming Change)",
            conflict: None,
        });
    }
    let mut mki = 0;
    let mut merge_buttons: Vec<MergeButtonCell> = Vec::new();
    let merge_button_style = n("quickDiff.action");

    // The widest line drawn, for sideways scrolling (`View::scroll_width`). Wrapping never
    // scrolls sideways, so wrapped rows aren't measured.
    let mut widest = 0;
    // The primary cursor's (row within its line, display column from that row's start).
    let cursor = focused.then(|| {
        if wrapping {
            let layout = view.wrap.layout(rope, revision, cursor_line, view.width, tab);
            let start = pos::line_start(rope, cursor_line);
            let (sub, col) = layout.row_of(ByteIdx(primary.0 - start.0));
            (sub, layout.rows()[sub].col.0 + col.0)
        } else {
            (0, pos::display_col(rope, primary, tab).0)
        }
    });
    let mut cursor_cell = None;
    let mut out_rows: Vec<Row> = Vec::with_capacity(rows.len());
    for (offset, visual) in rows.iter().enumerate() {
        let line = visual.line;
        let sub = visual.sub;
        let last = sub + 1 == visual.rows;
        let start = pos::line_start(rope, line);
        let row_style = if line == cursor_line { current_line_style } else { base };
        let row_style = match merge_at(start) {
            Some(merge) => row_style.patch(merge),
            None => row_style,
        };
        let mut row = Row {
            line,
            sub,
            wrap_rows: visual.rows,
            style: row_style,
            number: None,
            marker: None,
            runs: Vec::new(),
        };

        // The line number only on a line's first row; a continuation row's gutter stays blank.
        if sub == 0 {
            let num_style = if line == cursor_line {
                gutter.patch(gutter_active)
            } else {
                gutter
            };
            let on_row_bg = |style: Style| match row_style.bg {
                Some(bg) => style.bg(bg),
                None => style,
            };
            row.number = Some((format!(" {:>digits$} ", line + 1), on_row_bg(num_style)));
            while qi < markers.len() && markers[qi].0 < line {
                qi += 1;
            }
            if has_marker_col && let Some(&(_, marker)) = markers.get(qi).filter(|(l, _)| *l == line) {
                row.marker = Some((marker.glyph(), on_row_bg(n(marker.theme_key()))));
            }
        }

        // The row's text: the whole line when not wrapping, its slice when wrapping (`from..to`
        // within the line, whose display column starts at `visual.col`).
        let layout = wrapping.then(|| view.wrap.layout(rope, revision, line, view.width, tab));
        let content: Cow<'_, str> = match &layout {
            Some(layout) => Cow::Borrowed(layout.text()),
            None => pos::line_cow(rope, line),
        };
        let bounds = whitespace_bounds(whitespace, &content);
        let mut from = visual.start;
        let to = if wrapping { visual.end } else { content.len() };
        let mut col = visual.col;
        if !wrapping && left > 0 {
            // Start at the grapheme at or before the scroll column rather than walking the
            // line from its start; a wide char or tab cut by the edge still starts left of it.
            from = pos::byte_at_col_in(&content, DisplayCol(left), tab);
            col = pos::col_before_in(&content, from, tab).0;
        }
        // Where the line ran past the right edge: the rest is only measured (`widest`).
        let mut cut = None;
        let mut run_end = 0;
        for (off, g) in content[from..to].grapheme_indices(true) {
            let off = from + off;
            let b = ByteIdx(start.0 + off);
            let (mut shown, w) = pos::display_grapheme(g, DisplayCol(col), tab);
            let selected = selected_at.at(b).is_some();
            if col + w <= left {
                col += w;
                continue;
            }
            if !wrapping && col >= left + view.width.min(text_cols) {
                cut = Some(off);
                break;
            }
            let mut style = row_style;
            if let Some(token) = tokens.at(b).map(|t| t.2) {
                style = style.patch(token);
            }
            if let Some(sem) = semantic_at(b) {
                style = style.patch(sem);
            }
            if brackets.at(b) {
                style = style.patch(bracket_match);
            }
            if let Some(squiggle) = squiggle_at(b) {
                style = style.patch(squiggle);
            }
            // Rendered whitespace: the glyph in the tab's first cell (columns unchanged), its
            // colour over the token's, under backgrounds; not at a drawn cursor (a secondary's
            // reversed cell would take the dim colour as its background; the terminal cursor
            // marks the primary only when focused).
            let secondary_here = heads.at(b) && b != primary;
            let cursor_here = secondary_here || (focused && b == primary);
            if whitespace != RenderWhitespace::None && shows_whitespace(whitespace, &content, off, g, bounds, selected)
            {
                shown = if g == "\t" {
                    format!("→{}", " ".repeat(w - 1)).into()
                } else {
                    "·".into()
                };
                if !cursor_here {
                    style = style.patch(whitespace_fg);
                }
            }
            if occurrence_walk.at(b).is_some() {
                style = style.patch(occurrence_highlight);
            }
            let found = in_match(b);
            if found.is_some() {
                style = style.patch(find_highlight);
            }
            if selected {
                style = style.patch(selection);
            }
            if found == Some(true) {
                style = style.patch(find_match);
            }
            if inactive_at(b) {
                style = theme.dim_neutral(style);
            }
            if g.starts_with(|c: char| c.is_control()) && g != "\t" {
                style = style.patch(control);
            }
            if secondary_here {
                style = style.patch(secondary_cursor);
            }
            if col < left {
                // A wide char cut by the left edge: show the visible part as blanks.
                let visible = col + w - left;
                push_cell(&mut row.runs, &mut run_end, 0, &" ".repeat(visible), visible, style);
            } else {
                push_cell(&mut row.runs, &mut run_end, col - left, &shown, w, style);
            }
            col += w;
        }
        if !wrapping {
            widest = widest.max(match cut {
                Some(off) => pos::col_after(&content[off..], DisplayCol(col), tab).0,
                None => col,
            });
        }
        if let Some((csub, ccol)) = cursor
            && line == cursor_line
            && sub == csub
            && ccol >= left
            && ccol < left + view.width
        {
            cursor_cell = Some((ccol - left, offset));
        }

        // The line's end lives on its last row: a selection running over the line break, a
        // secondary cursor there, a squiggle past an empty line, the merge labels and the
        // action row, then inline blame.
        if last {
            // A selection over the line break paints one cell past the line end.
            let end = ByteIdx(start.0 + content.len());
            let over_eol = line + 1 < total && selected_at.at(end).is_some();
            // A squiggle past the end only on an empty line (an empty range there).
            let squiggle = squiggle_at(end).filter(|_| content.is_empty());
            let secondary_eol = heads.at(end) && end != primary;
            if (over_eol || secondary_eol || squiggle.is_some()) && col >= left && col < left + view.width {
                let mut style = row_style;
                if let Some(squiggle) = squiggle {
                    style = style.patch(squiggle);
                }
                if over_eol {
                    style = style.patch(selection);
                }
                if secondary_eol {
                    style = style.patch(secondary_cursor);
                }
                row.runs.push(Run {
                    col: col - left,
                    text: " ".into(),
                    style,
                    kind: RunKind::Eol,
                });
            }

            // Merge conflict markers: the label after the line's text and, on the `<<<<<<<`
            // line, its action row. Buttons are dropped from the right (Compare first) when they
            // don't fit; each drawn one is recorded for hit-testing.
            while mki < marker_rows.len() && marker_rows[mki].line < line {
                mki += 1;
            }
            // A marker line's label and action row take precedence over inline blame, which would
            // otherwise overwrite them (Next Conflict leaves the cursor exactly here).
            let marker_here = marker_rows.get(mki).is_some_and(|m| m.line == line);
            if let Some(marker) = marker_rows.get(mki).filter(|m| m.line == line) {
                let edge = left + view.width;
                let mut x = col + blame::GAP;
                if x >= left && x < edge {
                    let avail = edge.saturating_sub(x);
                    if let Some(shown) = blame::fit(marker.label, avail) {
                        let cells = shown.chars().count();
                        row.runs.push(Run {
                            col: x - left,
                            text: shown,
                            style: row_style.patch(blame_style),
                            kind: RunKind::Label,
                        });
                        x += cells + blame::GAP;
                    }
                }
                if let Some(conflict) = marker.conflict
                    && x >= left
                {
                    // The buttons' widths and the one-cell gaps between them.
                    let width = |k: usize| {
                        MERGE_ACTIONS[..k]
                            .iter()
                            .map(|(label, _)| label.chars().count() + 1)
                            .sum::<usize>()
                            .saturating_sub(1)
                    };
                    let mut count = MERGE_ACTIONS.len();
                    while count > 0 && x + width(count) > edge {
                        count -= 1;
                    }
                    let style = row_style.patch(merge_button_style);
                    for (i, (label, button)) in MERGE_ACTIONS[..count].iter().enumerate() {
                        let cells = label.chars().count();
                        row.runs.push(Run {
                            col: x - left,
                            text: (*label).to_string(),
                            style,
                            kind: RunKind::Button,
                        });
                        merge_buttons.push(MergeButtonCell {
                            row: offset,
                            col: x - left,
                            cells,
                            button: *button,
                            conflict,
                        });
                        x += cells;
                        if i + 1 < count {
                            x += 1;
                        }
                    }
                }
            }

            // Inline blame: `GAP` cells after the line's end (`col`: its whole width, unless the
            // line reached the right edge), cut with "…" at the edge, nothing when too little
            // room is left or the label's start is scrolled off to the left.
            if line == cursor_line
                && !marker_here
                && let Some((label, id)) = &blame
                && col < left + view.width
            {
                let start = col + blame::GAP;
                let keep = if id.is_some() { blame::HASH_LEN } else { 0 };
                if start >= left
                    && let Some(shown) = blame::fit_keeping(label, keep, (left + view.width).saturating_sub(start))
                {
                    let x = start - left;
                    let text_style = row_style.patch(blame_style);
                    if let Some(id) = id {
                        // The hash's cells (less a cut's "…"): dimmer, and a click opens the commit.
                        let cells = shown.chars().take(keep).filter(|&c| c != '…').count();
                        let cells = cells.min(text_cols.saturating_sub(x));
                        let at = shown.char_indices().nth(cells).map_or(shown.len(), |(i, _)| i);
                        let (hash, tail) = shown.split_at(at);
                        row.runs.push(Run {
                            col: x,
                            text: hash.to_string(),
                            style: row_style.patch(hash_style),
                            kind: RunKind::BlameHash,
                        });
                        blame_hash = Some(BlameHashCell {
                            row: offset,
                            col: x,
                            cells,
                            id: id.to_string(),
                        });
                        if !tail.is_empty() {
                            row.runs.push(Run {
                                col: x + cells,
                                text: tail.to_string(),
                                style: text_style,
                                kind: RunKind::Blame,
                            });
                        }
                    } else {
                        row.runs.push(Run {
                            col: x,
                            text: shown,
                            style: text_style,
                            kind: RunKind::Blame,
                        });
                    }
                }
            }
        }
        out_rows.push(row);
    }

    // Rulers: a thin line in each visible ruler column, only in cells that show no text (behind
    // the text); a cell with a modifier (a secondary cursor) keeps its look.
    let rulers: Vec<usize> = s
        .rulers
        .as_deref()
        .unwrap_or_default()
        .iter()
        .filter(|&&c| c >= left && c < left + view.width)
        .map(|c| c - left)
        .collect();

    if !wrapping {
        view.scroll_width.measure(widest);
    }

    let sticky = sticky_rows(
        buf,
        &StickyGeom {
            lines: &sticky_lines,
            digits,
            tab,
            left,
            width: view.width.min(text_cols),
        },
        theme,
    );

    EditorRows {
        gutter_cols: gutter_w,
        digits,
        text_cols,
        base,
        rows: out_rows,
        top_frac: view.top_frac(),
        target_rows: view.target_rows(),
        target_by_pointer: view.target_by_pointer(),
        scroll_key: {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (revision, text_cols, height, wrapping).hash(&mut h);
            h.finish()
        },
        rulers,
        ruler_style: n("editorRuler.foreground"),
        cursor: cursor_cell.filter(|&(_, row)| row >= sticky.len()),
        sticky,
        widest,
        merge_buttons,
        blame_hash,
    }
}

/// Where sticky scroll's lines are drawn.
struct StickyGeom<'a> {
    lines: &'a [usize],
    digits: usize,
    tab: usize,
    /// The first column shown (sideways scrolling) and how many.
    left: usize,
    width: usize,
}

/// Sticky scroll's rows: each pinned line as the editor draws it (line number, syntax colours; no
/// selections or squiggles), on the `editorStickyScroll.background`, the last one on a band
/// (`editorStickyScroll.border`). Only a scope's first row of a wrapped line is pinned: the line
/// is cut at the text width.
fn sticky_rows(buf: &mut Buffer, g: &StickyGeom, theme: &Theme) -> Vec<Row> {
    let n = |key: &str| theme.neutral(key);
    let token_styles = theme.token_neutral();
    let mut out = Vec::with_capacity(g.lines.len());
    for (i, &line) in g.lines.iter().enumerate() {
        let mut row_style = n("editor").patch(n("editorStickyScroll.background"));
        if i + 1 == g.lines.len() {
            row_style = row_style.patch(n("editorStickyScroll.border"));
        }
        let rope = &buf.rope;
        if line >= pos::line_count(rope) {
            break;
        }
        let start = pos::line_start(rope, line);
        let content = pos::line_cow(rope, line).into_owned();
        let spans: Vec<(ByteIdx, ByteIdx, Style)> = buf
            .syntax
            .spans(&buf.rope, line..line + 1)
            .iter()
            .map(|s| (s.start, s.end, token_styles[s.highlight.index()]))
            .collect();
        let mut tokens = SortedWalk::new(&spans, |s| s.0, |s| s.1);
        let gutter = n("gutter");
        let number_style = match row_style.bg {
            Some(bg) => gutter.bg(bg),
            None => gutter,
        };
        let mut row = Row {
            line,
            sub: 0,
            wrap_rows: 1,
            style: row_style,
            number: Some((format!(" {:>digits$} ", line + 1, digits = g.digits), number_style)),
            marker: None,
            runs: Vec::new(),
        };
        let (mut col, mut run_end) = (0, 0);
        for (off, grapheme) in content.grapheme_indices(true) {
            let (shown, w) = pos::display_grapheme(grapheme, DisplayCol(col), g.tab);
            if col + w <= g.left {
                col += w;
                continue;
            }
            if col >= g.left + g.width {
                break;
            }
            let mut style = row_style;
            if let Some(token) = tokens.at(ByteIdx(start.0 + off)).map(|t| t.2) {
                style = style.patch(token);
            }
            if col < g.left {
                let visible = col + w - g.left;
                push_cell(&mut row.runs, &mut run_end, 0, &" ".repeat(visible), visible, style);
            } else {
                push_cell(&mut row.runs, &mut run_end, col - g.left, &shown, w, style);
            }
            col += w;
        }
        out.push(row);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// How many selections the last layout on this thread walked (the visible ones).
        pub(super) static LAST_VISIBLE_SELECTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// `line` with each whitespace char `mode` shows replaced by `·` / `→`; `selected` is a byte
    /// range in a selection.
    fn shown(mode: RenderWhitespace, line: &str, selected: std::ops::Range<usize>) -> String {
        let bounds = whitespace_bounds(mode, line);
        line.grapheme_indices(true)
            .map(
                |(off, g)| match shows_whitespace(mode, line, off, g, bounds, selected.contains(&off)) {
                    true if g == "\t" => "→",
                    true => "·",
                    false => g,
                },
            )
            .collect()
    }

    /// The rows a wrapped line and the next lines take; the first row only when `top_row` says
    /// so; whole lines when not wrapping.
    #[test]
    fn visual_rows_walk_wrapped_lines_and_their_top_row() {
        let rope = ropey::Rope::from_str("  abcd efgh ijkl mnop qrst\nnext\n\nlast\n");
        let total = pos::line_count(&rope);
        let mut view = View::new();
        (view.width, view.height) = (25, 4);
        let rows = visual_rows(&rope, &mut view, 0, true, total, 4);
        let got: Vec<(usize, usize, usize, usize, usize)> =
            rows.iter().map(|r| (r.line, r.sub, r.start, r.end, r.col)).collect();
        assert_eq!(
            got,
            vec![(0, 0, 0, 22, 0), (0, 1, 22, 26, 2), (1, 0, 0, 4, 0), (2, 0, 0, 0, 0)],
            "the long line's two rows (indented), then the next lines"
        );

        // Starting on a continuation row skips the line's first one.
        view.set_top(&rope, 0, 1);
        let rows = visual_rows(&rope, &mut view, 0, true, total, 4);
        assert_eq!(
            rows[0],
            VisualRow {
                line: 0,
                sub: 1,
                rows: 2,
                start: 22,
                end: 26,
                col: 2
            }
        );
        assert_eq!((rows[1].line, rows[1].sub), (1, 0));

        // Not wrapping: one row a line from `top_line`, the sub-row ignored.
        let rows = visual_rows(&rope, &mut view, 0, false, total, 4);
        let got: Vec<(usize, usize)> = rows.iter().map(|r| (r.line, r.sub)).collect();
        assert_eq!(got, vec![(0, 0), (1, 0), (2, 0), (3, 0)]);
    }

    use crate::selection::{Selection, Selections};

    /// The rows of `text` in a 40 x 6 area, the primary cursor at `at`.
    fn layout_of(text: &str, view: &mut View, wrapping: bool, cols: usize) -> EditorRows {
        let mut buf = Buffer::from_str(text);
        let theme = Theme::dark_plus(true);
        let overlay = Overlay {
            focused: true,
            find: None,
            whitespace: RenderWhitespace::None,
            blame: false,
            wrapping,
            sticky: None,
        };
        editor_rows(&mut buf, view, &theme, &Settings::default(), overlay, cols, 6)
    }

    fn row_text(row: &Row) -> String {
        row.runs.iter().map(|r| r.text.as_str()).collect()
    }

    /// Plain text is one run a row, with its gutter number and the cursor cell.
    #[test]
    fn rows_hold_numbers_runs_and_the_cursor() {
        let mut view = View::new();
        view.selections = Selections::single(Selection::cursor(ByteIdx(8)));
        let l = layout_of("hello\nworld\n", &mut view, false, 40);
        assert_eq!((l.gutter_cols, l.digits, l.text_cols), (5, 3, 35));
        assert_eq!(l.rows.len(), 3, "two lines and the empty one after the last break");
        assert_eq!(l.rows[0].number.as_ref().unwrap().0, "   1 ");
        assert_eq!(row_text(&l.rows[0]), "hello");
        assert_eq!(l.rows[0].runs.len(), 1, "equal styles merge");
        assert_eq!(l.rows[0].runs[0].col, 0);
        assert_eq!(l.cursor, Some((2, 1)), "byte 8 is column 2 of the second line");
        assert!(
            l.rows[1].style.bg.is_some() && l.rows[0].style != l.rows[1].style,
            "the cursor line is highlighted"
        );
        assert_eq!(l.widest, 5);
    }

    /// A selection over a line break paints one more cell; a secondary cursor is its own run.
    #[test]
    fn selections_and_secondary_cursors_split_runs() {
        let theme = Theme::dark_plus(true);
        let mut view = View::new();
        view.selections = Selections::new(
            vec![
                Selection::new(ByteIdx(1), ByteIdx(3)),
                Selection::new(ByteIdx(4), ByteIdx(7)),
                Selection::cursor(ByteIdx(9)),
            ],
            2,
        );
        let l = layout_of("abcde\nfghij\n", &mut view, false, 40);
        let selection = theme.neutral("editor.selection");
        let first = &l.rows[0];
        let texts: Vec<&str> = first.runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(
            texts,
            ["a", "bc", "d", "e", " "],
            "split at the selection's edges, the eol cell last"
        );
        assert_eq!(first.runs[1].style.bg, selection.bg);
        assert_eq!(first.runs[3].kind, RunKind::Text);
        let eol = l.rows[0].runs.last().unwrap();
        assert_eq!(
            (eol.kind, eol.col),
            (RunKind::Eol, 5),
            "the selection runs over the break"
        );
        assert_eq!(eol.style.bg, selection.bg);
        // The primary (last) cursor is the terminal's / the frontend's own; the others are marked.
        assert_eq!(l.cursor, Some((3, 1)));
        let secondary = theme.neutral("editor.cursor.secondaryUnderline");
        assert!(
            first.runs[2].style.mods.contains(secondary.mods),
            "the head of a secondary selection is marked"
        );
        assert!(!first.runs[3].style.mods.contains(secondary.mods));
    }

    /// Sticky scroll's lines become rows of their own (number, text, the band under the last),
    /// asked once with the fitted top line and the cap, and cover the cursor row.
    #[test]
    fn sticky_lines_become_rows_and_hide_the_cursor_under_them() {
        use std::cell::RefCell;
        let calls = RefCell::new(Vec::new());
        let pin = |_: &Buffer, top: usize, max: usize| {
            calls.borrow_mut().push((top, max));
            vec![0, 1]
        };
        let mut buf = Buffer::from_str("fn a() {\n    fn b() {\n        x\n        y\n    }\n}\n");
        let theme = Theme::dark_plus(true);
        let mut view = View::new();
        view.set_top_line(&buf.rope, 2);
        view.reveal_cursor = false;
        view.selections = Selections::single(Selection::cursor(pos::line_start(&buf.rope, 2)));
        let overlay = Overlay {
            focused: true,
            find: None,
            whitespace: RenderWhitespace::None,
            blame: false,
            wrapping: false,
            sticky: Some(&pin),
        };
        let l = editor_rows(&mut buf, &mut view, &theme, &Settings::default(), overlay, 40, 6);
        assert_eq!(*calls.borrow(), [(2, 3)], "the top line, half of 6 rows");
        assert_eq!(l.sticky.len(), 2);
        assert_eq!(row_text(&l.sticky[0]), "fn a() {");
        assert_eq!(row_text(&l.sticky[1]), "    fn b() {");
        assert_eq!(l.sticky[1].number.as_ref().unwrap().0, "   2 ");
        assert_ne!(l.sticky[0].style.bg, l.sticky[1].style.bg, "a band under the last");
        assert_eq!(l.rows[0].line, 2, "the text rows are untouched");
        assert_eq!(l.cursor, None, "the cursor on the first row is under the stack");
    }

    /// Wrapped lines take several rows; a continuation row has no number and starts at its column.
    /// A reveal scrolls up until the cursor is clear of the pinned lines (asked again for each
    /// new top); without a reveal the view stays.
    #[test]
    fn a_reveal_scrolls_the_cursor_clear_of_the_pinned_lines() {
        // Every line above the top is pinned, two at most here (the cap is the 6 rows' half: 3).
        let pin = |_: &Buffer, top: usize, max: usize| (top.saturating_sub(2)..top).take(max).collect();
        let text: String = (0..40).map(|i| format!("line {i}\n")).collect();
        for (reveal, top) in [(true, 8), (false, 10)] {
            let mut buf = Buffer::from_str(&text);
            let theme = Theme::dark_plus(true);
            let mut view = View::new();
            view.set_top_line(&buf.rope, 10);
            view.reveal_cursor = reveal;
            view.selections = Selections::single(Selection::cursor(pos::line_start(&buf.rope, 10)));
            let overlay = Overlay {
                focused: true,
                find: None,
                whitespace: RenderWhitespace::None,
                blame: false,
                wrapping: false,
                sticky: Some(&pin),
            };
            let l = editor_rows(&mut buf, &mut view, &theme, &Settings::default(), overlay, 40, 6);
            assert_eq!(view.top_line(), top, "reveal {reveal}");
            assert_eq!(l.sticky.len(), 2);
            assert_eq!(l.cursor.is_some(), reveal, "reveal {reveal}: the cursor row shows");
        }
    }

    #[test]
    fn wrapped_lines_give_continuation_rows() {
        let mut view = View::new();
        let l = layout_of("aaaa bbbb cccc dddd\nnext\n", &mut view, true, 5 + 10);
        let lines: Vec<(usize, usize, bool)> = l.rows.iter().map(|r| (r.line, r.sub, r.number.is_some())).collect();
        assert_eq!(lines[0], (0, 0, true));
        assert_eq!(lines[1], (0, 1, false));
        assert!(l.rows[0].wrap_rows >= 2);
        assert_eq!(l.widest, 0, "wrapping measures no width");
        let joined: String = l.rows.iter().filter(|r| r.line == 0).map(row_text).collect();
        assert_eq!(joined.replace(' ', ""), "aaaabbbbccccdddd");
    }

    /// Scrolled sideways, the runs start at column 0 of the text area.
    #[test]
    fn horizontal_scroll_cuts_the_left() {
        let mut view = View::new();
        layout_of("0123456789\n", &mut view, false, 5 + 4);
        view.left_col = 3;
        let l = layout_of("0123456789\n", &mut view, false, 5 + 4);
        assert_eq!(l.rows[0].runs[0].col, 0);
        assert_eq!(row_text(&l.rows[0]), "3456");
        assert_eq!(l.widest, 10);
    }

    /// 60k selections: only the ones on screen show up, in a handful of runs.
    #[test]
    fn many_selections_lay_out_only_the_screen() {
        let n = 60_000;
        let text = "word\n".repeat(n);
        let sels: Vec<Selection> = (0..n)
            .map(|i| Selection::new(ByteIdx(i * 5), ByteIdx(i * 5 + 2)))
            .collect();
        let mut view = View::new();
        view.selections = Selections::new(sels, 0);
        let l = layout_of(&text, &mut view, false, 40);
        assert_eq!(l.rows.len(), 6);
        let runs: usize = l.rows.iter().map(|r| r.runs.len()).sum();
        assert!(runs <= 6 * 3, "{runs} runs for 6 rows");
        // The layout walked the selections on screen only (the output alone can't show it).
        let walked = LAST_VISIBLE_SELECTIONS.get();
        assert!(walked <= 8, "{walked} selections walked for 6 rows");
        for row in &l.rows {
            assert_eq!(row.runs[0].text, "wo", "each row's selection is its own run");
        }
    }

    #[test]
    fn each_mode_picks_its_whitespace() {
        use RenderWhitespace::*;
        let line = "  a b  c\td  ";
        assert_eq!(shown(None, line, 0..99), line);
        assert_eq!(shown(All, line, 0..0), "··a·b··c→d··");
        assert_eq!(
            shown(Boundary, line, 0..0),
            "··a b··c→d··",
            "single spaces between words stay"
        );
        assert_eq!(shown(Trailing, line, 0..99), "  a b  c\td··");
        assert_eq!(shown(Selection, line, 1..5), " ·a·b  c\td  ");
        assert_eq!(shown(Selection, line, 0..0), line);
        // A blank line is all trailing; a space next to a tab is a boundary.
        assert_eq!(shown(Trailing, " \t ", 0..0), "·→·");
        assert_eq!(shown(Boundary, "a \tb c", 0..0), "a·→b c");
        assert_eq!(shown(Boundary, "a b", 0..0), "a b");
        // A single leading or trailing space is a boundary.
        assert_eq!(shown(Boundary, " a b ", 0..0), "·a b·");
        assert_eq!(shown(Boundary, "\ta b", 0..0), "→a b");
        // Only U+0020 and tab: a no-break space is left alone.
        assert_eq!(shown(All, "a\u{a0}b ", 0..0), "a\u{a0}b·");
    }
}
