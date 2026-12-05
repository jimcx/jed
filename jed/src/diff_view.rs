//! The diff view's model: two texts of one file compared line by line in an editor tab (no
//! drawing: `ui::diff`; no app state: `app/diff_view.rs` opens, loads and stages).
//!
//! A [`DiffTab`] compares a [`Pair`] of [`Text`]s of one file: the working tree against the
//! index (unstaged changes), the index against HEAD (staged ones), the file on disk against
//! the open buffer (the changed-on-disk banner's Show Diff), or a history entry / a commit's
//! blob against the buffer. A "live" side (the working tree, the buffer) is the open buffer's
//! text when the file is open, so unsaved edits show (VS Code), else the file on disk. Both
//! sides are read only. A merge conflict's two blocks (`Pair::conflict()`, Compare Current
//! Conflict) are the tab's own `conflict` bytes, in memory: neither git nor the file is read.
//!
//! Loading ([`load`], blocking) reads both texts, diffs them with `git::diff` (context 0: one
//! hunk per change) and aligns them into rows ([`align`]): unchanged lines side by side, a
//! change's old lines beside its new ones (the extra lines of the longer side against filler),
//! or, in the one-column (inline) layout, a change's old lines above its new ones. Both layouts
//! are built once per load, so drawing and scrolling only index into them. Each side's syntax
//! colours are computed in the load too ([`Doc::highlight`]: the side's whole text parsed, so a
//! comment or string over several lines colours every one of them); a reload keeps a side's
//! colours when its text is unchanged or only words were typed ([`Doc::highlight_from`]), and an
//! edit within one line shows before its reload ([`Lines::patch`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use git2::Oid;
use ropey::Rope;

use crate::buffer::BufferId;
use crate::buffer::pos::ByteIdx;
use crate::git::Repo;
use crate::git::diff::{self, Hunk};
use crate::git::stage::{self, FileDiff, Side};
use crate::history::{self, Snapshot};
use crate::quick_diff::Want;
use crate::scrollbar::ListScroll;
use crate::syntax::{self, Language, Span};
use crate::workspace_search::FileReplace;

/// How long after an edit of a live side's buffer the diff is taken again (the gutter's delay).
pub const DELAY: Duration = crate::quick_diff::DELAY;

/// A diff tab narrower than this shows one column (inline) instead of two.
pub const SIDE_BY_SIDE_MIN: u16 = 90;

/// One side of a diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Text {
    /// The file in HEAD's tree (empty when not in it).
    Head,
    /// The file in the index (empty when not in it).
    Index,
    /// The open buffer's text, else the file on disk.
    WorkTree,
    /// The file on disk, even when it's open.
    Disk,
    /// The open buffer's text; the file on disk while it isn't open (File History's Compare of
    /// a file not open: the diff reads the buffer once the file opens).
    Buffer,
    /// An entry of the file's history (`.jed/history/`).
    History(Snapshot),
    /// The file's blob in a commit's tree (a commit tab's stat row: the parent's text against
    /// the commit's). Empty when the commit doesn't have the path.
    Commit(Oid),
    /// The empty tree: the left side of a root commit's diff (it has no parent to compare
    /// against; git compares it with the empty tree).
    Empty,
    /// The open buffer's text (else the file on disk) with the Search view's replace applied:
    /// every match not dismissed replaced (`DiffTab::replace`, a `FileReplace`). The replace
    /// preview's right side; never in sessions.
    Replaced,
    /// A merge conflict's current block (Compare Current Conflict), read from the diff tab's
    /// `conflict` bytes; never in sessions.
    ConflictCurrent,
    /// The same conflict's incoming block.
    ConflictIncoming,
    /// A review thread's code (its thread tab), both sides: the tab's own bytes (the first of
    /// `conflict`'s two); never in sessions.
    ThreadCode,
    /// The left / right side of a compare tab (`Compare`): a file or an open buffer, read from
    /// the tab's `compare` sources (`Job::compare`); never in sessions.
    CompareLeft,
    CompareRight,
}

impl Text {
    pub fn title(self) -> String {
        match self {
            Text::Head => "HEAD".into(),
            Text::Index => "Index".into(),
            Text::WorkTree => "Working Tree".into(),
            Text::Disk => "On Disk".into(),
            Text::Buffer => "Yours".into(),
            Text::History(s) => format!("History: {}", history::ago(s.time, history::now_ms())),
            Text::Commit(id) => short_commit(id),
            Text::Empty => "Empty Tree".into(),
            Text::Replaced => "Replace Preview".into(),
            Text::ConflictCurrent => "Current".into(),
            Text::ConflictIncoming => "Incoming".into(),
            Text::ThreadCode => "Thread".into(),
            Text::CompareLeft => "Left".into(),
            Text::CompareRight => "Right".into(),
        }
    }

    /// Read from the open buffer when there is one.
    pub fn live(self) -> bool {
        matches!(
            self,
            Text::WorkTree | Text::Buffer | Text::Replaced | Text::CompareLeft | Text::CompareRight
        )
    }

    fn git(self) -> bool {
        matches!(self, Text::Head | Text::Index | Text::Commit(_) | Text::Empty)
    }
}

/// A commit id's short form (7 hex digits, as the tab titles show it).
pub(crate) fn short_commit(id: Oid) -> String {
    let id = id.to_string();
    id[..7.min(id.len())].to_string()
}

/// The two texts a diff tab compares: `left` (old) and `right` (new).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pair {
    pub left: Text,
    pub right: Text,
}

impl Pair {
    /// Unstaged changes: the working tree against the index.
    pub const UNSTAGED: Pair = Pair {
        left: Text::Index,
        right: Text::WorkTree,
    };
    /// Staged changes: the index against HEAD.
    pub const STAGED: Pair = Pair {
        left: Text::Head,
        right: Text::Index,
    };
    /// The changed-on-disk banner's Show Diff: the file on disk against the buffer.
    pub const SAVED: Pair = Pair {
        left: Text::Disk,
        right: Text::Buffer,
    };

    /// The Search view's replace preview: the file as it is against it with the replace done.
    pub const REPLACE: Pair = Pair {
        left: Text::Buffer,
        right: Text::Replaced,
    };

    /// A merge conflict's two sides (Compare Current Conflict): both read from the diff tab's
    /// `conflict` bytes, never git or the disk; no staging.
    pub fn conflict() -> Pair {
        Pair {
            left: Text::ConflictCurrent,
            right: Text::ConflictIncoming,
        }
    }

    /// A review thread's tab: its code on both sides (so every row is context), read from the
    /// tab's own bytes; no staging.
    pub const THREAD: Pair = Pair {
        left: Text::ThreadCode,
        right: Text::ThreadCode,
    };

    /// Whether this is the `THREAD` pair.
    pub fn is_thread(self) -> bool {
        self == Pair::THREAD
    }

    /// A code review's file: the merge base's text against the work tree's (always inline, see
    /// `is_review`).
    pub fn review(base: Oid) -> Pair {
        Pair {
            left: Text::Commit(base),
            right: Text::WorkTree,
        }
    }

    /// Whether this is a `Pair::review`.
    pub fn is_review(self) -> bool {
        matches!(
            self,
            Pair {
                left: Text::Commit(_),
                right: Text::WorkTree
            }
        )
    }

    /// Two arbitrary texts (`DiffTab::compare`); no staging.
    pub const COMPARE: Pair = Pair {
        left: Text::CompareLeft,
        right: Text::CompareRight,
    };

    /// File History's Compare: an entry against the buffer.
    pub fn history(snapshot: Snapshot) -> Pair {
        Pair {
            left: Text::History(snapshot),
            right: Text::Buffer,
        }
    }

    /// A commit's change to a file (a commit tab's stat row): the parent's blob against the
    /// commit's (`parent` `None` for a root commit: the empty tree against the commit's blob).
    pub fn commit(commit: Oid, parent: Option<Oid>) -> Pair {
        Pair {
            left: parent.map_or(Text::Empty, Text::Commit),
            right: Text::Commit(commit),
        }
    }

    /// The history entry compared, if any.
    pub fn snapshot(self) -> Option<Snapshot> {
        match self.left {
            Text::History(s) => Some(s),
            _ => None,
        }
    }

    pub fn git(side: Side) -> Pair {
        match side {
            Side::Unstaged => Pair::UNSTAGED,
            Side::Staged => Pair::STAGED,
        }
    }

    /// What this view stages: its hunks (`Unstaged`: Stage) or unstages them (`Staged`).
    pub fn staging(self) -> Option<Side> {
        match self {
            Pair::UNSTAGED => Some(Side::Unstaged),
            Pair::STAGED => Some(Side::Staged),
            _ => None,
        }
    }

    /// Reads git's texts: needs a repository.
    pub fn needs_repo(self) -> bool {
        self.left.git() || self.right.git()
    }

    /// The tab's title for the file `name` (VS Code's: `name (Working Tree)`, `name (Index)`;
    /// a commit's change: `name (abc1234)`).
    pub fn tab_title(self, name: &str) -> String {
        match self {
            Pair::UNSTAGED | Pair::STAGED => format!("{name} ({})", self.right.title()),
            Pair {
                right: Text::Commit(id),
                ..
            } => format!("{name} ({})", short_commit(id)),
            Pair {
                left: Text::History(_),
                right: Text::Buffer,
            } => format!("{name} ({})", self.left.title()),
            // VS Code's "a.rs ↔ a.rs (Replace Preview)".
            Pair::REPLACE => format!("{name} ↔ {name} ({})", self.right.title()),
            _ => format!("{name} ({} ↔ {})", self.left.title(), self.right.title()),
        }
    }

    /// The header's titles of the left and right sides.
    pub fn titles(self) -> (String, String) {
        match self {
            Pair::REPLACE => ("Current".into(), self.right.title()),
            _ => (self.left.title(), self.right.title()),
        }
    }

    /// The side read from the open buffer, if any.
    fn live(self) -> bool {
        self.left.live() || self.right.live()
    }
}

/// What one side of a compare tab names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A file (absolute): the open buffer's text when it is open, else the file on disk.
    File(PathBuf),
    /// An open buffer's text, saved or not (the only way to name an untitled buffer). Once the
    /// buffer closes the side keeps its last text.
    Open(BufferId),
}

/// One side of a compare tab.
#[derive(Debug, Clone)]
pub struct CompareSide {
    pub source: Source,
    /// The side's name for the title (the buffer's, else the file's name); `sync_sides` keeps it.
    pub name: String,
    /// The side's buffer has unsaved changes.
    pub dirty: bool,
    /// The buffer's text and BOM as last seen: an `Open` side whose buffer closed reads it.
    last: Option<(Rope, bool)>,
}

impl CompareSide {
    pub fn new(source: Source) -> CompareSide {
        let name = match &source {
            Source::File(p) => p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Source::Open(_) => String::new(),
        };
        CompareSide {
            source,
            name,
            dirty: false,
            last: None,
        }
    }

    /// The side's name with the dirty mark.
    pub fn title(&self) -> String {
        if self.dirty {
            format!("{} ●", self.name)
        } else {
            self.name.clone()
        }
    }
}

/// How a compare side is read by `load`.
pub enum CompareRead {
    /// An open (or closed: its last) buffer's text and BOM.
    Live(Rope, bool),
    /// A file not open (absolute).
    Disk(PathBuf),
}

/// A compare tab's two sides.
#[derive(Debug, Clone)]
pub struct Compare {
    pub sides: [CompareSide; 2],
}

/// One side's text as lines (a UTF-8 BOM dropped, invalid UTF-8 replaced): git's lines, each
/// ending after a `\n` (shown without it, or without `\r\n`); a last line without one is a line
/// too, and an empty text has none.
#[derive(Debug, Default, Clone)]
pub struct Lines {
    text: String,
    starts: Vec<usize>,
    /// Syntax colours over `text` (byte ranges of it: line breaks counted), sorted; empty when
    /// not highlighted (plain text, too large, binary).
    spans: Vec<Span>,
    /// How `spans` came about: the next load keeps them unless `Colours::Stale`.
    colours: Colours,
    /// Lines changed by `patch` since the load (an unchanged row with one draws as changed).
    edited: Vec<usize>,
}

/// Whether a side's syntax colours are the parse's.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Colours {
    /// From the parse of this text.
    #[default]
    Exact,
    /// Word characters typed or deleted since (`Lines::patch`), coloured as the token at the
    /// caret: kept by the next loads until a break character is typed.
    Guessed,
    /// Other edits since: the next load parses again.
    Stale,
}

/// A character that may continue a token (typing it keeps the guessed colours).
fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Lines {
    pub fn new(bytes: &[u8]) -> Lines {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let text = String::from_utf8_lossy(bytes).into_owned();
        let mut starts = Vec::new();
        if !text.is_empty() {
            starts.push(0);
            starts.extend(text.match_indices('\n').map(|(i, _)| i + 1).filter(|&i| i < text.len()));
        }
        Lines {
            text,
            starts,
            ..Default::default()
        }
    }

    /// Blocking: colours the whole text in `language` (one parse, so a comment or string over
    /// several lines colours each of them), unless it's over `max_bytes` (0: never). `prev`: the
    /// side as last shown, coloured in the same language; its colours are taken when its text is
    /// this one and they aren't stale (an unchanged side, or only words typed: no parse).
    fn highlight(&mut self, language: Language, max_bytes: usize, prev: Option<&Lines>) {
        if max_bytes == 0 || self.text.len() > max_bytes {
            return;
        }
        if let Some(p) = prev
            && p.colours != Colours::Stale
            && p.text == self.text
        {
            self.spans = p.spans.clone();
            self.colours = p.colours;
            return;
        }
        self.spans = syntax::highlight_text(language, &self.text);
    }

    /// Line `i` becomes `new` (no line break in it) in place, until the next load: an edit shown
    /// before the diff is taken again. The changed part's colour is guessed: the token at the
    /// caret's (one containing it, else a word's that it continues). Typing or deleting only word
    /// characters keeps the guess (`Colours::Guessed`); anything else makes the colours stale.
    /// False (nothing changed) past the end or with a line break in `new`.
    pub fn patch(&mut self, i: usize, new: &str) -> bool {
        if i >= self.len() || new.contains(['\n', '\r']) {
            return false;
        }
        let old = self.line(i);
        if old == new {
            return true;
        }
        let (o, n) = changed_parts(old, new);
        let base = self.start(i);
        let (a, b) = (base + o.start, base + o.end);
        let ins = &new[n];
        let removed = &self.text[a..b];
        let words = ins.chars().all(word_char) && removed.chars().all(word_char);
        let delta = ins.len() as isize - (b - a) as isize;
        let shift = |x: usize| (x as isize + delta) as usize;
        // The span the inserted text takes: one around the change, else (a word typed) the
        // word's before or after it.
        let before = self.text[..a].chars().next_back().is_some_and(word_char);
        let after = self.text[b..].chars().next().is_some_and(word_char);
        let inherit = (!ins.is_empty())
            .then(|| {
                let at = self.spans.partition_point(|s| s.end.0 < a);
                let near = &self.spans[at..];
                let inside = near.iter().take(2).position(|s| s.start.0 < a && s.end.0 > a);
                let word = || {
                    let ins_word = ins.chars().all(word_char);
                    let end = near.iter().take(2).position(|s| s.end.0 == a && before);
                    let start = || near.iter().take(2).position(|s| s.start.0 == b && after);
                    end.or_else(start).filter(|_| ins_word)
                };
                inside.or_else(word).map(|k| at + k)
            })
            .flatten();
        let spans = std::mem::take(&mut self.spans);
        self.spans = (spans.into_iter().enumerate())
            .filter_map(|(k, mut s)| {
                let (st, en) = (s.start.0, s.end.0);
                let mut st = if st < a {
                    st
                } else if st >= b {
                    shift(st)
                } else {
                    a + ins.len()
                };
                let mut en = if en <= a {
                    en
                } else if en >= b {
                    shift(en)
                } else {
                    a
                };
                if inherit == Some(k) {
                    st = st.min(a);
                    en = en.max(a + ins.len());
                }
                (s.start, s.end) = (ByteIdx(st), ByteIdx(en));
                (st < en).then_some(s)
            })
            .collect();
        self.text.replace_range(a..b, ins);
        for s in &mut self.starts[i + 1..] {
            *s = shift(*s);
        }
        self.colours = match self.colours {
            Colours::Stale => Colours::Stale,
            _ if words => Colours::Guessed,
            _ => Colours::Stale,
        };
        if !self.edited.contains(&i) {
            self.edited.push(i);
        }
        true
    }

    /// How the syntax colours came about.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn colours(&self) -> Colours {
        self.colours
    }

    /// Line `i` was changed by `patch` since the load.
    pub fn edited(&self, i: usize) -> bool {
        self.edited.contains(&i)
    }

    /// Where line `i` starts in the text (its length past the end): spans' coordinates.
    pub fn start(&self, i: usize) -> usize {
        self.starts.get(i).copied().unwrap_or(self.text.len())
    }

    /// The syntax colours (empty: plain).
    pub fn spans(&self) -> &[Span] {
        &self.spans
    }

    /// The first span ending after line `i`'s start (a binary search: where a walk over the
    /// visible lines starts).
    pub fn first_span(&self, i: usize) -> usize {
        let start = self.start(i);
        self.spans.partition_point(|s| s.end.0 <= start)
    }

    pub fn len(&self) -> usize {
        self.starts.len()
    }

    /// Line `i`'s text without its line break ("" past the end).
    pub fn line(&self, i: usize) -> &str {
        let Some(&start) = self.starts.get(i) else { return "" };
        let end = self.starts.get(i + 1).copied().unwrap_or(self.text.len());
        let l = &self.text[start..end];
        let l = l.strip_suffix('\n').unwrap_or(l);
        l.strip_suffix('\r').unwrap_or(l)
    }
}

/// One row of the view: a line of either side or both, and the hunk it belongs to (`None`:
/// unchanged).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub left: Option<usize>,
    pub right: Option<usize>,
    pub hunk: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Same,
    /// A left line only (the right side is filler, or the row is the inline layout's `-`).
    Removed,
    /// A right line only.
    Added,
    /// A changed line beside the line it became.
    Changed,
}

impl Row {
    pub fn kind(&self) -> Kind {
        match (self.left, self.right, self.hunk) {
            (Some(_), Some(_), None) => Kind::Same,
            (Some(_), Some(_), Some(_)) => Kind::Changed,
            (Some(_), None, _) => Kind::Removed,
            _ => Kind::Added,
        }
    }

    /// The row's line on the right side, else on the left (where the cursor is).
    fn line(&self) -> (bool, usize) {
        match (self.right, self.left) {
            (Some(r), _) => (true, r),
            (None, Some(l)) => (false, l),
            _ => (true, 0),
        }
    }
}

/// The rows of one layout, and each hunk's first row.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Aligned {
    pub rows: Vec<Row>,
    pub starts: Vec<usize>,
}

impl Aligned {
    /// The hunk whose first row is the next after `row` (`forward`) or the last before it,
    /// wrapping around; `None` without hunks.
    pub fn step(&self, row: usize, forward: bool) -> Option<usize> {
        let s = &self.starts;
        if forward {
            s.iter().position(|&r| r > row).or((!s.is_empty()).then_some(0))
        } else {
            s.iter().rposition(|&r| r < row).or(s.len().checked_sub(1))
        }
    }

    /// The row showing line `line` of the right side (`right`) or the left, else the nearest
    /// row before where it would be.
    pub(crate) fn row_of(&self, right: bool, line: usize) -> usize {
        let side = |r: &Row| if right { r.right } else { r.left };
        // Rows are in increasing line order on both sides; filler rows have no line.
        let mut best = 0;
        for (i, r) in self.rows.iter().enumerate() {
            match side(r) {
                Some(l) if l == line => return i,
                Some(l) if l > line => break,
                Some(_) => best = i,
                None => {}
            }
        }
        best
    }
}

/// The rows of a diff whose (context 0) `hunks` turn `left_len` lines into `right_len`: one
/// column (`inline`: a change's old lines, then its new ones) or two (side by side).
pub fn align(hunks: &[Hunk], left_len: usize, right_len: usize, inline: bool) -> Aligned {
    let mut out = Aligned {
        rows: Vec::with_capacity(left_len.max(right_len) + 16),
        starts: Vec::with_capacity(hunks.len()),
    };
    let (mut l, mut r) = (0, 0);
    let same = |out: &mut Aligned, l: &mut usize, r: &mut usize, until: usize| {
        while *l < until && *l < left_len && *r < right_len {
            out.rows.push(Row {
                left: Some(*l),
                right: Some(*r),
                hunk: None,
            });
            *l += 1;
            *r += 1;
        }
    };
    for (k, h) in hunks.iter().enumerate() {
        same(&mut out, &mut l, &mut r, h.old.start);
        // Unchanged lines are in step, so `r` is now `h.new.start`.
        let (old, new) = (h.old.clone(), h.new.clone());
        out.starts.push(out.rows.len());
        let hunk = Some(k);
        if inline {
            out.rows.extend(old.clone().map(|i| Row {
                left: Some(i),
                right: None,
                hunk,
            }));
            out.rows.extend(new.clone().map(|i| Row {
                left: None,
                right: Some(i),
                hunk,
            }));
        } else {
            for i in 0..old.len().max(new.len()) {
                out.rows.push(Row {
                    left: (i < old.len()).then_some(old.start + i),
                    right: (i < new.len()).then_some(new.start + i),
                    hunk,
                });
            }
        }
        (l, r) = (old.end, new.end);
    }
    same(&mut out, &mut l, &mut r, usize::MAX);
    out
}

/// The parts of a changed pair of lines that differ: the byte ranges left after dropping their
/// common prefix and suffix (on char boundaries), for the text-level highlight.
pub fn changed_parts(old: &str, new: &str) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
    let prefix: usize = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let (o, n) = (&old[prefix..], &new[prefix..]);
    let suffix: usize = o
        .chars()
        .rev()
        .zip(n.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    (prefix..old.len() - suffix, prefix..new.len() - suffix)
}

/// A loaded diff: both sides' lines, the hunks between them, both layouts.
#[derive(Debug, Default, Clone)]
pub struct Doc {
    pub left: Lines,
    pub right: Lines,
    pub hunks: Vec<Hunk>,
    pub split: Aligned,
    pub inline: Aligned,
    /// Either text is binary: no rows.
    pub binary: bool,
    /// The texts as compared (BOM included), for staging a hunk exactly as shown
    /// (`stage::stage_hunk` / `unstage_hunk` refuse when the repository moved on).
    pub shown: FileDiff,
    /// A review diff's right side compared with HEAD's file, and that with the file at each of
    /// `Job::anchors` (the commits its threads and drafts are numbered in): where they are in the
    /// text shown.
    pub live: crate::review_anchor::Live,
    /// The language both sides were coloured in (`None`: plain).
    language: Option<Language>,
}

impl Doc {
    /// Blocking (the diff): `old` against `new`.
    pub fn new(old: Vec<u8>, new: Vec<u8>) -> Result<Doc, String> {
        let d = diff::diff(&old, &new, 0).map_err(|e| e.message().to_string())?;
        let (left, right) = (Lines::new(&old), Lines::new(&new));
        let (split, inline) = if d.binary {
            Default::default()
        } else {
            (
                align(&d.hunks, left.len(), right.len(), false),
                align(&d.hunks, left.len(), right.len(), true),
            )
        };
        Ok(Doc {
            left,
            right,
            hunks: d.hunks.clone(),
            split,
            inline,
            binary: d.binary,
            shown: FileDiff { old, new, diff: d },
            live: Default::default(),
            language: None,
        })
    }

    /// Blocking: colours both sides in `language` (`None`: the one the text's shebang names),
    /// each side only up to `max_bytes` (0: never); a binary diff stays plain.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn highlight(&mut self, language: Option<Language>, max_bytes: usize) {
        self.highlight_from(language, max_bytes, None);
    }

    /// `highlight`, a side taking `prev`'s colours of the same text instead of parsing it again
    /// (`Lines::highlight`): an edit's reload parses only the edited side, and only after a break
    /// character.
    pub fn highlight_from(&mut self, language: Option<Language>, max_bytes: usize, prev: Option<&Doc>) {
        if self.binary {
            return;
        }
        let language = language.unwrap_or_else(|| {
            let first = if self.right.len() > 0 { &self.right } else { &self.left };
            syntax::detect_shebang(first.line(0))
        });
        if language.grammar().is_none() {
            return;
        }
        let prev = prev.filter(|p| p.language == Some(language));
        self.left.highlight(language, max_bytes, prev.map(|p| &p.left));
        self.right.highlight(language, max_bytes, prev.map(|p| &p.right));
        self.language = Some(language);
    }

    /// Side `right`'s (else the left's) line `line` becomes `text` in place: `Lines::patch`.
    pub fn patch(&mut self, right: bool, line: usize, text: &str) -> bool {
        if self.binary {
            return false;
        }
        if right { &mut self.right } else { &mut self.left }.patch(line, text)
    }

    /// The row's kind as drawn: an unchanged row whose line was edited since the load shows as
    /// changed until the diff is taken again.
    pub fn kind(&self, row: &Row) -> Kind {
        match row.kind() {
            Kind::Same if row.left.is_some_and(|l| self.left.edited(l)) => Kind::Changed,
            Kind::Same if row.right.is_some_and(|r| self.right.edited(r)) => Kind::Changed,
            kind => kind,
        }
    }

    pub fn aligned(&self, inline: bool) -> &Aligned {
        if inline { &self.inline } else { &self.split }
    }
}

/// The edit reverting hunk `k` of `shown` (an unstaged diff whose new side is an open buffer's
/// encoded text; `bom`: the buffer has one) in that buffer: the byte range of the hunk's lines
/// in the buffer's text (its BOM not counted) and the index's lines for it, bytes as stored.
/// `None`: no such hunk, or the index's lines aren't UTF-8.
pub fn revert_edit(shown: &FileDiff, k: usize, bom: bool) -> Option<(ByteIdx, ByteIdx, String)> {
    hunk_edit(shown, k, true, bom)
}

/// The edit moving hunk `k` of `shown` into one side's buffer (`to_right`: the right side's, else
/// the left's; `bom`: that buffer has a BOM): the byte range of the hunk's lines on that side in
/// the buffer's text (its BOM not counted) and the other side's lines for it. `None`: no such
/// hunk, or those lines aren't UTF-8.
pub fn hunk_edit(shown: &FileDiff, k: usize, to_right: bool, bom: bool) -> Option<(ByteIdx, ByteIdx, String)> {
    let h = shown.diff.hunks.get(k)?;
    let (target, from, into, source) = if to_right {
        (&shown.new, &shown.old, &h.new, &h.old)
    } else {
        (&shown.old, &shown.new, &h.old, &h.new)
    };
    let target = diff::lines(target);
    let len = |lines: &[&[u8]]| lines.iter().map(|l| l.len()).sum::<usize>();
    let (from_line, to_line) = (into.start.min(target.len()), into.end.min(target.len()));
    let start = len(&target[..from_line]);
    let end = start + len(&target[from_line..to_line]);
    let shift = if bom { BOM.len() } else { 0 };
    let from = diff::lines(from);
    let mut text = from[source.start.min(from.len())..source.end.min(from.len())].concat();
    // The buffer keeps its own BOM: the other side's isn't text.
    if source.start == 0 && text.starts_with(BOM) {
        text.drain(..BOM.len());
    }
    let text = String::from_utf8(text).ok()?;
    Some((
        ByteIdx(start.saturating_sub(shift)),
        ByteIdx(end.saturating_sub(shift)),
        text,
    ))
}

const BOM: &[u8] = b"\xEF\xBB\xBF";

/// What `load` reads.
pub struct Job {
    pub repo: Option<Repo>,
    /// The workspace root (a history side reads `.jed/history/` there).
    pub root: PathBuf,
    /// Absolute.
    pub path: PathBuf,
    pub pair: Pair,
    /// The open buffer's text and BOM (a live side reads it).
    pub live: Option<(Rope, bool)>,
    /// A compare tab's two sides' texts (`Pair::COMPARE`).
    pub compare: Option<[CompareRead; 2]>,
    /// The file's language for the syntax colours (the open buffer's, else by its path); `None`:
    /// the one its text's shebang names.
    pub language: Option<Language>,
    /// `Settings::syntax_max_bytes`: a bigger side stays plain (0: always).
    pub syntax_max_bytes: usize,
    /// What a `Text::Replaced` side replaces (`None`: it's the text as it is).
    pub replace: Option<Arc<FileReplace>>,
    /// A `Pair::conflict()`'s current and incoming blocks (`None`: not a conflict compare).
    pub conflict: Option<(Vec<u8>, Vec<u8>)>,
    /// Where the left side's file is when it isn't `path` (a review's renamed file), absolute.
    pub left_path: Option<PathBuf>,
    /// A review diff's anchor commits, compared with its right side (`Doc::live`).
    pub anchors: Vec<String>,
    /// The diff shown now: a side whose text is the same keeps its colours (`Doc::highlight_from`).
    pub prev: Option<Arc<Doc>>,
}

/// What a thread tab (`Pair::THREAD`) is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadTab {
    /// The forge's thread id.
    pub id: String,
    /// The tab's title (`Thread path:line`).
    pub title: String,
    /// The number of the code's first line, minus one (the anchor commit's numbering).
    pub base: usize,
    /// The row of the last anchored line: the thread's block goes under it.
    pub last: usize,
    /// The tab shows the thread's code (not the placeholder for a thread without any).
    pub has_code: bool,
}

/// What a merge request's conversation tab (`DiffTab::conversation`, a `Pair::THREAD` tab) is about:
/// one row per block (the description's, then each comment's), the blocks hanging under their
/// rows. The rows are blank (the tab draws a marker on the caret's); copy takes the blocks' text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvTab {
    /// The merge request's number (one tab per merge request).
    pub number: u64,
    /// The tab's title (`!42 Conversation`).
    pub title: String,
    /// Rows the tab's code has now (its blocks' count).
    pub rows: usize,
}

/// Blocking: reads both sides of `job` and diffs them.
pub fn load(job: Job) -> Result<Doc, String> {
    let left = read(&job, job.pair.left, job.left_path.as_deref()).map_err(|e| e.to_string())?;
    let right = read(&job, job.pair.right, None).map_err(|e| e.to_string())?;
    let mut doc = Doc::new(left, right)?;
    if !job.anchors.is_empty()
        && let Some(repo) = &job.repo
        && let Some(rel) = repo.relative(&job.path)
    {
        let rel = rel.to_string_lossy().replace('\\', "/");
        doc.live = crate::review_anchor::compare_live(repo, &rel, &job.anchors, &doc.shown.new);
    }
    doc.highlight_from(job.language, job.syntax_max_bytes, job.prev.as_deref());
    Ok(doc)
}

/// `path`: where the side's file is when not `job.path` (a review's renamed file on its left).
fn read(job: &Job, text: Text, path: Option<&Path>) -> Result<Vec<u8>, stage::Error> {
    let block = match text {
        Text::ConflictCurrent => Some(job.conflict.as_ref().map(|(current, _)| current.clone())),
        Text::ConflictIncoming => Some(job.conflict.as_ref().map(|(_, incoming)| incoming.clone())),
        Text::ThreadCode => Some(job.conflict.as_ref().map(|(code, _)| code.clone())),
        _ => None,
    };
    if let Some(block) = block {
        return block.ok_or_else(|| not_found("no conflict in this diff"));
    }
    if text == Text::Replaced {
        let bytes = read(job, Text::Buffer, None)?;
        let replaced = job.replace.as_ref().and_then(|r| r.apply(&bytes));
        return Ok(replaced.unwrap_or(bytes));
    }
    if let Text::CompareLeft | Text::CompareRight = text {
        let side = job.compare.as_ref().ok_or_else(|| not_found("not a compare"))?;
        return match &side[usize::from(text == Text::CompareRight)] {
            CompareRead::Live(rope, bom) => Ok(crate::buffer::file::encode(rope, *bom)),
            CompareRead::Disk(path) => Ok(disk(path)?.unwrap_or_default()),
        };
    }
    if text.live()
        && let Some((rope, bom)) = &job.live
    {
        return Ok(crate::buffer::file::encode(rope, *bom));
    }
    let rel = || -> Result<(&Repo, PathBuf), stage::Error> {
        let repo = job.repo.as_ref().ok_or_else(|| not_found("not in a git repository"))?;
        let rel = repo
            .relative(path.unwrap_or(&job.path))
            .ok_or_else(|| not_found("outside the repository"))?;
        Ok((repo, rel))
    };
    let bytes = match text {
        Text::Head => {
            let (repo, rel) = rel()?;
            stage::head_text(repo, &rel)?.map(|t| t.bytes)
        }
        Text::Index => {
            let (repo, rel) = rel()?;
            stage::index_text(repo, &rel)?.map(|t| t.bytes)
        }
        Text::WorkTree => match &job.repo {
            Some(_) => {
                let (repo, rel) = rel()?;
                stage::disk_text(repo, &rel)?.map(|t| t.bytes)
            }
            None => disk(&job.path)?,
        },
        Text::Disk => disk(&job.path)?,
        Text::Buffer => disk(&job.path)?,
        Text::History(snapshot) => {
            let bytes = crate::version::read_snapshot(&job.root, &job.path, snapshot)
                .map_err(|e| stage::Error::Io(std::io::Error::other(e)))?;
            Some(bytes)
        }
        // The file's blob in the commit's tree; a missing path is empty (a deleted file, or a
        // root commit's empty-tree side).
        Text::Commit(id) => {
            let (repo, rel) = rel()?;
            crate::version::commit_blob(&repo.open()?, id, &rel)?
        }
        Text::Empty => Some(Vec::new()),
        Text::Replaced => unreachable!("read above"),
        Text::ConflictCurrent | Text::ConflictIncoming | Text::ThreadCode => unreachable!("read above"),
        Text::CompareLeft | Text::CompareRight => unreachable!("read above"),
    };
    Ok(bytes.unwrap_or_default())
}

fn disk(path: &Path) -> Result<Option<Vec<u8>>, stage::Error> {
    Ok(crate::buffer::file::read(path)?)
}

fn not_found(what: &str) -> stage::Error {
    stage::Error::Io(std::io::Error::new(std::io::ErrorKind::NotFound, what.to_string()))
}

/// A diff view in a tab: what it compares, the loaded diff, and where it's scrolled.
#[derive(Debug)]
pub struct DiffTab {
    /// Unique per tab (a split's copy gets its own): loads report back to it.
    pub id: u64,
    /// The file, absolute.
    pub path: PathBuf,
    pub pair: Pair,
    /// `None` until the first load.
    pub doc: Option<Arc<Doc>>,
    /// The last load failed.
    pub error: Option<String>,
    /// The first row shown and the current row (of the layout last drawn), the first display
    /// column shown.
    pub top: usize,
    /// How far the first row is scrolled up, as a fraction of a row in `[0, 1)`: only a pixel
    /// frontend's wheel sets it (`scroll_by_frac`); both sides share it, so they stay in step.
    /// Anything that moves `top` by command zeroes it.
    pub top_frac: f32,
    pub cursor: usize,
    pub left_col: usize,
    /// Written by drawing: the rows that fit, and whether it drew one column.
    pub height: usize,
    /// Written by drawing: the columns of text one side shows (the narrower side, side by side:
    /// they share `left_col`), and the widest line drawn so far (either side; reset by a load).
    pub text_width: usize,
    pub scroll_width: crate::scrollbar::ScrollWidth,
    /// The running load only follows the live buffer's edits: `scroll_width` is kept.
    keep_width: bool,
    pub inline: bool,
    /// Scroll the cursor's row into view at the next draw (centred when off screen).
    pub reveal: bool,
    /// Where the first load puts the cursor instead of the first change: the row of this line
    /// of the right side (`go_to_line` before the diff arrived).
    line: Option<(bool, usize)>,
    generation: u64,
    running: Option<u64>,
    /// What the last load read the live sides from (per side `None`: the disk, else that buffer
    /// at that revision; only the first is used but by a compare); `None` before the first load.
    loaded: Option<Live>,
    /// The index or the file changed since the last load: load again at once.
    stale: bool,
    /// A replace preview's replace (`Text::Replaced`); `set_replace` changes it.
    pub replace: Option<Arc<FileReplace>>,
    /// A `Pair::conflict()`'s current and incoming blocks (Compare Current Conflict).
    pub conflict: Option<(Vec<u8>, Vec<u8>)>,
    /// A review tab's renamed file: where the left side's file was, absolute.
    pub left_path: Option<PathBuf>,
    /// A thread tab's thread (`Pair::THREAD`; its code is `conflict`'s first block).
    pub thread: Option<ThreadTab>,
    /// A merge request's conversation tab (`Pair::THREAD` too; its rows are `conflict`'s first block).
    pub conv: Option<ConvTab>,
    /// A compare tab's sides (`Pair::COMPARE`).
    pub compare: Option<Compare>,
    /// The caret and selection in one side's text (`diff_caret`); its row is `cursor`.
    pub caret: crate::diff_caret::Caret,
    /// After an edit made here (diff_edit): the caret in the text of the buffer revision given,
    /// which the next load of that revision shows; until then `caret` holds it clamped to the
    /// lines still shown (drawing and moves slice them) and `sync_caret` leaves it alone.
    pub edited: Option<(crate::diff_caret::Caret, u64)>,
    /// Written by drawing: the tab width the text is laid out with (column maths of the caret).
    pub tab_width: usize,
    /// A review tab's comment threads and the blocks they take between the rows. With blocks,
    /// `top` counts visual rows (the rows plus the blocks'); without, they are the rows.
    pub threads: crate::review_blocks::Threads,
    /// Rows under the cursor's row `reveal` also brings into view (a thread's block).
    pub reveal_rows: usize,
}

/// The open buffers (with their revisions) a load reads its live sides from.
pub type Live = [Option<(BufferId, u64)>; 2];

impl crate::scrollbar::Scrollable for DiffTab {
    fn scroll(&self) -> crate::scrollbar::Scroll {
        crate::scrollbar::Scroll::rows(self.visual_len(), self.height, self.top)
    }

    /// The pointer decides where the view is: no reveal of the cursor's row.
    fn set_top(&mut self, top: usize) {
        self.top = top;
        self.top_frac = 0.0;
        self.reveal = false;
    }

    fn frac(&self) -> f32 {
        self.top_frac
    }

    /// A pixel bar's drag: whole rows into `top`, the rest in `top_frac` (none at the end).
    fn set_top_f(&mut self, top: f32) {
        let top = top.max(0.0);
        let max = crate::scrollbar::Scrollable::scroll(self).max_top;
        self.set_top(top.floor() as usize);
        self.top_frac = if self.top >= max {
            0.0
        } else {
            (top - top.floor()).min(0.999)
        };
    }
}

impl DiffTab {
    pub fn new(id: u64, path: PathBuf, pair: Pair) -> DiffTab {
        DiffTab {
            id,
            path,
            pair,
            doc: None,
            error: None,
            top: 0,
            top_frac: 0.0,
            cursor: 0,
            left_col: 0,
            height: 0,
            text_width: 0,
            scroll_width: Default::default(),
            keep_width: false,
            inline: false,
            reveal: false,
            line: None,
            generation: 0,
            running: None,
            loaded: None,
            stale: false,
            replace: None,
            conflict: None,
            left_path: None,
            thread: None,
            conv: None,
            compare: None,
            caret: Default::default(),
            edited: None,
            tab_width: 4,
            threads: Default::default(),
            reveal_rows: 0,
        }
    }

    /// A tab comparing two texts (`path` names the right side's file for the syntax colours).
    pub fn compare(id: u64, path: PathBuf, left: Source, right: Source) -> DiffTab {
        DiffTab {
            compare: Some(Compare {
                sides: [CompareSide::new(left), CompareSide::new(right)],
            }),
            ..DiffTab::new(id, path, Pair::COMPARE)
        }
    }

    /// Records what the compare's buffers are now: for each side its open buffer's name, dirty
    /// flag, text and BOM (`None`: not open; it keeps its last name and text). Returns whether
    /// the title changed.
    pub fn sync_sides(&mut self, now: [Option<(String, bool, Rope, bool)>; 2]) -> bool {
        let Some(c) = &mut self.compare else { return false };
        let mut changed = false;
        for (side, now) in c.sides.iter_mut().zip(now) {
            let Some((name, dirty, rope, bom)) = now else {
                // A file whose buffer closed is read from the disk: nothing unsaved.
                if let Source::File(_) = side.source {
                    changed |= side.dirty;
                    side.dirty = false;
                }
                continue;
            };
            changed |= side.name != name || side.dirty != dirty;
            side.name = name;
            side.dirty = dirty;
            side.last = Some((rope, bom));
        }
        changed
    }

    /// How each side of a compare is read: a file not open from the disk, else the buffer's text
    /// (an `Open` side whose buffer closed: its last).
    pub fn compare_reads(&self, open: [bool; 2]) -> Option<[CompareRead; 2]> {
        let c = self.compare.as_ref()?;
        let read = |i: usize| match (&c.sides[i].source, &c.sides[i].last) {
            (Source::File(p), _) if !open[i] => CompareRead::Disk(p.clone()),
            (_, Some((rope, bom))) => CompareRead::Live(rope.clone(), *bom),
            (_, None) => CompareRead::Live(Rope::new(), false),
        };
        Some([read(0), read(1)])
    }

    /// A merge conflict's two blocks compared (Compare Current Conflict): a read-only diff of
    /// `current` against `incoming`, both in memory (the tab's `path` names the file for its
    /// title; nothing is read from it).
    pub fn conflict(id: u64, path: PathBuf, current: Vec<u8>, incoming: Vec<u8>) -> DiffTab {
        DiffTab {
            conflict: Some((current, incoming)),
            ..DiffTab::new(id, path, Pair::conflict())
        }
    }

    /// A review thread's tab: `code` (lines ending in a line break; may be a note) on both sides,
    /// `path` the file for the syntax colours.
    pub fn thread(id: u64, path: PathBuf, thread: ThreadTab, code: String) -> DiffTab {
        DiffTab {
            conflict: Some((code.into_bytes(), Vec::new())),
            thread: Some(thread),
            ..DiffTab::new(id, path, Pair::THREAD)
        }
    }

    /// A merge request's conversation tab with `conv.rows` blank rows (at least one).
    pub fn conversation(id: u64, path: PathBuf, conv: ConvTab) -> DiffTab {
        let rows = "\n".repeat(conv.rows.max(1));
        DiffTab {
            conflict: Some((rows.into_bytes(), Vec::new())),
            conv: Some(conv),
            ..DiffTab::new(id, path, Pair::THREAD)
        }
    }

    /// Gives a conversation tab a title, a merge request and `rows` rows (reloading when the rows changed).
    pub fn set_conversation(&mut self, title: String, number: u64, rows: usize) {
        let Some(c) = &mut self.conv else { return };
        c.title = title;
        c.number = number;
        if c.rows != rows {
            c.rows = rows;
            self.conflict = Some(("\n".repeat(rows.max(1)).into_bytes(), Vec::new()));
            self.stale = true;
        }
    }

    /// A conversation tab's text for copy: the blocks of the caret's rows (the selection's), each
    /// as `author:` and its text.
    pub fn conv_text(&mut self) -> Option<String> {
        self.conv.as_ref()?;
        self.sync_caret();
        let (lo, hi) = if self.caret.is_empty() {
            (self.cursor, self.cursor)
        } else {
            let (lo, hi) = self.caret.ordered();
            (lo.0, hi.0)
        };
        let list = self.threads.list();
        let mut out = Vec::new();
        for b in self.threads.blocks().list() {
            if (lo..=hi).contains(&b.after_row) {
                for (who, body) in &list[b.thread].comments {
                    out.push(format!("{who}:\n{body}"));
                }
            }
        }
        (!out.is_empty()).then(|| out.join("\n\n"))
    }

    /// A copy for a split (same diff, same place), with its own `id`.
    pub fn copy(&self, id: u64) -> DiffTab {
        DiffTab {
            id,
            path: self.path.clone(),
            pair: self.pair,
            doc: self.doc.clone(),
            error: self.error.clone(),
            top: self.top,
            top_frac: self.top_frac,
            cursor: self.cursor,
            left_col: self.left_col,
            height: self.height,
            text_width: self.text_width,
            scroll_width: self.scroll_width,
            keep_width: false,
            inline: self.inline,
            reveal: false,
            line: self.line,
            generation: 0,
            running: None,
            loaded: self.loaded,
            // A load in flight reports to the original only.
            stale: self.stale || self.running.is_some(),
            replace: self.replace.clone(),
            conflict: self.conflict.clone(),
            left_path: self.left_path.clone(),
            thread: self.thread.clone(),
            conv: self.conv.clone(),
            compare: self.compare.clone(),
            caret: self.caret,
            edited: self.edited,
            tab_width: self.tab_width,
            threads: self.threads.clone(),
            reveal_rows: 0,
        }
    }

    /// Which sides the caret may edit, `[left, right]`: the right one when it is the file's
    /// current text (`Text::WorkTree`, `Text::Buffer`); in a compare tab each side that is an open
    /// buffer (`Source::Open`; a `Source::File` side's buffer is looked up by the app). Every other
    /// text (`Head`, `Index`, `Disk`, commits, history, previews, conflicts) is read-only.
    pub fn editable_sides(&self) -> [bool; 2] {
        if let Some(c) = &self.compare {
            return c.sides.each_ref().map(|s| matches!(s.source, Source::Open(_)));
        }
        [false, matches!(self.pair.right, Text::WorkTree | Text::Buffer)]
    }

    /// A review tab's layout is one column at any width (comments go between the code's rows).
    pub fn forced_inline(&self) -> bool {
        self.pair.is_review() || self.pair.is_thread()
    }

    /// A tab for a code review's file (`Pair::review`); `old` is a renamed file's old path.
    pub fn review(id: u64, path: PathBuf, base: Oid, old: Option<PathBuf>) -> DiffTab {
        DiffTab {
            left_path: old,
            ..DiffTab::new(id, path, Pair::review(base))
        }
    }

    /// The file's name for the tab bar.
    pub fn title(&self) -> String {
        if let Some(t) = &self.thread {
            return t.title.clone();
        }
        if let Some(c) = &self.conv {
            return c.title.clone();
        }
        if let Some(c) = &self.compare {
            return format!("{} ↔ {}", c.sides[0].title(), c.sides[1].title());
        }
        let name = self.path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        self.pair.tab_title(&name)
    }

    /// The header's titles of the left and right sides.
    pub fn titles(&self) -> (String, String) {
        match &self.compare {
            Some(c) => (c.sides[0].title(), c.sides[1].title()),
            None => self.pair.titles(),
        }
    }

    /// Whether to load again, given the open buffer of the file and its revision (`None`: not
    /// open). A buffer opened or closed since loads at once; an edit after `DELAY`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn want(&self, live: Option<(BufferId, u64)>) -> Want {
        self.want_sides([live, None])
    }

    /// `want` for a compare: each side's open buffer.
    pub fn want_sides(&self, live: Live) -> Want {
        let live = if self.pair.live() { live } else { [None, None] };
        let ids = |l: Live| l.map(|s| s.map(|(b, _)| b));
        match self.loaded {
            _ if self.running.is_some() => Want::Nothing,
            None => Want::Now,
            Some(_) if self.stale => Want::Now,
            Some(was) if ids(was) != ids(live) => Want::Now,
            Some(was) if was != live => Want::Later,
            Some(_) => Want::Nothing,
        }
    }

    /// The index or the file may have changed: load again.
    pub fn mark_stale(&mut self) {
        self.stale = true;
    }

    /// A replace preview's new replace (the replace text or the results changed; `None`:
    /// nothing replaced, e.g. the file dismissed): load again.
    pub fn set_replace(&mut self, replace: Option<FileReplace>) {
        self.replace = replace.map(Arc::new);
        self.stale = true;
    }

    /// A load starts, reading the live side from `live`; returns its generation.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn begin(&mut self, live: Option<(BufferId, u64)>) -> u64 {
        self.begin_sides([live, None])
    }

    /// `begin` for a compare: each side's open buffer.
    pub fn begin_sides(&mut self, live: Live) -> u64 {
        self.generation += 1;
        self.running = Some(self.generation);
        // Only the live buffer's text changed (an edit): the lines drawn so far still count for
        // the scroll width, so the bar doesn't shrink after each edit.
        let ids = |l: Live| l.map(|s| s.map(|(b, _)| b));
        let live_edit = !self.stale
            && self.pair.live()
            && live.iter().any(Option::is_some)
            && self.loaded.is_some_and(|was| ids(was) == ids(live));
        self.keep_width = live_edit;
        self.stale = false;
        self.loaded = Some(if self.pair.live() { live } else { [None, None] });
        self.generation
    }

    /// A load ended (`generation` from `begin`; another one's result is dropped). The cursor
    /// stays on the line it was on, as near as the new diff allows; the scroll follows it only
    /// when it was on screen.
    pub fn finish(&mut self, generation: u64, result: Result<Doc, String>) -> bool {
        if self.running != Some(generation) {
            return false;
        }
        self.running = None;
        match result {
            Ok(doc) => {
                let at = self.rows().get(self.cursor).map(Row::line);
                let first = self.doc.is_none();
                // A reload (a refetched review, a file changed) leaves a view scrolled away from
                // the cursor where it is; one showing the cursor keeps showing it.
                let v = self.visual_of_cursor();
                let shown = v >= self.top && v < self.top + self.height.max(1);
                self.doc = Some(Arc::new(doc));
                self.error = None;
                if !std::mem::take(&mut self.keep_width) {
                    self.scroll_width.reset();
                }
                match at {
                    Some((right, line)) => self.cursor = self.aligned().row_of(right, line),
                    None => self.cursor = 0,
                }
                if first {
                    // Opening goes to the line asked for, else the first change (VS Code).
                    if let Some((right, line)) = self.line.take() {
                        self.cursor = self.aligned().row_of(right, line);
                    } else if let Some(&row) = self.aligned().starts.first() {
                        self.cursor = row;
                    }
                }
                self.clamp();
                self.reveal |= first || shown;
                self.take_edited();
            }
            Err(e) => {
                tracing::warn!(path = %self.path.display(), "diff failed: {e}");
                self.error = Some(e);
            }
        }
        true
    }

    /// An edit of side `right`'s line `line` (now `text`) shown before the reload: `Doc::patch`
    /// (a copy of the doc when a load or another tab holds it).
    pub fn patch_line(&mut self, right: bool, line: usize, text: &str) {
        if let Some(doc) = &mut self.doc {
            Arc::make_mut(doc).patch(right, line, text);
        }
    }

    /// The last load started read a live buffer at revision `rev`.
    pub(crate) fn loaded_revision(&self, rev: u64) -> bool {
        self.loaded.iter().flatten().flatten().any(|&(_, r)| r == rev)
    }

    /// A load is running (tests wait for it).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn loading(&self) -> bool {
        self.running.is_some()
    }

    /// The rows of the layout last drawn (empty before the first load).
    pub fn aligned(&self) -> &Aligned {
        static EMPTY: Aligned = Aligned {
            rows: Vec::new(),
            starts: Vec::new(),
        };
        self.doc.as_ref().map_or(&EMPTY, |d| d.aligned(self.inline))
    }

    pub fn rows(&self) -> &[Row] {
        &self.aligned().rows
    }

    /// The loaded hunks (the scroll bar marks their rows; `aligned().starts` gives each one's
    /// first row, in the layout drawn).
    pub fn hunks(&self) -> &[Hunk] {
        self.doc.as_ref().map_or(&[][..], |d| d.hunks.as_slice())
    }

    /// Fits the tab to a frame of `width` cells and `height` rows (the header row included;
    /// at least 1 row and 4 cells): picks side by side or inline, syncs the caret, lays out the
    /// review threads at the block width and scrolls to the cursor. Returns whether the layout
    /// is inline.
    pub fn fit(&mut self, width: u16, height: u16, tab_width: usize) -> bool {
        let inline = self.forced_inline() || width < SIDE_BY_SIDE_MIN;
        self.set_layout(inline);
        self.tab_width = tab_width;
        self.sync_caret();
        let body = usize::from(height.saturating_sub(1));
        if let Some(doc) = self.doc.clone() {
            let block = crate::review_blocks::block_width(usize::from(width));
            let key = self.doc_key();
            self.threads.fit(doc.aligned(inline), key, block);
        }
        self.scroll_to_cursor(body);
        inline
    }

    /// Drawing found the layout to use: the cursor and scroll move to the same lines in it; a
    /// cursor on a change's first row (opening, next / previous change) stays on that change's
    /// first row, so where a first load lands doesn't depend on whether it was drawn before.
    pub fn set_layout(&mut self, inline: bool) {
        if inline == self.inline {
            return;
        }
        let cursor = self.rows().get(self.cursor).map(Row::line);
        let start = self.aligned().starts.binary_search(&self.cursor).ok();
        // Blocks only exist in review tabs, which never change layout after the first.
        let top = self.rows().get(self.top).map(Row::line);
        self.inline = inline;
        if let Some(k) = start {
            self.cursor = self.aligned().starts[k];
        } else if let Some((right, line)) = cursor {
            self.cursor = self.aligned().row_of(right, line);
        }
        if let Some((right, line)) = top
            && self.threads.blocks().is_empty()
        {
            self.top = self.aligned().row_of(right, line);
            self.top_frac = 0.0;
        }
        self.clamp();
    }

    /// The right side's line at the cursor (the file's, for Git: Toggle Changes / File): a
    /// removed line's is the next right line, where the removal was; 0 before the first load.
    pub fn cursor_line(&self) -> usize {
        let rows = self.rows();
        let after = rows.get(self.cursor..).unwrap_or_default();
        match after.iter().find_map(|r| r.right) {
            Some(line) => line,
            // Removed lines at the end: below the last right line.
            None => rows.iter().rev().find_map(|r| r.right).map_or(0, |l| l + 1),
        }
    }

    /// The cursor to the row of the right side's line `line` (else the nearest before it),
    /// scrolled into view; before the first load, where that load puts it.
    pub fn go_to_line(&mut self, line: usize) {
        self.go_to_side_line(true, line);
    }

    /// [`Self::go_to_line`] on either side (`right`: the work tree's, else the merge base's).
    pub fn go_to_side_line(&mut self, right: bool, line: usize) {
        if self.doc.is_none() {
            self.line = Some((right, line));
            return;
        }
        self.cursor = self.aligned().row_of(right, line);
        self.reveal = true;
    }

    /// The hunk the current row belongs to.
    pub fn hunk_at_cursor(&self) -> Option<usize> {
        self.rows().get(self.cursor).and_then(|r| r.hunk)
    }

    /// Next / previous change: the cursor to its first row, wrapping. False without changes.
    pub fn step(&mut self, forward: bool) -> bool {
        let Some(k) = self.aligned().step(self.cursor, forward) else {
            return false;
        };
        self.cursor = self.aligned().starts[k];
        self.reveal = true;
        true
    }

    /// Scrolls by `delta` rows, the cursor staying put (the wheel).
    pub fn scroll_by(&mut self, delta: isize) {
        let mut l = self.list();
        l.scroll_by_raw(self.visual_len(), delta);
        self.top = l.top;
        if delta != 0 {
            self.top_frac = 0.0;
        }
    }

    /// Scrolls by `delta` rows, fractional (a pixel wheel): whole rows into `top`, the rest in
    /// `top_frac`, stopping at the first row and the last page with no offset there.
    pub fn scroll_by_frac(&mut self, delta: f32) {
        let max = self.list().max_top(self.visual_len());
        (self.top, self.top_frac) = crate::scrollbar::carry_frac(self.top.min(max), self.top_frac, delta, max);
    }

    /// Scrolls sideways by `delta` columns, stopping when the widest line drawn so far ends in
    /// view (one blank column after it).
    pub fn scroll_columns(&mut self, delta: isize) {
        self.left_col = self.scroll_width.scroll(self.left_col, delta, self.text_width);
    }

    /// The scroll for `height` rows on screen: the cursor's row shown if asked (centred when it
    /// was off screen), the last page full.
    pub fn scroll_to_cursor(&mut self, height: usize) {
        let before = self.top;
        self.scroll_to_cursor_rows(height);
        if self.top != before {
            self.top_frac = 0.0;
        }
    }

    fn scroll_to_cursor_rows(&mut self, height: usize) {
        self.height = height;
        let height = height.max(1);
        if self.reveal {
            self.reveal = false;
            let v = self.visual_of_cursor();
            if v < self.top || v >= self.top + height {
                self.top = v.saturating_sub(height / 2);
            }
            // A thread's block under the cursor's row is brought in too, when it fits (a
            // conversation tab's always: it is what the tab shows).
            let rows = match &self.conv {
                Some(_) => (self.threads.blocks().list().iter())
                    .filter(|b| b.after_row == self.cursor)
                    .map(|b| b.height)
                    .sum::<usize>(),
                None => self.reveal_rows,
            };
            let end = v + rows;
            if end >= self.top + height {
                self.top = (end + 1 - height).min(v);
            }
            self.reveal_rows = 0;
        }
        self.clamp();
    }

    fn clamp(&mut self) {
        let n = self.rows().len();
        self.cursor = self.cursor.min(n.saturating_sub(1));
        let top = self.list().scroll(self.visual_len());
        if top != self.top || top >= self.list().max_top(self.visual_len()) {
            self.top_frac = 0.0;
        }
        self.top = top;
    }

    /// The rows on screen when scrolling: the aligned rows plus the blocks'.
    pub fn visual_len(&self) -> usize {
        self.threads.blocks().visual_len(self.rows().len())
    }

    /// What the thread layout is keyed by: the loaded doc and the load.
    pub fn doc_key(&self) -> (usize, u64) {
        (
            self.doc.as_ref().map_or(0, |d| Arc::as_ptr(d) as usize),
            self.generation,
        )
    }

    /// The visual row the cursor's aligned row is on.
    pub fn visual_of_cursor(&self) -> usize {
        self.threads.blocks().visual_of_row(self.cursor)
    }

    /// The aligned row shown on visual row `v` (`None`: a thread block's row).
    pub fn row_at(&self, v: usize) -> Option<usize> {
        match self.threads.blocks().locate(v) {
            crate::review_blocks::Spot::Row(r) => Some(r),
            _ => None,
        }
    }

    /// The cursor to the row of the next / previous thread's block (wrapping), its block revealed.
    /// False without threads in the diff.
    pub fn step_thread(&mut self, forward: bool) -> bool {
        let blocks = self.threads.blocks();
        let Some(i) = blocks.step(self.cursor, forward) else {
            return false;
        };
        let b = blocks.list()[i];
        self.cursor = b.after_row;
        self.reveal = true;
        self.reveal_rows = b.height;
        true
    }

    /// The forge thread (index into `threads.list()`) whose block follows the caret's row, the
    /// caret's side first.
    pub fn thread_at_caret(&self) -> Option<usize> {
        let list = self.threads.list();
        let mut here = self
            .threads
            .blocks()
            .list()
            .iter()
            .filter(|b| b.after_row == self.cursor && list[b.thread].role == crate::review_blocks::Role::Thread)
            .map(|b| b.thread);
        let first = here.next()?;
        Some(
            [first]
                .into_iter()
                .chain(here)
                .find(|&t| list[t].right == self.caret.right)
                .unwrap_or(first),
        )
    }

    fn list(&self) -> ListScroll {
        ListScroll {
            top: self.top,
            height: self.height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(old: &str, new: &str, inline: bool) -> Vec<(Option<usize>, Option<usize>, Option<usize>)> {
        let doc = Doc::new(old.into(), new.into()).unwrap();
        doc.aligned(inline)
            .rows
            .iter()
            .map(|r| (r.left, r.right, r.hunk))
            .collect()
    }

    /// The buffer text (`new` without a BOM) with `revert_edit` of every hunk, one at a time,
    /// is `diff::revert` of the bytes without the BOM.
    #[test]
    fn revert_edit_is_the_hunk_reverted() {
        let cases: [(&[u8], &[u8]); 5] = [
            (b"a\nb\nc\nd\n", b"a\nB\nc\nd\ne\n"),
            (b"a\r\nb\r\nc", b"x\r\na\r\nc\r\nmore"),
            (b"\xEF\xBB\xBFa\nb\n", b"\xEF\xBB\xBFz\nb\nc\n"),
            (b"one\ntwo\n", b""),
            (b"", b"new\nlines"),
        ];
        for (old, new) in cases {
            let doc = Doc::new(old.to_vec(), new.to_vec()).unwrap();
            let bom = new.starts_with(BOM);
            let text = &new[if bom { BOM.len() } else { 0 }..];
            for k in 0..doc.hunks.len() {
                let (start, end, with) = revert_edit(&doc.shown, k, bom).unwrap();
                let mut got = text[..start.0].to_vec();
                got.extend_from_slice(with.as_bytes());
                got.extend_from_slice(&text[end.0..]);
                let want = diff::revert(old, new, &doc.hunks[k]);
                let want = want.strip_prefix(BOM).unwrap_or(&want);
                assert_eq!(
                    String::from_utf8_lossy(&got),
                    String::from_utf8_lossy(want),
                    "{old:?} {new:?} {k}"
                );
            }
        }
        // Not UTF-8 in the index: no edit.
        let doc = Doc::new(b"\xFF\n".to_vec(), b"x\n".to_vec()).unwrap();
        assert_eq!(
            hunk_edit(&doc.shown, 0, false, false),
            Some((ByteIdx(0), ByteIdx(2), "x\n".into()))
        );
        assert_eq!(revert_edit(&doc.shown, 0, false), None);
        assert_eq!(revert_edit(&doc.shown, 1, false), None);
    }

    /// `hunk_edit` either way, spliced into the target side's text (its BOM not counted): the
    /// source side's lines replace the hunk's (the target keeps its own BOM), and with the same
    /// BOM on both sides the hunk is gone from a fresh diff, the others kept.
    #[test]
    fn hunk_edit_moves_either_way() {
        let cases: [(&[u8], &[u8]); 9] = [
            (b"a\nb\nc\nd\n", b"a\nB\nc\nd\ne\n"),
            // A last line without its newline, on either side.
            (b"a\nb", b"a\nb\nc\n"),
            (b"a\nb\nc\n", b"a\nx"),
            (b"x\na", b"y\na\n"),
            (b"a\r\nb\r\nc", b"x\r\na\r\nc\r\nmore"),
            (b"\xEF\xBB\xBFa\nb\n", b"z\nb\nc\n"),
            (b"", b"new\nlines"),
            (b"one\ntwo\n", b""),
            ("é\n界\n😀\nz\n".as_bytes(), "é\nü\n😀\n".as_bytes()),
        ];
        let strip = |t: &[u8]| t.strip_prefix(BOM).unwrap_or(t).to_vec();
        for (old, new) in cases {
            let doc = Doc::new(old.to_vec(), new.to_vec()).unwrap();
            let n = doc.hunks.len();
            assert!(n > 0, "{old:?} {new:?}");
            for k in 0..n {
                for to_right in [true, false] {
                    let (target, source) = if to_right { (new, old) } else { (old, new) };
                    let bom = target.starts_with(BOM);
                    let text = strip(target);
                    let (start, end, with) = hunk_edit(&doc.shown, k, to_right, bom).unwrap();
                    let mut got = text[..start.0].to_vec();
                    got.extend_from_slice(with.as_bytes());
                    got.extend_from_slice(&text[end.0..]);
                    let h = &doc.hunks[k];
                    let (at, from) = if to_right { (&h.new, &h.old) } else { (&h.old, &h.new) };
                    let (t, s) = (diff::lines(target), diff::lines(source));
                    let mut want: Vec<u8> = t[..at.start].concat();
                    want.extend(s[from.clone()].concat());
                    want.extend(t[at.end..].concat());
                    let want = strip(&want);
                    let why = format!("{old:?} {new:?} hunk {k} to_right {to_right}");
                    assert_eq!(String::from_utf8_lossy(&got), String::from_utf8_lossy(&want), "{why}");
                    if old.starts_with(BOM) == new.starts_with(BOM) {
                        let after = if bom { [BOM, &got].concat() } else { got.clone() };
                        let (o, n2) = if to_right {
                            (old.to_vec(), after)
                        } else {
                            (after, new.to_vec())
                        };
                        let again = Doc::new(o, n2).unwrap();
                        assert_eq!(again.hunks.len(), n - 1, "{why}");
                    }
                }
            }
        }
        assert_eq!(
            hunk_edit(
                &Doc::new(b"a\n".to_vec(), b"b\n".to_vec()).unwrap().shown,
                1,
                true,
                false
            ),
            None
        );
    }

    #[test]
    fn lines_are_gits_without_their_breaks() {
        let l = Lines::new(b"\xEF\xBB\xBFa\r\nb\nc");
        assert_eq!(l.len(), 3);
        assert_eq!((l.line(0), l.line(1), l.line(2), l.line(3)), ("a", "b", "c", ""));
        assert_eq!(Lines::new(b"a\n").len(), 1);
        assert_eq!(Lines::new(b"").len(), 0);
        assert_eq!(Lines::new(b"\n\n").len(), 2);
        assert_eq!(Lines::new(b"a\xFFb\n").line(0), "a\u{FFFD}b");
    }

    #[test]
    fn side_by_side_pairs_changes_and_fills_the_shorter_side() {
        let s = |l: usize, r: usize| (Some(l), Some(r), None);
        // b → B, X added after c, e deleted.
        let got = rows("a\nb\nc\nd\ne\nf\n", "a\nB\nc\nX\nd\nf\n", false);
        assert_eq!(
            got,
            [
                s(0, 0),
                (Some(1), Some(1), Some(0)),
                s(2, 2),
                (None, Some(3), Some(1)),
                s(3, 4),
                (Some(4), None, Some(2)),
                s(5, 5),
            ]
        );
        // Two lines became three: paired, then one added against filler.
        let got = rows("a\nb\nc\nz\n", "a\nB\nC\nD\nz\n", false);
        assert_eq!(
            got,
            [
                s(0, 0),
                (Some(1), Some(1), Some(0)),
                (Some(2), Some(2), Some(0)),
                (None, Some(3), Some(0)),
                s(3, 4),
            ]
        );
        let kinds: Vec<Kind> = Doc::new("a\nb\nc\nz\n".into(), "a\nB\nC\nD\nz\n".into())
            .unwrap()
            .split
            .rows
            .iter()
            .map(Row::kind)
            .collect();
        assert_eq!(
            kinds,
            [Kind::Same, Kind::Changed, Kind::Changed, Kind::Added, Kind::Same]
        );
    }

    #[test]
    fn inline_puts_old_lines_above_new_ones() {
        let got = rows("a\nb\nc\nz\n", "a\nB\nC\nD\nz\n", true);
        assert_eq!(
            got,
            [
                (Some(0), Some(0), None),
                (Some(1), None, Some(0)),
                (Some(2), None, Some(0)),
                (None, Some(1), Some(0)),
                (None, Some(2), Some(0)),
                (None, Some(3), Some(0)),
                (Some(3), Some(4), None),
            ]
        );
    }

    #[test]
    fn whole_file_additions_and_deletions() {
        assert_eq!(
            rows("", "a\nb\n", false),
            [(None, Some(0), Some(0)), (None, Some(1), Some(0))]
        );
        assert_eq!(rows("a\n", "", true), [(Some(0), None, Some(0))]);
        assert_eq!(rows("", "", false), []);
        // No final line break on one side only: the last line changed.
        assert_eq!(
            rows("a\nb", "a\nb\n", false),
            [(Some(0), Some(0), None), (Some(1), Some(1), Some(0))]
        );
        assert!(Doc::new(b"a\0b".to_vec(), b"c".to_vec()).unwrap().binary);
    }

    #[test]
    fn every_row_once_on_random_texts() {
        // Each side's lines appear once each, in order, in both layouts; hunk starts are the
        // first row of each hunk.
        let mut seed = 7u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..200 {
            let mut text = |n: u64| -> String { (0..next() % n).map(|_| format!("{}\n", next() % 4)).collect() };
            let (old, new) = (text(12), text(12));
            let doc = Doc::new(old.clone().into(), new.clone().into()).unwrap();
            for inline in [false, true] {
                let a = doc.aligned(inline);
                let left: Vec<usize> = a.rows.iter().filter_map(|r| r.left).collect();
                let right: Vec<usize> = a.rows.iter().filter_map(|r| r.right).collect();
                assert_eq!(left, (0..doc.left.len()).collect::<Vec<_>>(), "{old:?} {new:?}");
                assert_eq!(right, (0..doc.right.len()).collect::<Vec<_>>(), "{old:?} {new:?}");
                for (k, &s) in a.starts.iter().enumerate() {
                    assert_eq!(a.rows[s].hunk, Some(k));
                    assert!(s == 0 || a.rows[s - 1].hunk != Some(k));
                }
                // Unchanged rows show equal lines.
                for r in a.rows.iter().filter(|r| r.kind() == Kind::Same) {
                    assert_eq!(doc.left.line(r.left.unwrap()), doc.right.line(r.right.unwrap()));
                }
            }
        }
    }

    #[test]
    fn steps_wrap_and_previous_goes_to_a_hunks_start() {
        let doc = Doc::new("a\nb\nc\nd\ne\nf\n".into(), "a\nB\nc\nd\nE\nf\n".into()).unwrap();
        let a = &doc.split;
        assert_eq!(a.starts, [1, 4]);
        assert_eq!(a.step(0, true), Some(0));
        assert_eq!(a.step(1, true), Some(1));
        assert_eq!(a.step(4, true), Some(0), "wraps");
        assert_eq!(a.step(4, false), Some(0));
        assert_eq!(a.step(1, false), Some(1), "wraps back");
        assert_eq!(a.step(5, false), Some(1));
        assert_eq!(Aligned::default().step(0, true), None);
    }

    #[test]
    fn changed_parts_drop_the_common_ends() {
        assert_eq!(changed_parts("let x = 1;", "let x = 22;"), (8..9, 8..10));
        assert_eq!(changed_parts("same", "same"), (4..4, 4..4));
        assert_eq!(changed_parts("é1é", "é2é"), (2..3, 2..3));
        assert_eq!(changed_parts("ab", "b"), (0..1, 0..0));
    }

    #[test]
    fn a_tab_maps_its_cursor_to_file_lines_and_back() {
        // "b" removed, "d" changed, "f" removed at the end.
        let doc = || Doc::new("a\nb\nc\nd\ne\nf\n".into(), "a\nc\nD\ne\n".into()).unwrap();
        let mut t = DiffTab::new(1, "/r/f.txt".into(), Pair::UNSTAGED);
        assert_eq!(t.cursor_line(), 0, "nothing loaded");
        // Asked for before the first load: that line's row, not the first change.
        t.go_to_line(2);
        let g = t.begin(None);
        assert!(t.finish(g, Ok(doc())));
        assert_eq!(t.rows()[t.cursor].right, Some(2));
        assert_eq!(t.cursor_line(), 2);
        for inline in [false, true] {
            t.set_layout(inline);
            let rows = t.rows().to_vec();
            let removed_b = rows
                .iter()
                .position(|r| r.left == Some(1) && r.right.is_none())
                .unwrap();
            t.cursor = removed_b;
            assert_eq!(t.cursor_line(), 1, "a removed line: where it was, the next line");
            t.cursor = rows.len() - 1;
            assert_eq!(rows[t.cursor].right, None, "the removed last line");
            assert_eq!(t.cursor_line(), 4, "below the last line");
            t.go_to_line(3);
            assert_eq!(rows[t.cursor].right, Some(3));
        }
    }

    #[test]
    fn a_tab_follows_its_line_through_reloads_and_layouts() {
        let mut t = DiffTab::new(1, "/r/f.txt".into(), Pair::UNSTAGED);
        assert_eq!(t.want(None), Want::Now);
        let g = t.begin(None);
        assert_eq!(t.want(None), Want::Nothing, "running");
        assert!(!t.finish(g + 1, Ok(Doc::default())), "another load's result");
        let doc = Doc::new("a\nb\nc\nd\n".into(), "a\nB\nC\nc\nd\n".into()).unwrap();
        assert!(t.finish(g, Ok(doc)));
        assert_eq!(t.cursor, 1, "opens at the first change");
        assert_eq!(t.title(), "f.txt (Working Tree)");
        // A buffer opened: at once; edited: later.
        assert_eq!(t.want(None), Want::Nothing);
        assert_eq!(t.want(Some((3, 1))), Want::Now);
        t.begin(Some((3, 1)));
        t.running = None;
        assert_eq!(t.want(Some((3, 2))), Want::Later);
        t.mark_stale();
        assert_eq!(t.want(Some((3, 1))), Want::Now);
        // On a change's first row: on its first row in the other layout too.
        assert_eq!((t.cursor, t.rows()[1].right), (1, Some(1)));
        t.set_layout(true);
        assert_eq!(
            (t.cursor, t.rows()[t.cursor].left),
            (1, Some(1)),
            "the change's `-` row"
        );
        t.set_layout(false);
        assert_eq!(t.cursor, 1);
        // The cursor on right line 4 ("d") stays on it in the other layout.
        t.cursor = 4;
        t.set_layout(true);
        assert_eq!((t.cursor, t.rows()[t.cursor].right), (5, Some(4)));
        t.set_layout(false);
        assert_eq!(t.cursor, 4);
        // And through a reload where the change above it went away.
        let g = t.begin(None);
        assert!(t.finish(
            g,
            Ok(Doc::new("a\nB\nC\nc\nd\n".into(), "a\nB\nC\nc\nd\n".into()).unwrap())
        ));
        assert_eq!(t.rows()[t.cursor].right, Some(4));
        // A pair without a live side ignores the buffer.
        let t = DiffTab::new(2, "/r/f.txt".into(), Pair::STAGED);
        assert_eq!(t.title(), "f.txt (Index)");
        assert_eq!(
            DiffTab::new(3, "/r/f.txt".into(), Pair::SAVED).title(),
            "f.txt (On Disk ↔ Yours)"
        );
    }

    #[test]
    fn a_history_entry_against_the_buffer() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let rel = Path::new("a.txt");
        history::record(&root, rel, b"\xEF\xBB\xBFold\n", &Default::default()).unwrap();
        let entry = &history::entries(&root, rel).unwrap()[0];
        let pair = Pair::history(entry.snapshot());
        assert_eq!(pair.snapshot(), Some(entry.snapshot()));
        assert_eq!(pair.staging(), None);
        assert!(!pair.needs_repo());
        assert_eq!(pair.tab_title("a.txt"), "a.txt (History: just now)");
        let job = |live: Option<&str>| Job {
            repo: None,
            root: root.clone(),
            path: root.join(rel),
            pair,
            live: live.map(|t| (Rope::from_str(t), false)),
            language: None,
            syntax_max_bytes: crate::syntax::DEFAULT_MAX_BYTES,
            replace: None,
            conflict: None,
            left_path: None,
            anchors: Vec::new(),
            prev: None,
            compare: None,
        };
        let doc = load(job(Some("new\n"))).unwrap();
        assert_eq!((doc.left.line(0), doc.right.line(0)), ("old", "new"));
        // Not open: the file on disk (none: empty).
        assert_eq!(load(job(None)).unwrap().right.len(), 0);
        std::fs::write(root.join(rel), "disk\n").unwrap();
        assert_eq!(load(job(None)).unwrap().right.line(0), "disk");
        let gone = Pair::history(Snapshot { time: 1, hash: 1 });
        assert!(
            load(Job {
                pair: gone,
                ..job(Some("x"))
            })
            .unwrap_err()
            .contains("gone")
        );
    }

    /// The replace preview: the buffer (else the disk) against it with the replace applied;
    /// read only, no staging, titled as VS Code's; without a replace both sides are the same.
    #[test]
    fn replace_preview_side() {
        use crate::workspace_search::{Query, Results, matcher};

        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        std::fs::write(root.join("a.txt"), "foo1\nkeep\nfoo2\n").unwrap();
        let pair = Pair::REPLACE;
        assert_eq!(pair.staging(), None);
        assert!(!pair.needs_repo() && pair.live());
        assert_eq!(pair.tab_title("a.txt"), "a.txt ↔ a.txt (Replace Preview)");
        assert_eq!(pair.titles(), ("Current".into(), "Replace Preview".into()));
        let query = Query {
            pattern: r"foo(\d)".into(),
            options: crate::search::Options {
                regex: true,
                ..Default::default()
            },
            ..Query::default()
        };
        let mut results = Results::new(1, query.clone());
        results.matcher = Some(matcher(&query).unwrap());
        let replace = results.file_replace(Path::new("a.txt"), "bar$1").map(Arc::new);
        let job = |live: Option<&str>, replace: Option<Arc<FileReplace>>| Job {
            repo: None,
            root: root.clone(),
            path: root.join("a.txt"),
            pair,
            live: live.map(|t| (Rope::from_str(t), false)),
            language: None,
            syntax_max_bytes: crate::syntax::DEFAULT_MAX_BYTES,
            replace,
            conflict: None,
            left_path: None,
            anchors: Vec::new(),
            prev: None,
            compare: None,
        };
        let lines = |l: &Lines| (0..l.len()).map(|i| l.line(i).to_string()).collect::<Vec<_>>();
        let doc = load(job(None, replace.clone())).unwrap();
        assert_eq!(lines(&doc.left), ["foo1", "keep", "foo2"]);
        assert_eq!(lines(&doc.right), ["bar1", "keep", "bar2"]);
        assert_eq!(doc.hunks.len(), 2);
        let doc = load(job(Some("foo3\n"), replace)).unwrap();
        assert_eq!(
            (lines(&doc.left), lines(&doc.right)),
            (vec!["foo3".into()], vec!["bar3".into()])
        );
        let doc = load(job(None, None)).unwrap();
        assert!(doc.hunks.is_empty());
    }

    /// Compare Current Conflict: two in-memory blocks titled Current / Incoming, read only, no
    /// staging and no repository; the tab keeps its own blocks (one per conflict).
    #[test]
    fn conflict_compare_side() {
        let pair = Pair::conflict();
        assert_eq!(pair.staging(), None);
        assert!(!pair.needs_repo() && !pair.live());
        assert_eq!(pair.tab_title("a.txt"), "a.txt (Current ↔ Incoming)");
        assert_eq!(pair.titles(), ("Current".into(), "Incoming".into()));
        let dir = tempfile::tempdir().unwrap();
        // Nothing is read from the path.
        let path = dir.path().join("a.txt");
        let job = |conflict| Job {
            repo: None,
            root: dir.path().to_path_buf(),
            path: path.clone(),
            pair,
            live: None,
            language: None,
            syntax_max_bytes: crate::syntax::DEFAULT_MAX_BYTES,
            replace: None,
            conflict,
            left_path: None,
            anchors: Vec::new(),
            prev: None,
            compare: None,
        };
        let doc = load(job(Some((b"ours\n".to_vec(), b"theirs\n".to_vec())))).unwrap();
        assert_eq!((doc.left.line(0), doc.right.line(0)), ("ours", "theirs"));
        assert_eq!(doc.hunks.len(), 1);
        assert!(load(job(None)).unwrap_err().contains("no conflict"));
        let t = DiffTab::conflict(1, path.clone(), b"a\n".to_vec(), b"b\n".to_vec());
        assert_eq!(t.pair, pair);
        assert_eq!(t.title(), "a.txt (Current ↔ Incoming)");
        assert_eq!(
            t.conflict.as_ref().map(|(a, b)| (a.as_slice(), b.as_slice())),
            Some((&b"a\n"[..], &b"b\n"[..]))
        );
        assert_eq!(t.copy(2).conflict, t.conflict);
    }

    /// Each side's spans as (text, key) pairs, line by line.
    fn coloured(lines: &Lines) -> Vec<(usize, String, &'static str)> {
        let mut out = Vec::new();
        for i in 0..lines.len() {
            let (start, line) = (lines.start(i), lines.line(i));
            for sp in &lines.spans()[lines.first_span(i)..] {
                if sp.start.0 >= start + line.len() {
                    break;
                }
                let (a, b) = (sp.start.0.max(start) - start, (sp.end.0 - start).min(line.len()));
                out.push((i, line[a..b].to_string(), sp.highlight.key()));
            }
        }
        out
    }

    #[test]
    fn both_sides_are_coloured_from_their_whole_text() {
        let old = "fn a() {}\n/* one\ntwo */\n";
        let new = "\u{FEFF}fn a() {}\r\n/* one\r\nthree */\r\nlet x = 1;\r\n";
        let mut doc = Doc::new(old.into(), new.into()).unwrap();
        doc.highlight(Some(Language::Rust), crate::syntax::DEFAULT_MAX_BYTES);
        let left = coloured(&doc.left);
        assert!(left.contains(&(0, "fn".into(), "keyword")), "{left:?}");
        // A comment over two lines colours both, each clipped to its line.
        assert!(left.contains(&(1, "/* one".into(), "comment")), "{left:?}");
        assert!(left.contains(&(2, "two */".into(), "comment")), "{left:?}");
        // The BOM dropped and `\r\n` lines: offsets still match the text as shown.
        let right = coloured(&doc.right);
        assert!(right.contains(&(0, "fn".into(), "keyword")), "{right:?}");
        assert!(right.contains(&(2, "three */".into(), "comment")), "{right:?}");
        assert!(right.contains(&(3, "let".into(), "keyword")), "{right:?}");
    }

    #[test]
    fn a_commit_pair_reads_a_commits_blob() {
        use crate::git::test_repo::{git, init};
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        init(&root);
        std::fs::write(root.join("a.txt"), "one\n").unwrap();
        std::fs::write(root.join("gone.txt"), "gone\n").unwrap();
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "one"]);
        let first = git(&root, &["rev-parse", "HEAD"]).trim().to_string();
        std::fs::write(root.join("a.txt"), "one\ntwo\n").unwrap();
        std::fs::remove_file(root.join("gone.txt")).unwrap();
        std::fs::write(root.join("bin.dat"), b"\x00\x01").unwrap();
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "two"]);
        let second = git(&root, &["rev-parse", "HEAD"]).trim().to_string();
        let id = |s: &str| Oid::from_str(s).unwrap();
        let repo = Repo::discover(&root).unwrap();
        let job = |pair, path: &str| Job {
            repo: Some(repo.clone()),
            root: root.clone(),
            path: root.join(path),
            pair,
            live: None,
            language: None,
            syntax_max_bytes: crate::syntax::DEFAULT_MAX_BYTES,
            replace: None,
            conflict: None,
            left_path: None,
            anchors: Vec::new(),
            prev: None,
            compare: None,
        };
        let pair = Pair::commit(id(&second), Some(id(&first)));
        assert_eq!(pair.staging(), None);
        assert!(pair.needs_repo() && !pair.live());
        assert_eq!(pair.tab_title("a.txt"), format!("a.txt ({})", &second[..7]));
        assert_eq!(pair.left.title(), &first[..7]);
        assert_eq!(pair.right.title(), &second[..7]);
        let doc = load(job(pair, "a.txt")).unwrap();
        assert_eq!((doc.left.line(0), doc.right.line(0)), ("one", "one"));
        assert_eq!(doc.right.line(1), "two");
        // A root commit's left side is the empty tree.
        let root_pair = Pair::commit(id(&first), None);
        assert_eq!(root_pair.left, Text::Empty);
        assert_eq!(root_pair.tab_title("a.txt"), format!("a.txt ({})", &first[..7]));
        let doc = load(job(root_pair, "a.txt")).unwrap();
        assert_eq!((doc.left.len(), doc.right.line(0)), (0, "one"));
        // A path the commit doesn't have is empty on both sides.
        let doc = load(job(root_pair, "missing.txt")).unwrap();
        assert_eq!((doc.left.len(), doc.right.len()), (0, 0));
        // A path the commit deleted is in the parent's tree only.
        let doc = load(job(pair, "gone.txt")).unwrap();
        assert_eq!((doc.left.line(0), doc.right.len()), ("gone", 0));
        // A binary blob reads raw: the diff is binary.
        let doc = load(job(pair, "bin.dat")).unwrap();
        assert!(doc.binary);
    }

    #[test]
    fn plain_when_too_large_binary_or_without_a_grammar() {
        let text = "fn a() {}\n";
        let plain = |language, max| {
            let mut doc = Doc::new(text.into(), text.into()).unwrap();
            doc.highlight(language, max);
            doc.left.spans().is_empty() && doc.right.spans().is_empty()
        };
        assert!(!plain(Some(Language::Rust), text.len()));
        assert!(plain(Some(Language::Rust), text.len() - 1));
        assert!(plain(Some(Language::Rust), 0));
        assert!(plain(Some(Language::PlainText), 1 << 20));
        // `None`: the shebang decides.
        assert!(plain(None, 1 << 20));
        let mut doc = Doc::new("#!/bin/sh\necho hi\n".into(), b"#!/bin/sh\n".to_vec()).unwrap();
        doc.highlight(None, 1 << 20);
        assert!(!doc.left.spans().is_empty());
        let mut doc = Doc::new(b"fn\0".to_vec(), text.into()).unwrap();
        doc.highlight(Some(Language::Rust), 1 << 20);
        assert!(doc.binary && doc.right.spans().is_empty());
    }

    fn rust(old: &str, new: &str) -> Doc {
        let mut doc = Doc::new(old.into(), new.into()).unwrap();
        doc.highlight(Some(Language::Rust), crate::syntax::DEFAULT_MAX_BYTES);
        doc
    }

    #[test]
    fn a_patched_line_guesses_its_colours_from_the_caret() {
        let text = "fn foo() {}\nlet s = \"ab\";\n// end\n";
        let mut doc = rust(text, text);
        // A word typed at the end of a word takes its colour; the rest of the text shifts.
        assert!(doc.patch(true, 0, "fn fooxy() {}"));
        let right = coloured(&doc.right);
        let foo = right.iter().find(|c| c.0 == 0 && c.1.starts_with("foo")).unwrap();
        assert_eq!(foo.1, "fooxy", "{right:?}");
        assert!(right.contains(&(0, "fn".into(), "keyword")), "{right:?}");
        assert_eq!(doc.right.colours(), Colours::Guessed);
        // Inside a string any character is the string's; a break character makes them stale.
        assert!(doc.patch(true, 1, "let s = \"a, b\";"));
        let right = coloured(&doc.right);
        assert!(
            right.iter().any(|c| c.0 == 1 && c.1 == "\"a, b\"" && c.2 == "string"),
            "{right:?}"
        );
        assert!(right.contains(&(2, "// end".into(), "comment")), "{right:?}");
        assert_eq!(doc.right.colours(), Colours::Stale);
        // The left side is untouched; the edited rows draw as changed.
        assert_eq!(doc.left.colours(), Colours::Exact);
        assert_eq!(doc.right.line(1), "let s = \"a, b\";");
        let rows = doc.split.rows.clone();
        assert_eq!(doc.kind(&rows[0]), Kind::Changed);
        assert_eq!(doc.kind(&rows[2]), Kind::Same);
        // A line break isn't a one-line edit.
        assert!(!doc.patch(true, 0, "fn\n"));
    }

    #[test]
    fn deleting_keeps_the_colours_of_what_is_left() {
        let text = "fn foobar() {}\n";
        let mut doc = rust(text, text);
        assert!(doc.patch(true, 0, "fn foo() {}"));
        let right = coloured(&doc.right);
        assert!(right.iter().any(|c| c.1 == "foo"), "{right:?}");
        assert!(right.contains(&(0, "fn".into(), "keyword")), "{right:?}");
        assert_eq!(doc.right.colours(), Colours::Guessed);
        assert!(doc.patch(true, 0, "fn () {}"));
        assert!(!coloured(&doc.right).iter().any(|c| c.1.is_empty()));
    }

    #[test]
    fn a_reload_keeps_colours_unless_stale() {
        let text = "fn foo() {}\n";
        let mut shown = rust(text, text);
        // Only words typed: the guess stays (no parse); the unchanged left keeps its colours.
        shown.patch(true, 0, "fn fooxy() {}");
        let guessed = shown.right.spans().to_vec();
        let mut doc = Doc::new(text.into(), "fn fooxy() {}\n".into()).unwrap();
        doc.highlight_from(Some(Language::Rust), crate::syntax::DEFAULT_MAX_BYTES, Some(&shown));
        assert_eq!(doc.right.spans(), &guessed[..]);
        assert_eq!(doc.right.colours(), Colours::Guessed);
        assert_eq!(doc.left.spans(), shown.left.spans());
        // A break character typed: that side is parsed again.
        shown.patch(true, 0, "fn fooxy(() {}");
        assert_eq!(shown.right.colours(), Colours::Stale);
        let mut doc = Doc::new(text.into(), "fn fooxy(() {}\n".into()).unwrap();
        doc.highlight_from(Some(Language::Rust), crate::syntax::DEFAULT_MAX_BYTES, Some(&shown));
        assert_eq!(doc.right.colours(), Colours::Exact);
        assert_eq!(doc.right.spans(), rust(text, "fn fooxy(() {}\n").right.spans());
        // Another language: parsed again.
        let mut doc = Doc::new(text.into(), text.into()).unwrap();
        doc.highlight_from(
            Some(Language::Python),
            crate::syntax::DEFAULT_MAX_BYTES,
            Some(&rust(text, text)),
        );
        assert_ne!(doc.left.spans(), rust(text, text).left.spans());
    }

    /// `fit` picks the layout from the width and scrolls the cursor into the body (the frame
    /// less its header row).
    #[test]
    fn fit_picks_the_layout_and_scrolls_to_the_cursor() {
        let text: String = (0..60).map(|i| format!("line {i}\n")).collect();
        let changed = text.replace("line 40", "LINE 40");
        let mut t = DiffTab::new(1, "/r/f.txt".into(), Pair::UNSTAGED);
        let g = t.begin(None);
        assert!(t.finish(g, Ok(Doc::new(text.into(), changed.into()).unwrap())));
        assert!(!t.fit(SIDE_BY_SIDE_MIN, 11, 4), "wide enough: side by side");
        assert!(t.fit(SIDE_BY_SIDE_MIN - 1, 11, 8), "narrow: inline");
        assert_eq!(t.tab_width, 8);
        t.cursor = 40;
        t.fit(SIDE_BY_SIDE_MIN - 1, 11, 8);
        assert!(t.top <= 40 && 40 < t.top + 10, "the cursor is in the 10 body rows");
    }
}
