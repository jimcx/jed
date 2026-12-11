//! A field's query history (no app state, no drawing): the Search view's query and the find
//! widget's find input step through their last `MAX` committed queries with Up / Down.
//!
//! Entries are newest first, without duplicates (a repeated query moves to the front); empty
//! queries aren't kept. `record` is called on commit (Enter, opening a result, leaving the
//! field), never per debounced keystroke. Browsing: `older(current)` starts it (remembering
//! `current` as the draft) and goes one entry back; `newer` goes forward and, past the newest
//! entry, returns the draft and ends browsing. Any edit of the field calls `reset`.

/// The most entries kept.
pub const MAX: usize = 50;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct QueryHistory {
    /// Newest first.
    entries: Vec<String>,
    /// The entry shown while browsing.
    cursor: Option<usize>,
    /// What was typed before browsing started.
    draft: String,
}

impl QueryHistory {
    /// A history holding `entries` (newest first; duplicates and empties dropped, cut to `MAX`).
    pub fn from_entries(entries: Vec<String>) -> QueryHistory {
        let mut h = QueryHistory::default();
        for e in entries.into_iter().rev() {
            h.record(&e);
        }
        h
    }

    /// The entries, newest first.
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Whether Up / Down are showing an entry (or the draft is waiting to be restored).
    pub fn browsing(&self) -> bool {
        self.cursor.is_some()
    }

    /// Commits `query`: it becomes the newest entry. Empty queries are ignored. Ends browsing.
    pub fn record(&mut self, query: &str) {
        self.reset();
        if query.is_empty() {
            return;
        }
        if let Some(i) = self.entries.iter().position(|e| e == query) {
            self.entries.remove(i);
        }
        self.entries.insert(0, query.to_string());
        self.entries.truncate(MAX);
    }

    /// Up: the next older entry, starting to browse from `current` (kept as the draft). `None`
    /// at the oldest entry, or with no entries.
    pub fn older(&mut self, current: &str) -> Option<&str> {
        let next = match self.cursor {
            None if self.entries.is_empty() => return None,
            None => {
                self.draft = current.to_string();
                0
            }
            Some(i) if i + 1 < self.entries.len() => i + 1,
            Some(_) => return None,
        };
        self.cursor = Some(next);
        Some(&self.entries[next])
    }

    /// Down: the next newer entry; past the newest, the draft (and browsing ends). `None` when
    /// not browsing.
    pub fn newer(&mut self) -> Option<&str> {
        match self.cursor? {
            0 => {
                self.cursor = None;
                Some(&self.draft)
            }
            i => {
                self.cursor = Some(i - 1);
                Some(&self.entries[i - 1])
            }
        }
    }

    /// Ends browsing (the field was edited).
    pub fn reset(&mut self) {
        self.cursor = None;
        self.draft.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_newest_first_without_duplicates() {
        let mut h = QueryHistory::default();
        for q in ["a", "b", "c", "a", ""] {
            h.record(q);
        }
        assert_eq!(h.entries(), ["a", "c", "b"]);
    }

    #[test]
    fn caps_at_max() {
        let mut h = QueryHistory::default();
        for i in 0..MAX + 10 {
            h.record(&format!("q{i}"));
        }
        assert_eq!(h.entries().len(), MAX);
        assert_eq!(h.entries()[0], format!("q{}", MAX + 9));
        assert_eq!(h.entries()[MAX - 1], "q10");
    }

    #[test]
    fn browses_back_and_forth_to_the_draft() {
        let mut h = QueryHistory::from_entries(vec!["new".into(), "old".into()]);
        assert_eq!(h.newer(), None);
        assert_eq!(h.older("dra"), Some("new"));
        assert_eq!(h.older("ignored"), Some("old"));
        assert_eq!(h.older("x"), None);
        assert_eq!(h.newer(), Some("new"));
        assert_eq!(h.newer(), Some("dra"));
        assert!(!h.browsing());
        assert_eq!(h.newer(), None);
    }

    #[test]
    fn empty_history_does_not_browse() {
        let mut h = QueryHistory::default();
        assert_eq!(h.older("x"), None);
        assert!(!h.browsing());
    }

    #[test]
    fn reset_and_record_end_browsing() {
        let mut h = QueryHistory::from_entries(vec!["a".into(), "b".into()]);
        h.older("");
        h.reset();
        assert!(!h.browsing());
        h.older("");
        h.older("");
        h.record("b");
        assert!(!h.browsing());
        assert_eq!(h.entries(), ["b", "a"]);
    }

    #[test]
    fn from_entries_keeps_order_and_cleans() {
        let h = QueryHistory::from_entries(vec!["a".into(), "".into(), "b".into(), "a".into()]);
        assert_eq!(h.entries(), ["a", "b"]);
    }
}
