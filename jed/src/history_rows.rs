//! The Explorer's File History and Git History sections and Source Control's COMMITS pane as a
//! neutral model: the text each row shows (relative dates, sizes, short ids) without any
//! frontend's styling or fitting. `ui::side` paints the pieces as cells and `jed-gui` as native
//! rows.

use crate::git::log::Commit;
use crate::history::{self, Entry};

/// What a commit row shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitText {
    pub summary: String,
    pub author: String,
    /// The commit time relative to now ("3 days ago").
    pub ago: String,
    pub short: String,
}

/// Which pieces of a commit row's right-hand text fit: the author goes first, then the date, then
/// the whole suffix (see [`CommitText::parts`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommitParts {
    pub author: bool,
    pub ago: bool,
    pub short: bool,
}

/// The summary keeps at least this many cells before the suffix shows.
pub const MIN_SUMMARY: usize = 8;

impl CommitText {
    /// The pieces of `author, ago  short` that fit a row `cols` cells wide next to a summary of
    /// at least `MIN_SUMMARY` cells (measured in display width, as the TUI draws).
    pub fn parts(&self, cols: usize) -> CommitParts {
        use unicode_width::UnicodeWidthStr;
        let (author, ago, short) = (self.author.width(), self.ago.width(), self.short.width());
        let fits = |suffix: usize| cols >= suffix + MIN_SUMMARY + 2;
        let (author_on, ago_on, short_on) = if fits(author + 2 + ago + 2 + short) {
            (true, true, true)
        } else if fits(ago + 2 + short) {
            (false, true, true)
        } else if cols >= short + 4 {
            (false, false, true)
        } else {
            (false, false, false)
        };
        CommitParts {
            author: author_on,
            ago: ago_on,
            short: short_on,
        }
    }

    /// `commit`'s text at `now` (milliseconds since the Unix epoch).
    pub fn new(commit: &Commit, now: u64) -> CommitText {
        CommitText {
            summary: commit.summary.clone(),
            author: commit.author.clone(),
            ago: history::ago((commit.time.max(0) as u64).saturating_mul(1000), now),
            short: commit.short.clone(),
        }
    }
}

/// What a File History row shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryText {
    pub ago: String,
    pub size: String,
    /// The UTC date and time.
    pub date: String,
}

impl EntryText {
    pub fn new(entry: &Entry, now: u64) -> EntryText {
        EntryText {
            ago: history::ago(entry.time, now),
            size: history::size_label(entry.size),
            date: history::utc_label(entry.time),
        }
    }
}

/// The line that replaces an empty list.
pub fn placeholder(loading: bool, error: Option<&str>) -> String {
    if loading {
        READING.to_string()
    } else if let Some(error) = error {
        error.to_string()
    } else {
        "No history".to_string()
    }
}

/// The row under the commits while the walk goes on.
pub const READING: &str = "Reading history…";

/// What one list row shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryCells {
    Commit(CommitText),
    Entry(EntryText),
    /// The "Reading history…" row under the commits.
    Reading,
}

/// One visible row of a history list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    /// The list row (the top added): what `MouseTarget::HistoryRow` / `FileHistoryRow` carry.
    pub index: usize,
    pub selected: bool,
    pub cells: HistoryCells,
}

/// One history section as the GUI draws it: a header row and `height - 1` list rows (none while
/// collapsed). The divider row of `side_sections::split`'s count has no height of its own there
/// (a 1 px line on the header's top edge): its row goes to the list.
#[derive(Debug, Clone, PartialEq)]
pub struct SideHistory {
    pub title: &'static str,
    pub collapsed: bool,
    /// The list has the keyboard (the selection shows in its active colour).
    pub focused: bool,
    /// The rows the section occupies, header included (and the divider's row, given to the list).
    pub height: usize,
    /// The list's first row.
    pub top: usize,
    /// Rows the list has (the "Reading history…" row included).
    pub len: usize,
    /// The fraction of a row the first one is scrolled up (a pixel wheel, `App::list_frac`);
    /// with it `rows` has one more.
    pub frac: f32,
    /// The visible rows (`top..`).
    pub rows: Vec<HistoryRow>,
    /// Shown instead of the rows when the list is empty.
    pub note: Option<String>,
}

impl SideHistory {
    /// The list's rows on screen.
    pub fn list_rows(&self) -> usize {
        if self.collapsed {
            0
        } else {
            self.height.saturating_sub(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_placeholder_prefers_reading_then_the_error() {
        assert_eq!(placeholder(true, Some("boom")), "Reading history…");
        assert_eq!(placeholder(false, Some("boom")), "boom");
        assert_eq!(placeholder(false, None), "No history");
    }

    #[test]
    fn commit_text_dates_are_relative_to_now() {
        let c = Commit {
            id: "a".repeat(40),
            short: "aaaaaaa".into(),
            summary: "Fix it".into(),
            author: "Alice".into(),
            time: 1_000,
        };
        let now = 1_000_000 + 3 * 86_400_000;
        let t = CommitText::new(&c, now);
        assert_eq!(
            (t.summary.as_str(), t.author.as_str(), t.short.as_str()),
            ("Fix it", "Alice", "aaaaaaa")
        );
        assert_eq!(t.ago, history::ago(1_000_000, now));
    }

    #[test]
    fn commit_text_sheds_the_author_then_the_date_as_the_panel_narrows() {
        let c = CommitText {
            summary: "Fix".into(),
            author: "Alice".into(),
            ago: "3d ago".into(),
            short: "abcdef0".into(),
        };
        let parts = |cols: usize| {
            let p = c.parts(cols);
            (p.author, p.ago, p.short)
        };
        // "Alice, 3d ago  abcdef0" is 5 + 2 + 6 + 2 + 7 = 22 cells, plus 8 for the summary and 2.
        assert_eq!(parts(32), (true, true, true));
        assert_eq!(parts(31), (false, true, true));
        assert_eq!(parts(25), (false, true, true));
        assert_eq!(parts(24), (false, false, true));
        assert_eq!(parts(11), (false, false, true));
        assert_eq!(parts(10), (false, false, false));
    }
}
