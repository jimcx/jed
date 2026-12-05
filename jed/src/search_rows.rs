//! The Search view's content as a neutral model: the header (toggles, inputs, messages, summary)
//! and each visible result row split into the pieces it shows (a file's name, folder and count; a
//! line's plain, matched, struck and replacing text), without any frontend's styling or fitting.
//! `ui::search` paints it as cells and `jed-gui` as native rows.

use crate::explorer_rows::FieldText;
use crate::field::TextField;
use crate::search::{Matcher, Replacement};
use crate::search_view::{self, Input, Preview, Row, RowKey};
use crate::workspace_search::{FileMatches, Results};

/// The toggles' labels: case, whole word, regex, and files `.gitignore` leaves out.
pub const TOGGLES: [&str; 4] = ["Aa", "ab", ".*", "Ig"];
/// The Replace All button beside the replace input, and a hovered row's replace button.
pub const REPLACE_ALL: &str = "⇄ All";
pub const REPLACE_ROW: &str = "⇄";
/// Cells a result line is indented by.
pub const LINE_INDENT: u16 = 3;

/// What a piece of a result line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PieceKind {
    Plain,
    /// A match.
    Matched,
    /// A match about to be replaced (struck through).
    Removed,
    /// What replaces the match before it.
    Inserted,
}

/// A line preview's text in pieces: plain text, a match, or (with `replacements`, one per match)
/// the match struck then its replacement.
pub fn pieces<'a>(p: &'a Preview, replacements: Option<&'a [String]>) -> Vec<(&'a str, PieceKind)> {
    let mut out = Vec::new();
    let mut at = 0;
    for (k, r) in p.ranges.iter().enumerate() {
        if r.start < at {
            continue;
        }
        out.push((&p.text[at..r.start], PieceKind::Plain));
        match replacements {
            Some(reps) => {
                out.push((&p.text[r.start..r.end], PieceKind::Removed));
                out.push((&reps[k], PieceKind::Inserted));
            }
            None => out.push((&p.text[r.start..r.end], PieceKind::Matched)),
        }
        at = r.end;
    }
    out.push((&p.text[at..], PieceKind::Plain));
    out
}

/// The header's two lines under the inputs: the summary (`summary`, or "Searching…" while a search
/// is about to start) and the truncation note, for `results` (`None` while there are none or the
/// query failed). Shared by both frontends.
pub fn status_lines(results: Option<&Results>, pending: bool) -> (Option<String>, Option<String>) {
    match results {
        Some(r) if !r.query.pattern.is_empty() || pending => {
            let note = r.truncated.then(|| {
                format!(
                    "Results truncated at {} matches",
                    thousands(crate::workspace_search::MAX_MATCHES)
                )
            });
            (Some(summary(r, pending)), note)
        }
        None if pending => (Some("Searching…".to_string()), None),
        _ => (None, None),
    }
}

/// "12 results in 3 files", "No results found", with "Searching…" while running or about to.
pub fn summary(r: &Results, pending: bool) -> String {
    let plural = |n: usize, word: &str| format!("{} {word}{}", thousands(n), if n == 1 { "" } else { "s" });
    let counts = format!("{} in {}", plural(r.total, "result"), plural(r.files.len(), "file"));
    match (r.done && !pending, r.total) {
        (true, 0) => "No results found".into(),
        (true, _) => counts,
        (false, 0) => "Searching…".into(),
        (false, _) => format!("Searching… {counts}"),
    }
}

/// 1234567 → "1,234,567".
pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A file row's name and folder.
pub fn file_text(file: &FileMatches) -> (String, String) {
    let name = file
        .path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let dir = file.path.parent().map_or_else(String::new, |d| d.display().to_string());
    (name, dir)
}

/// What a result row is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchRowKind {
    File {
        collapsed: bool,
        name: String,
        /// The folder, relative to the root (empty at its top).
        dir: String,
        /// The match count, with thousands separators.
        count: String,
    },
    Line {
        /// Text was cut off before the first piece (drawn as "…").
        cut: bool,
        pieces: Vec<(String, PieceKind)>,
    },
}

/// One visible result row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRow {
    pub key: RowKey,
    pub selected: bool,
    /// The pointer is over it: its `×` (and, while replacing, `⇄`) shows.
    pub hovered: bool,
    pub kind: SearchRowKind,
}

/// What the Search view shows, in `list_rows` result rows under its header.
#[derive(Debug, Clone, PartialEq)]
pub struct SideSearch {
    pub replacing: bool,
    pub details: bool,
    /// The toggles' states, as `TOGGLES`.
    pub toggles: [bool; 4],
    /// The `…` button is lit (the details show, or hidden ones still filter).
    pub details_lit: bool,
    pub query: FieldText,
    pub replace: FieldText,
    pub include: FieldText,
    pub exclude: FieldText,
    /// The input that has the keys while the list doesn't.
    pub input: Input,
    /// The side panel has the keyboard.
    pub focused: bool,
    /// The results list (not an input) has the keys.
    pub list_focused: bool,
    /// An invalid regex or glob's message.
    pub error: Option<String>,
    pub summary: Option<String>,
    /// The truncation note.
    pub warning: Option<String>,
    /// Rows the list has (the body minus the header's).
    pub list_rows: usize,
    /// All the list's rows.
    pub count: usize,
    pub scroll: usize,
    /// The fraction of a row the first is scrolled up (a pixel wheel); `rows` has one more.
    pub frac: f32,
    pub rows: Vec<SearchRow>,
}

impl SideSearch {
    /// The header's rows: the query, the replace input, the details' two inputs, then each
    /// message that shows.
    pub fn header_rows(replacing: bool, details: bool, error: bool, summary: bool, warning: bool) -> usize {
        1 + usize::from(replacing)
            + 2 * usize::from(details)
            + usize::from(error)
            + usize::from(summary)
            + usize::from(warning)
    }
}

/// A `TextField` as the neutral field model.
pub fn field_text(f: &TextField) -> FieldText {
    FieldText {
        text: f.text.clone(),
        cursor: f.cursor,
        selection: f.selection(),
    }
}

/// The result rows from `top` (`height` of them), a line's text whole (the GUI clips it in its
/// UI font) and, with `replace`, shown struck with its replacement (computed for these rows only).
pub fn result_rows(
    results: &Results,
    top: usize,
    height: usize,
    selected: Option<usize>,
    hover: Option<&RowKey>,
    replace: Option<(&Matcher, &Replacement)>,
) -> Vec<SearchRow> {
    search_view::rows(results, top, height)
        .iter()
        .enumerate()
        .map(|(i, shown)| {
            let key = shown.key();
            let kind = match shown.row() {
                Row::File(file) => {
                    let (name, dir) = file_text(file);
                    SearchRowKind::File {
                        collapsed: file.collapsed,
                        name,
                        dir,
                        count: thousands(file.count()),
                    }
                }
                Row::Line(m) => {
                    let p = search_view::preview(m, usize::MAX);
                    let reps = replace.map(|(matcher, with)| search_view::replacements(m, &p, matcher, with));
                    let pieces = pieces(&p, reps.as_deref())
                        .into_iter()
                        .map(|(t, k)| (t.to_string(), k))
                        .collect();
                    SearchRowKind::Line { cut: p.cut, pieces }
                }
            };
            SearchRow {
                selected: selected == Some(top + i),
                hovered: hover == Some(&key),
                key,
                kind,
            }
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;
    use crate::workspace_search::LineMatch;

    #[test]
    fn thousands_groups_digits() {
        assert_eq!(thousands(7), "7");
        assert_eq!(thousands(1234567), "1,234,567");
    }

    #[test]
    fn pieces_split_a_line_at_its_matches() {
        let m = LineMatch {
            line: 0,
            ranges: vec![4..7],
            text: "let foo = 1".into(),
            text_start: 0,
        };
        let p = search_view::preview(&m, 40);
        assert_eq!(
            pieces(&p, None),
            [
                ("let ", PieceKind::Plain),
                ("foo", PieceKind::Matched),
                (" = 1", PieceKind::Plain)
            ]
        );
        let reps = vec!["bar".to_string()];
        assert_eq!(
            pieces(&p, Some(&reps)),
            [
                ("let ", PieceKind::Plain),
                ("foo", PieceKind::Removed),
                ("bar", PieceKind::Inserted),
                (" = 1", PieceKind::Plain)
            ]
        );
    }

    #[test]
    fn the_header_counts_its_rows() {
        assert_eq!(SideSearch::header_rows(false, false, false, false, false), 1);
        assert_eq!(SideSearch::header_rows(true, true, true, true, true), 7);
    }
}
