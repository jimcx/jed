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

impl CommitText {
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

/// One history section as a frontend draws it: a divider row, a header row and `height - 2` list
/// rows (none while collapsed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideHistory {
    pub title: &'static str,
    pub collapsed: bool,
    /// The list has the keyboard (the selection shows in its active colour).
    pub focused: bool,
    /// The rows the section occupies, divider and header included.
    pub height: usize,
    /// The list's first row.
    pub top: usize,
    /// Rows the list has (the "Reading history…" row included).
    pub len: usize,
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
            self.height.saturating_sub(2)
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
}
