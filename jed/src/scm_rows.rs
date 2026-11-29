//! The Source Control view's visible rows as a neutral model: what each row shows (a section's
//! title and count, a file's name, folder, letter and colour key, the buttons the hovered or
//! selected row offers) without any frontend's styling or fitting. `ui::scm` paints it as cells
//! and `jed-gui` as native rows.

use crate::git::Change;
use crate::scm::{Row, RowKey, ScmView, Section};

/// The line shown instead of the list when there is no repository.
pub const NO_REPO: &str = "The folder currently open doesn't have a git repository.";
/// The same while the first status is still being read.
pub const READING: &str = "Reading the git status…";
/// The line shown instead of the list when nothing changed.
pub const NO_CHANGES: &str = "No changes in the working tree.";

/// What a row is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScmRowKind {
    Header {
        title: &'static str,
        count: usize,
        collapsed: bool,
    },
    File {
        name: String,
        /// The file's folder, relative to the workspace (empty at its top).
        dir: String,
        letter: char,
        /// The theme key of the change's colour.
        theme_key: &'static str,
        /// Drawn struck through.
        deleted: bool,
    },
}

/// One visible row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScmRow {
    /// The row's index among all rows (the scroll added).
    pub index: usize,
    pub key: RowKey,
    /// Selected, or one of the picked files.
    pub selected: bool,
    pub kind: ScmRowKind,
    /// The `+` / `−` button the row shows (hovered or selected; not an empty section's header):
    /// `Some(true)` unstages.
    pub button: Option<bool>,
    /// The `↶` discard button beside it (Changes only).
    pub discard: bool,
}

/// The rows `top..top + height` of `rows` (`view.rows(status)`), `selected` being
/// `view.selected_row(rows)`.
pub fn scm_rows(view: &ScmView, rows: &[Row], selected: Option<usize>, top: usize, height: usize) -> Vec<ScmRow> {
    rows.iter()
        .enumerate()
        .skip(top)
        .take(height)
        .map(|(index, row)| {
            let key = row.key();
            let is_selected = selected == Some(index) || view.is_picked(&key);
            let hovered = view.hover.as_ref() == Some(&key);
            let show = (is_selected || hovered) && !matches!(row, Row::Header { count: 0, .. });
            let kind = match row {
                Row::Header {
                    section,
                    count,
                    collapsed,
                } => ScmRowKind::Header {
                    title: section.title(),
                    count: *count,
                    collapsed: *collapsed,
                },
                Row::File { entry, change, .. } => {
                    let d = change.decoration();
                    ScmRowKind::File {
                        name: entry
                            .path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        dir: entry.path.parent().map(|p| p.display().to_string()).unwrap_or_default(),
                        letter: d.letter(),
                        theme_key: d.theme_key(),
                        deleted: *change == Change::Deleted,
                    }
                }
            };
            ScmRow {
                index,
                key,
                selected: is_selected,
                kind,
                button: show.then(|| row.section() == Section::Staged),
                discard: show && row.section() == Section::Changes,
            }
        })
        .collect()
}
