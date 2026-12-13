//! Back / forward navigation (`app.nav`): recording places before jumps and going to them.
//!
//! Recording happens in one place: `nav_begin` takes the active editor's place before each
//! input event (`handle_event`, `test_execute`) and background result (`handle_app_event`),
//! and `nav_end` compares it with the place after. The place before is recorded when the
//! active group or file changed (opening or switching to another file's tab, a file landing
//! from a quick open, closing a tab), when a jump command moved the primary selection at all
//! without an edit (`nav.jump`, set by `open_file` — quick open, Search view / Problems /
//! Locations results, F8, go to definition — go to line and Cmd+Home / End), or, for input
//! only, when the primary cursor moved `MIN_LINES` lines or more without an edit. Go Back /
//! Go Forward themselves (and the arrival of a file they reopened) record nothing
//! (`nav.navigating`). Entries follow edits: `follow_edits` and `apply_reload` map them through
//! each buffer's applied change sets (`History::map`); positions are clamped when used. Diff and
//! hex tabs are places without a position (their file only).

use std::path::PathBuf;

use ropey::Rope;

use super::App;
use super::files::Goto;
use crate::buffer::file::LoadError;
use crate::buffer::pos::{self, ByteIdx};
use crate::group::Tab;
use crate::navigation::{Dir, Entry, HexPlace, History, MIN_LINES, Place, Pos};
use crate::selection::{Selection, Selections};
use crate::view::View;

#[derive(Default)]
pub struct NavState {
    pub history: History,
    /// A jump command ran during this event: a move of any size is recorded.
    jump: bool,
    /// Go Back / Go Forward moved during this event (or a file it reopened arrived).
    navigating: bool,
    /// A file Go Back / Go Forward is reopening, the way it went and the history's index then:
    /// skipped if it's gone from disk.
    pending: Option<(PathBuf, Dir, usize)>,
    /// The hex place of the file that reopening is bringing back (applied when its tab arrives).
    hex_place: Option<(PathBuf, HexPlace)>,
}

/// The active editor's place before an event.
pub(super) struct Here {
    entry: Entry,
    /// Its buffer's revision (0 for a diff tab).
    revision: u64,
}

impl App {
    /// The active editor's place: its group, file and (a text tab's) primary selection and scroll.
    fn here(&self) -> Option<Here> {
        let group = self.group();
        match group.tabs.get(group.active)? {
            Tab::Text(t) => {
                // A log tab has no file to come back to.
                let buf = self.buffers.get(t.buffer).filter(|b| b.has_file())?;
                let primary = t.view.selections.primary();
                let pos = Pos {
                    anchor: primary.anchor,
                    head: primary.head,
                    top: t.view.top_byte(),
                    left_col: t.view.left_col,
                };
                Some(Here {
                    entry: Entry {
                        group: self.groups.active,
                        path: buf.path.clone(),
                        place: Some(Place::Text(pos)),
                    },
                    revision: buf.revision(),
                })
            }
            Tab::Diff(d) => Some(Here {
                entry: Entry {
                    group: self.groups.active,
                    path: d.path.clone(),
                    place: None,
                },
                revision: 0,
            }),
            // The cursor and scroll.
            Tab::Hex(h) => Some(Here {
                entry: Entry {
                    group: self.groups.active,
                    path: h.path.clone(),
                    place: Some(Place::Hex(HexPlace {
                        cursor: h.cursor,
                        top: h.top,
                    })),
                },
                revision: 0,
            }),
            // Path only, as a diff tab (an untitled source has no path to come back to).
            Tab::Markdown(m) => m.path.clone().map(|path| Here {
                entry: Entry {
                    group: self.groups.active,
                    path,
                    place: None,
                },
                revision: 0,
            }),
            // Path only, as a diff tab.
            Tab::Image(i) => Some(Here {
                entry: Entry {
                    group: self.groups.active,
                    path: i.path.clone(),
                    place: None,
                },
                revision: 0,
            }),
            // A shell isn't a place to come back to.
            Tab::Shell(_) => None,
        }
    }

    /// Start of an event: the place to record if it jumps.
    pub(super) fn nav_begin(&mut self) -> Option<Here> {
        self.nav.jump = false;
        self.nav.navigating = false;
        self.here()
    }

    /// A jump command is running: the place before it is recorded if the selection moves.
    pub(super) fn nav_jump(&mut self) {
        self.nav.jump = true;
    }

    /// End of an event (before `sync_views`, so the recorded place follows the event's edits):
    /// records `before` if the event jumped away from it. `input`: a key or mouse event, for
    /// which a move of `MIN_LINES` or more counts as a jump.
    pub(super) fn nav_end(&mut self, before: Option<Here>, input: bool) {
        if std::mem::take(&mut self.nav.navigating) {
            return;
        }
        let jump = std::mem::take(&mut self.nav.jump);
        let Some(before) = before else { return };
        let after = self.here();
        let record = match &after {
            // The last tab closed.
            None => true,
            Some(a) if a.entry.group != before.entry.group || a.entry.path != before.entry.path => true,
            Some(a) => match (before.entry.pos(), a.entry.pos()) {
                // Not moved by an edit (typing, undo, a rename's edits).
                (Some(p), Some(q)) if (p.anchor, p.head) != (q.anchor, q.head) && a.revision == before.revision => {
                    jump || (input && self.lines_apart(p.head, q.head) >= MIN_LINES)
                }
                // A diff, hex or preview tab to a text tab of the same file (F12 on a review's
                // diff finding its definition in the same file).
                (None, Some(_)) => jump,
                // A hex tab's cursor moved by a jump (Go to Offset, Follow Pointer).
                _ => jump && before.entry.hex().map(|h| h.cursor) != a.entry.hex().map(|h| h.cursor),
            },
        };
        if record {
            self.nav.history.record(before.entry);
        }
    }

    /// Lines between two positions in the active buffer (the same revision as both).
    fn lines_apart(&self, a: ByteIdx, b: ByteIdx) -> usize {
        self.active_buffer()
            .map_or(0, |buf| pos::line_of(&buf.rope, a).abs_diff(pos::line_of(&buf.rope, b)))
    }

    /// Go Back / Go Forward: the place before (after) the current one in the history, in its
    /// group (the active one if it's closed) with its selection and scroll; its file reopened
    /// (off the UI thread) if its tab was closed. The editor gets the keys.
    pub(super) fn navigate(&mut self, dir: Dir) {
        self.nav.navigating = true;
        self.nav.pending = None;
        let current = self.here().map(|h| h.entry);
        let entry = match dir {
            Dir::Back => self.nav.history.back(current),
            Dir::Forward => self.nav.history.forward(current),
        };
        if let Some(entry) = entry {
            self.show_entry(entry, dir);
        }
    }

    fn show_entry(&mut self, entry: Entry, dir: Dir) {
        let group = match self.groups.get(entry.group) {
            Some(_) => entry.group,
            None => self.groups.active,
        };
        self.focus_group(group);
        let found = {
            let g = self.group();
            let text = g.tabs.iter().position(|t| {
                t.text()
                    .and_then(|t| self.buffers.get(t.buffer))
                    .is_some_and(|b| b.path == entry.path)
            });
            let diff = g
                .tabs
                .iter()
                .position(|t| t.diff().is_some_and(|d| d.path == entry.path && !d.pair.is_thread()));
            let hex = g.find_hex(&entry.path).or_else(|| g.find_image(&entry.path));
            let preview = g.tabs.iter().position(|t| {
                t.markdown()
                    .is_some_and(|m| m.path.as_deref() == Some(entry.path.as_path()))
            });
            // A diff, hex or preview tab counts as its file.
            if entry.pos().is_some() {
                text.or(hex).or(diff)
            } else {
                diff.or(hex).or(preview).or(text)
            }
        };
        let open = self.buffers.find_path(&entry.path);
        if let Some(i) = found {
            self.activate_tab(i);
        } else if open.is_none() && (self.show_hex(&entry.path, true) || self.show_image(&entry.path, true)) {
            // Another group's hex tab of it: its bytes in a new tab here.
        } else if let Some(id) = open {
            self.group_mut().open(id, View::new());
            self.reveal_active();
        } else {
            self.nav.pending = Some((entry.path.clone(), dir, self.nav.history.index()));
            self.nav.hex_place = entry.hex().map(|p| (entry.path.clone(), p));
            let goto = entry.pos().map(Goto::Place);
            self.open_file(entry.path, true, goto);
            return;
        }
        if let Some(p) = entry.hex()
            && let Some(h) = self.group_mut().active_hex_mut()
        {
            let column = h.column;
            h.place(p.cursor, column, p.top);
            h.reveal = true;
        }
        if let Some(p) = entry.pos()
            && let Some((buf, view)) = self.active_mut()
        {
            buf.seal_undo();
            place_view(view, &buf.rope, &p);
        }
    }

    /// From `opened`: a hex tab of `path` arrived; if Go Back / Go Forward reopened it, it
    /// takes the recorded cursor and scroll.
    pub(super) fn nav_hex_arrived(&mut self, path: &std::path::Path) {
        let Some((_, p)) = self.nav.hex_place.take_if(|(q, _)| q.as_path() == path) else {
            return;
        };
        if let Some(h) = self.group_mut().active_hex_mut() {
            let column = h.column;
            h.place(p.cursor, column, p.top);
            h.reveal = true;
        }
    }

    /// From `opened`: a file Go Back / Go Forward reopened arrived. Its arrival isn't recorded;
    /// if it's gone from disk (or failed to load) it's skipped — true: the caller drops it — and
    /// navigation goes on the same way.
    pub(super) fn nav_opened(
        &mut self,
        path: &std::path::Path,
        result: &Result<super::files::Loaded, LoadError>,
    ) -> bool {
        let Some((pending, dir, index)) = self.nav.pending.take_if(|(p, ..)| p.as_path() == path) else {
            return false;
        };
        self.nav.navigating = true;
        let gone = match result {
            Ok(super::files::Loaded::Text(buf)) => buf.disk().is_none(),
            Ok(super::files::Loaded::Binary(_) | super::files::Loaded::Image(_)) => false,
            Err(_) => true,
        };
        // Only when nothing else wanted the file meanwhile (a rename's edits, a restore).
        let alone = self
            .opening
            .get(&pending)
            .is_some_and(|r| r.edits.is_empty() && r.restore.is_none() && r.backup.is_none());
        if !gone || !alone {
            return false;
        }
        self.opening.remove(&pending);
        tracing::debug!(path = %pending.display(), "navigation: file gone, skipped");
        if self.nav.history.index() == index {
            self.nav.history.skip(dir);
            self.navigate(dir);
        }
        true
    }
}

/// Puts a view at a recorded place: its selection and scroll, clamped to the text (a file not
/// open may have changed); the cursor is then revealed if the scroll doesn't show it.
pub(super) fn place_view(view: &mut View, rope: &Rope, p: &Pos) {
    let clamp = |b: ByteIdx| ByteIdx(rope.floor_char_boundary(b.0.min(rope.len())));
    view.selections = Selections::single(Selection::new(clamp(p.anchor), clamp(p.head)));
    view.set_top_line(rope, pos::line_of(rope, clamp(p.top)));
    view.left_col = p.left_col;
    view.reveal_range = None;
    view.reveal_pos = None;
    view.reveal_cursor = true;
}
