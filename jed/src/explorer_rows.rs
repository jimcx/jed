//! The Explorer's visible rows as a neutral model: what each row shows (indent, chevron, name,
//! git colour, selection, a drop shade, the inline rename field) without any frontend's styling.
//! `ui::side` paints it as cells and `jed-gui` as native rows.

use std::ops::Range;
use std::path::Path;

use crate::app::InlineRename;
use crate::explorer::Explorer;
use crate::git::{Decoration, Status};

/// A text field's text, caret and selection: the Explorer's inline rename field over a row's name, the Search view's inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldText {
    pub text: String,
    /// Byte offset of the caret.
    pub cursor: usize,
    /// The selected byte range, if any.
    pub selection: Option<Range<usize>>,
}

/// One visible row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerRow {
    /// The row's index among all rows (what `MouseTarget::ExplorerRow` carries).
    pub index: usize,
    /// Levels below the root's children (0 for them).
    pub depth: usize,
    pub is_dir: bool,
    pub expanded: bool,
    pub name: String,
    pub ignored: bool,
    /// The git colour: a changed file's, or a folder holding changes.
    pub decoration: Option<Decoration>,
    pub selected: bool,
    /// The folder a drag in flight would drop into.
    pub dropping: bool,
    /// Set on the row being renamed.
    pub rename: Option<FieldText>,
}

impl ExplorerRow {
    /// The theme key the name is coloured with, if not the base: its git status's, else the
    /// ignored style.
    pub fn text_key(&self) -> Option<&'static str> {
        match self.decoration {
            Some(d) => Some(d.theme_key()),
            None if self.ignored => Some("explorer.ignored"),
            None => None,
        }
    }

    /// The git letter shown at the right edge: files only.
    pub fn letter(&self) -> Option<char> {
        self.decoration.filter(|_| !self.is_dir).map(Decoration::letter)
    }
}

/// The rows `scroll..scroll + height` of `explorer`.
pub fn explorer_rows(
    explorer: &Explorer,
    git: Option<&Status>,
    rename: Option<&InlineRename>,
    drop: Option<&Path>,
    scroll: usize,
    height: usize,
) -> Vec<ExplorerRow> {
    let first = scroll.min(explorer.row_count());
    explorer
        .visible(scroll, height)
        .into_iter()
        .enumerate()
        .map(|(i, row)| {
            let e = row.entry;
            ExplorerRow {
                index: first + i,
                depth: row.depth,
                is_dir: e.is_dir,
                expanded: e.expanded,
                name: e.name.clone(),
                ignored: e.ignored,
                decoration: git.and_then(|s| s.decoration(&e.path)),
                selected: explorer.selected.as_deref() == Some(e.path.as_path()),
                dropping: drop == Some(e.path.as_path()),
                rename: rename.filter(|r| r.from == e.path).map(|r| FieldText {
                    text: r.field.text.clone(),
                    cursor: r.field.cursor,
                    selection: r.field.selection(),
                }),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(is_dir: bool, ignored: bool, decoration: Option<Decoration>) -> ExplorerRow {
        ExplorerRow {
            index: 0,
            depth: 0,
            is_dir,
            expanded: false,
            name: "x".into(),
            ignored,
            decoration,
            selected: false,
            dropping: false,
            rename: None,
        }
    }

    #[test]
    fn git_colour_wins_over_ignored_and_the_letter_is_for_files() {
        let file = row(false, true, Some(Decoration::Modified));
        assert_eq!(file.text_key(), Some(Decoration::Modified.theme_key()));
        assert_eq!(file.letter(), Some('M'));
        let dir = row(true, false, Some(Decoration::Modified));
        assert_eq!(dir.text_key(), Some(Decoration::Modified.theme_key()));
        assert_eq!(dir.letter(), None, "a folder holding changes has no letter");
        assert_eq!(row(false, true, None).text_key(), Some("explorer.ignored"));
        assert_eq!(row(false, false, None).text_key(), None);
    }
}
