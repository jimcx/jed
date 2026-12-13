//! Opening, saving, closing tabs and quitting.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ropey::Rope;

use super::prompt::{Input, InputKind};
use super::{AfterSave, App, AppEvent, FileOp, Focus, Level, Prompt, SLOW_TASK};
use crate::buffer::file::{LoadError, Stamp};
use crate::buffer::pos::{self, ByteIdx, DisplayCol};
use crate::buffer::{Buffer, BufferId, SaveError, SaveJob};
use crate::command::Command;
use crate::group::is_terminal_group;
use crate::layout::{GroupId, SplitDir};
use crate::mru;
use crate::problems::Place;
use crate::selection::{Selection, Selections};
use crate::view::View;

/// Results of file background work (`AppEvent::Files`).
pub(super) enum FileEvent {
    SaveDone {
        buffer: BufferId,
        state: u64,
        /// What was written.
        result: Result<Stamp, SaveError>,
        elapsed: Duration,
        /// A file history snapshot of it is being recorded: `HistoryDone` follows.
        history: bool,
        /// A Save As: the path the buffer takes when it succeeds.
        to: Option<PathBuf>,
    },
    Opened {
        path: PathBuf,
        result: Result<Loaded, LoadError>,
    },
    Listed {
        dir: PathBuf,
        /// The folder was ignored when listed (`explorer::list_dir_in`'s `parent_ignored`).
        ignored: bool,
        result: std::io::Result<Vec<crate::explorer::Entry>>,
    },
    FsChanged(Vec<PathBuf>),
    /// `App::start_watcher`'s recursive watch is in place, or failed.
    WatcherStarted(Result<crate::watcher::Watcher, String>),
    OpDone {
        op: FileOp,
        result: Result<(), String>,
    },
    /// Quick open's matcher has new results (sent at most once until handled).
    Matched,
    /// Quick open's walk finished.
    Walked {
        generation: u64,
    },
    /// "Reveal in Finder" failed to launch: the message.
    RevealFailed(String),
    /// Switch Header/Source's folder search for `from`'s counterpart (`app/switch_header.rs`).
    Counterpart {
        from: PathBuf,
        found: Option<PathBuf>,
    },
}

/// Where to put the selection in a file being opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Goto {
    /// A cursor at a 1-based line and display column (`file:line:col`).
    Cursor(usize, usize),
    /// A workspace search match: 0-based line and byte offsets into it, selected (anchor at the
    /// start) and centred if off screen. Clamped to the text, which may have changed since.
    Match { line: usize, range: Range<usize> },
    /// A problem (the Problems list, F8): its range selected (`select`) or a cursor at its
    /// start, centred if off screen. A `Place::Text` range is in the buffer's current text
    /// (clamped); a `Place::Lsp` one is read in the text as loaded.
    Problem { place: Place, select: bool },
    /// A place Go Back / Go Forward returns to: its selection and scroll, clamped.
    Place(crate::navigation::Pos),
}

/// What an open read: a text file's buffer, or a binary file's bytes for a hex tab (the bytes
/// the load read: no second read).
pub(super) enum Loaded {
    /// Boxed: a `Buffer` is several times bigger than any other event.
    Text(Box<Buffer>),
    Binary(crate::hex::HexDoc),
    /// An image file, sniffed by its bytes: the tab decodes it itself (`app/image.rs`).
    Image(image::ImageFormat),
}

/// An open in flight: what to do once the buffer arrives. A later request for the same file
/// replaces its `goto` (the last F4 wins) and can only add focus.
#[derive(Debug, Default)]
pub(super) struct OpenRequest {
    pub focus: bool,
    pub goto: Option<Goto>,
    /// Opened only for `edits` (a rename's file not open): a tab beside the active one, which
    /// stays active. Any other request for the file clears it.
    pub background: bool,
    /// A rename's edits to make once it's loaded (`App::apply_pending_edits`).
    pub edits: Vec<super::rename::PendingEdit>,
    /// A file history entry to restore into the buffer once it's loaded (Restore on a file
    /// that isn't open: `App::restore_history`).
    pub restore: Option<crate::history::Snapshot>,
    /// Lines of a version to put back once it's loaded (Restore Selection on a file that isn't
    /// open: `App::restore_lines`).
    pub restore_lines: Option<Box<super::history::LinesPick>>,
    /// A crash backup to restore into the buffer once it's loaded (`App::restore_backup`).
    pub backup: Option<Box<crate::backup::Backup>>,
    /// Read the file's bytes as they are, for a hex tab ("View: Reopen as Hex").
    pub raw: bool,
    /// "View: Reopen as Hex / Text": the tab arriving replaces the active group's other tab of
    /// the file (`App::add_hex_tab`, `App::replace_hex_with_text`).
    pub reopen: bool,
    /// The newest request's number (`App::open_seq`, set by `start_open` and by a later request
    /// for the file): reads finish in any order, but the file asked for last stays active.
    pub seq: u64,
}

impl App {
    pub(super) fn handle_file_event(&mut self, ev: FileEvent) {
        match ev {
            FileEvent::SaveDone {
                buffer,
                state,
                result,
                elapsed,
                history,
                to,
            } => {
                if history {
                    self.history_started();
                }
                self.save_done(buffer, state, result, elapsed, to)
            }
            FileEvent::Opened { path, result } => self.opened(path, result),
            FileEvent::Listed { dir, ignored, result } => self.listed(dir, ignored, result),
            FileEvent::FsChanged(paths) => self.fs_changed(paths),
            FileEvent::WatcherStarted(result) => self.watcher_started(result),
            FileEvent::OpDone { op, result } => self.file_op_done(op, result),
            FileEvent::Matched => self.files_matched(),
            FileEvent::Walked { generation } => self.files_walked(generation),
            FileEvent::RevealFailed(msg) => self.notify(Level::Warning, msg),
            FileEvent::Counterpart { from, found } => self.counterpart_found(&from, found),
        }
    }

    /// Opens `path` in a tab of the active group (or switches to its tab there), with the
    /// selection at `goto` if given. Loading happens off the UI thread; an already open buffer
    /// gets the selection at once.
    pub(super) fn open_file(&mut self, path: PathBuf, focus: bool, goto: Option<Goto>) {
        // A jump: the place before it is recorded for Go Back (`app/navigation.rs`).
        self.nav_jump();
        // The group's hex tab of it (unless it has a text tab of it too); with no buffer open
        // on it, another group's hex tab's bytes in a new tab.
        let open = self.buffers.find_path(&path);
        let text_here = open.is_some_and(|id| self.group().find(id).is_some());
        if (self.group().find_image(&path).is_some() || open.is_none()) && self.show_image(&path, focus) {
            self.record_open(&path);
            self.open_shown = self.next_open_seq();
            return;
        }
        let hex_here = self.group().find_hex(&path).is_some();
        if ((hex_here && !text_here) || open.is_none()) && self.show_hex(&path, focus) {
            // A hex tab already shown is a successful open.
            self.record_open(&path);
            self.open_shown = self.next_open_seq();
            return;
        }
        if let Some(id) = self.buffers.find_path(&path) {
            // Already open: shown at once, so it's recently used now (its load already succeeded).
            self.record_open(&path);
            self.open_shown = self.next_open_seq();
            match self.group().find(id) {
                Some(i) => self.activate_tab(i),
                None => {
                    let untouched = self.untouched_active_tab();
                    self.group_mut().open(id, View::new());
                    self.close_replaced(untouched);
                    self.reveal_active();
                }
            }
            let settings = self.settings.clone();
            if let Some(goto) = &goto
                && let Some((buf, view)) = self.active_mut()
            {
                buf.seal_undo();
                apply_goto(view, &buf.rope, goto, settings.for_buffer(buf).tab_width);
            }
            if focus {
                self.ui.focus = Focus::Editor;
            }
            return;
        }
        let seq = self.next_open_seq();
        if let Some(pending) = self.opening.get_mut(&path) {
            pending.focus |= focus;
            pending.background = false;
            pending.seq = seq;
            if goto.is_some() {
                pending.goto = goto;
            }
            return;
        }
        self.start_open(
            path,
            OpenRequest {
                focus,
                goto,
                ..Default::default()
            },
        );
    }

    /// Shows open buffer `id` (an untitled one picked in quick open) in the active group, as
    /// `open_file` shows an open file: its tab there activated, else a new one; focuses the editor.
    pub(super) fn show_buffer(&mut self, id: BufferId) {
        if self.buffers.get(id).is_none() {
            return;
        }
        self.nav_jump();
        match self.group().find(id) {
            Some(i) => self.activate_tab(i),
            None => {
                let untouched = self.untouched_active_tab();
                self.group_mut().open(id, View::new());
                self.close_replaced(untouched);
                self.reveal_active();
            }
        }
        self.ui.focus = Focus::Editor;
    }

    /// The next open request's number (`OpenRequest::seq`).
    pub(super) fn next_open_seq(&mut self) -> u64 {
        self.open_seq += 1;
        self.open_seq
    }

    pub(super) fn opened(&mut self, path: PathBuf, result: Result<Loaded, LoadError>) {
        let opened_path = path.clone();
        if self.claude_lsp_load_result(&path, &result) {
            self.opening.remove(&path);
            return self.claude_lsp_check();
        }
        if self.nav_opened(&path, &result) || self.reopen_opened(&path, &result) {
            return;
        }
        // Recently used only once the load succeeded; a failed open must not land in the list.
        if result.is_ok() {
            self.record_open(&path);
        }
        let OpenRequest {
            focus,
            goto,
            background,
            edits,
            restore,
            restore_lines,
            mut backup,
            raw: _,
            reopen,
            seq,
        } = self.opening.remove(&path).unwrap_or_default();
        // A later request's file was shown while this one read: its tab stays active.
        let superseded = seq < self.open_shown;
        if !background && !superseded && result.is_ok() {
            self.open_shown = seq;
        }
        // Only a plain open replaces an untouched tab: one that brings edits or a restore would
        // close another such open's buffer before its own edit lands.
        let plain = edits.is_empty() && restore.is_none() && restore_lines.is_none() && backup.is_none();
        // Said after the load error's own message, which it would otherwise hide.
        let unopened = match &result {
            Err(e) => backup.take().map(|b| (b, e.to_string())),
            Ok(Loaded::Binary(_)) => backup.take().map(|b| (b, "binary file".to_string())),
            Ok(Loaded::Image(_)) => backup.take().map(|b| (b, "image file".to_string())),
            Ok(Loaded::Text(_)) => None,
        };
        match result {
            Ok(Loaded::Image(_)) if !edits.is_empty() => {
                let what = edits[0].what;
                self.notify(
                    Level::Error,
                    format!("{what} not applied to {}: image file", path.display()),
                )
            }
            Ok(Loaded::Image(_)) if background => {}
            Ok(Loaded::Image(format)) => {
                if restore.is_some() || restore_lines.is_some() {
                    let text = format!("{}: image file, its history entry not restored", path.display());
                    self.notify(Level::Error, text);
                }
                self.add_image_tab(path.clone(), format, focus, superseded);
            }
            Ok(Loaded::Binary(_)) if !edits.is_empty() => {
                let what = edits[0].what;
                self.notify(
                    Level::Error,
                    format!("{what} not applied to {}: binary file", path.display()),
                )
            }
            // Opened behind a diff tab (review, diff edit): the diff shows the binary state itself.
            Ok(Loaded::Binary(_)) if background => {}
            Ok(Loaded::Binary(doc)) => {
                if restore.is_some() || restore_lines.is_some() {
                    let text = format!("{}: binary file, its history entry not restored", path.display());
                    self.notify(Level::Error, text);
                }
                if superseded && !reopen {
                    self.add_hex_tab_beside(path.clone(), doc);
                } else {
                    self.add_hex_tab(path.clone(), doc, focus, reopen);
                    self.nav_hex_arrived(&path);
                }
            }
            Ok(Loaded::Text(buffer)) => {
                if let Some(reason) = &buffer.read_only
                    && edits.is_empty()
                {
                    self.notify(Level::Warning, format!("{}: read-only, {reason}", buffer.name()));
                }
                if let Some(id) = self.buffers.find_path(&path) {
                    // Loaded meanwhile (a session's restore): shown from that buffer, not a
                    // second one.
                    if superseded && !background && self.group().find(id).is_none() {
                        self.group_mut().open_background(id, View::new());
                    } else if !background && !superseded {
                        self.open_file(path.clone(), focus, goto);
                        // That open took a new number, above opens still reading.
                        self.open_shown = seq;
                    }
                } else if background {
                    let (id, view) = self.register_buffer(*buffer, None);
                    self.group_mut().open_background(id, view);
                } else if reopen && self.group().find_hex(&path).is_some() {
                    let (id, _) = self.register_buffer(*buffer, None);
                    self.replace_hex_with_text(&path, id);
                    if focus {
                        self.ui.focus = Focus::Editor;
                    }
                } else if superseded {
                    let (id, view) = self.register_buffer(*buffer, goto);
                    self.group_mut().open_background(id, view);
                } else {
                    let untouched = self.untouched_active_tab().filter(|_| plain);
                    self.add_buffer(*buffer, goto, focus);
                    self.close_replaced(untouched);
                    self.reveal_active();
                }
                if !edits.is_empty() {
                    self.apply_pending_edits(&path, edits);
                }
                if let Some(snapshot) = restore
                    && let Some(rel) = crate::history::relative(&self.workspace.root, &path)
                {
                    self.restore_history(path.clone(), rel, snapshot);
                }
                if let Some(pick) = restore_lines {
                    self.restore_lines(path, pick.source, pick.lines);
                }
                if let Some(b) = backup {
                    self.restore_backup(*b);
                }
            }
            Err(e) if !edits.is_empty() => {
                let what = edits[0].what;
                self.notify(Level::Error, format!("{what} not applied to {}: {e}", path.display()))
            }
            Err(e) => self.notify(Level::Error, format!("{}: {e}", path.display())),
        }
        if let Some((b, e)) = unopened {
            self.backup_not_opened(*b, e);
        }
        self.diff_edit_opened(&opened_path);
        self.suggestion_opened(&opened_path);
        self.ipc_sweep();
        self.claude_lsp_check();
    }

    /// The active group's active tab when opening another file should replace it: a text tab
    /// of a file whose buffer was never edited (undone edits count) or saved since it opened,
    /// so a glance at a file doesn't leave a tab behind. Untitled, log and commit tabs stay.
    /// Only with `[settings] replace_untouched_tab` on.
    fn untouched_active_tab(&self) -> Option<BufferId> {
        if !self.settings.replace_untouched_tab {
            return None;
        }
        let id = self.group().active_tab()?.buffer;
        let buf = self.buffers.get(id)?;
        let untouched =
            buf.has_file() && buf.version.is_none() && !buf.is_dirty() && buf.revision() == 0 && buf.save_epoch() == 0;
        untouched.then_some(id)
    }

    /// Closes the tab `untouched_active_tab` found, now that the new tab is open to its right
    /// (so the new one takes its place, and the group never empties). Reopen Closed Editor
    /// brings it back.
    fn close_replaced(&mut self, untouched: Option<BufferId>) {
        let group = self.groups.active;
        let Some(id) = untouched else { return };
        let g = self.group();
        if let Some(i) = g.find(id)
            && i != g.active
        {
            self.discard_tab(group, i);
        }
    }

    /// Records a successfully opened file in the MRU, workspace-relative when inside the root.
    /// The path is normalized first (symlinks resolved, `..` collapsed), matching quick open's
    /// walk spelling, so the same physical file can't appear twice.
    fn record_open(&mut self, path: &Path) {
        let normalized = crate::workspace::normalize(path);
        let rel = normalized
            .strip_prefix(&self.workspace.root)
            .unwrap_or(&normalized)
            .to_path_buf();
        mru::record(&mut self.mru.files, rel);
    }

    /// "File: New Untitled File": a new empty "Untitled-N" (the lowest free N) in a tab of the
    /// active group.
    pub(super) fn new_untitled_file(&mut self) {
        let n = self.buffers.free_untitled_number();
        self.add_buffer(Buffer::untitled(n), None, true);
        self.reveal_active();
        tracing::debug!(n, "new untitled buffer");
    }

    /// Puts a loaded buffer in a new tab and activates it, with the selection at `goto`.
    /// Starts no background work (it runs from `App::new`); callers reveal the file.
    pub(super) fn add_buffer(&mut self, buffer: Buffer, goto: Option<Goto>, focus: bool) {
        let (id, view) = self.register_buffer(buffer, goto);
        self.group_mut().open(id, view);
        if focus {
            self.ui.focus = Focus::Editor;
        }
    }

    /// Which config file `buffer`'s path is (`Buffer::config_file`); the only place that is decided.
    /// Untitled, log and commit buffers have no file, so none.
    fn config_file_of(&self, buffer: &Buffer) -> Option<crate::config::schema::ConfigFile> {
        if !buffer.has_file() {
            return None;
        }
        crate::config::schema::ConfigFile::of(&buffer.path, &self.config_dir, &self.workspace.root)
    }

    /// Adds a loaded buffer (language, stored diagnostics) and makes its first view, with the
    /// selection at `goto`; the caller puts it in a tab.
    pub(super) fn register_buffer(&mut self, mut buffer: Buffer, goto: Option<Goto>) -> (BufferId, View) {
        buffer.config_file = self.config_file_of(&buffer);
        buffer.syntax.set_config_file(buffer.config_file);
        buffer.syntax.set_language(self.detect_language(&buffer));
        self.lsp.load_diagnostics(&mut buffer);
        let mut view = View::new();
        if let Some(goto) = &goto {
            apply_goto(
                &mut view,
                &buffer.rope,
                goto,
                self.settings.for_buffer(&buffer).tab_width,
            );
            view.cursor_history.reset(&view.selections);
        }
        let id = self.buffers.insert(buffer);
        self.servers_dirty = true;
        (id, view)
    }

    pub(super) fn activate_tab(&mut self, index: usize) {
        if index < self.tab_groups().active_group().tabs.len() {
            if let Some((buf, _)) = self.active_mut() {
                buf.seal_undo();
            }
            self.tab_groups_mut().active_group_mut().active = index;
            self.reveal_active();
        }
    }

    pub(super) fn cycle_tab(&mut self, delta: isize) {
        if let Some((buf, _)) = self.active_mut() {
            buf.seal_undo();
        }
        self.tab_groups_mut().active_group_mut().cycle(delta);
        self.reveal_active();
    }

    /// Shows the active file in the explorer (a text or hex tab's: not a diff's or a log's).
    pub(super) fn reveal_active(&mut self) {
        let path = match self.active_hex() {
            Some(h) => Some(h.path.clone()),
            None => self.active_buffer().filter(|b| b.has_file()).map(|b| b.path.clone()),
        };
        let Some(path) = path.filter(|_| !self.mode.is_single()) else {
            return;
        };
        for dir in self.explorer.reveal(&path) {
            self.request_listing(dir);
        }
    }

    /// Makes `group` the active group and focuses the editor.
    pub(super) fn focus_group(&mut self, group: GroupId) {
        if is_terminal_group(group) {
            if self.terminals.get(group).is_some() {
                self.terminals.active = group;
                self.ui.focus = Focus::Terminal;
            }
            return;
        }
        if self.groups.get(group).is_none() {
            return;
        }
        if group != self.groups.active
            && let Some((buf, _)) = self.active_mut()
        {
            buf.seal_undo();
        }
        self.groups.active = group;
        self.ui.focus = Focus::Editor;
        self.reveal_active();
    }

    /// Focuses the group after (`forward`) or before the active one in reading order, wrapping;
    /// nothing with a single group.
    pub(super) fn focus_group_relative(&mut self, forward: bool) {
        let groups = self.tab_groups();
        let ids = groups.ids();
        if ids.len() < 2 {
            return;
        }
        let Some(i) = ids.iter().position(|&g| g == groups.active) else {
            return;
        };
        let next = if forward {
            (i + 1) % ids.len()
        } else {
            (i + ids.len() - 1) % ids.len()
        };
        self.focus_group(ids[next]);
    }

    pub(super) fn split(&mut self, dir: SplitDir) {
        if let Some((buf, _)) = self.active_mut() {
            buf.seal_undo();
        }
        let diff_id = self.next_diff_id();
        // In the terminal area too: a split never copies a shell, so its new group is empty.
        self.tab_groups_mut().split(dir, diff_id);
        self.focus_tab_groups();
    }

    /// "Move Editor into Next / Previous Group": the active tab, its view as it is, into the
    /// neighbouring group (`Groups::move_active_tab`), which gets the focus.
    pub(super) fn move_tab_to_group(&mut self, forward: bool) {
        if let Some((buf, _)) = self.active_mut() {
            buf.seal_undo();
        }
        if self.tab_groups_mut().move_active_tab(forward) {
            self.focus_tab_groups();
            self.reveal_active();
        }
    }

    /// "Move Editor Left / Right": the active tab one place along its group's tab bar.
    pub(super) fn move_tab(&mut self, delta: isize) {
        self.tab_groups_mut().active_group_mut().move_active(delta);
    }

    /// Closes a tab; asks first if it's the last tab (in any group) showing an unsaved buffer.
    /// A single close drops what is left of a Close Others / Close All.
    pub(super) fn close_tab(&mut self, group: GroupId, index: usize) {
        self.close_queue.clear();
        self.close_tab_asking(group, index);
    }

    /// Close Others (`keep`: the tab to leave) / Close All in `group`: closes every tab that
    /// closes without asking, then asks about the unsaved ones in turn, left to right
    /// (`close_next_queued`); Cancel stops there.
    pub(super) fn close_tabs(&mut self, group: GroupId, keep: Option<usize>) {
        self.close_queue.clear();
        let Some(n) = self.any_group(group).map(|g| g.tabs.len()) else {
            return;
        };
        let mut asking = Vec::new();
        // Right to left, so the indices still to visit stay put (and a buffer shown twice here
        // closes its right tab and asks about its left one).
        for i in (0..n).rev().filter(|&i| Some(i) != keep) {
            let Some(tab) = self.any_group(group).and_then(|g| g.tabs.get(i)) else {
                continue;
            };
            match tab.buffer() {
                Some(id) if self.groups.tabs_showing(id) == 1 && self.buffers.get(id).is_some_and(Buffer::is_dirty) => {
                    asking.push((group, id))
                }
                _ => self.discard_tab(group, i),
            }
        }
        self.close_queue.extend(asking.into_iter().rev());
        self.close_next_queued();
    }

    /// Close Saved in `group`: closes every tab that closes without asking; a tab whose
    /// buffer is unsaved stays (also when another group shows it too). Never prompts.
    pub(super) fn close_saved_tabs(&mut self, group: GroupId) {
        self.close_queue.clear();
        let Some(n) = self.any_group(group).map(|g| g.tabs.len()) else {
            return;
        };
        for i in (0..n).rev() {
            let Some(tab) = self.any_group(group).and_then(|g| g.tabs.get(i)) else {
                continue;
            };
            if !tab
                .buffer()
                .is_some_and(|id| self.buffers.get(id).is_some_and(Buffer::is_dirty))
            {
                self.discard_tab(group, i);
            }
        }
    }

    /// The next of Close Others / Close All's unsaved tabs: closes it, or asks about it.
    pub(super) fn close_next_queued(&mut self) {
        while self.prompt.is_none()
            && let Some((group, id)) = self.close_queue.pop_front()
        {
            if let Some(i) = self.any_group(group).and_then(|g| g.find(id)) {
                self.close_tab_asking(group, i);
            }
        }
    }

    fn close_tab_asking(&mut self, group: GroupId, index: usize) {
        let Some(tab) = self.any_group(group).and_then(|g| g.tabs.get(index)) else {
            // Closing in an empty group closes the group.
            if self.any_group(group).is_some_and(|g| g.tabs.is_empty()) {
                self.close_group(group);
            }
            return;
        };
        // A diff tab closes without asking.
        let Some(id) = tab.buffer() else {
            self.discard_tab(group, index);
            return;
        };
        if self.groups.tabs_showing(id) == 1 && self.buffers.get(id).is_some_and(Buffer::is_dirty) {
            self.groups.active = group;
            self.group_mut().active = index;
            self.prompt = Some(Prompt::SaveBeforeClose { group, buffer: id });
            return;
        }
        self.discard_tab(group, index);
    }

    /// Closes a tab without asking; drops its buffer if no tab anywhere shows it,
    /// and the group if it's now empty (unless it's the last group).
    pub(super) fn discard_tab(&mut self, group: GroupId, index: usize) {
        let Some(g) = self.any_group_mut(group) else { return };
        if index >= g.tabs.len() {
            return;
        }
        self.remember_closed(group, index);
        let Some(g) = self.any_group_mut(group) else { return };
        let tab = g.close(index);
        let now_empty = g.tabs.is_empty();
        if let Some(buffer) = tab.buffer()
            && self.groups.tabs_showing(buffer) == 0
        {
            self.buffers.remove(buffer);
        }
        self.ipc_sweep();
        if now_empty {
            self.close_group(group);
        }
        if is_terminal_group(group) {
            // The last terminal going hides the area (an empty editor area shows the splash).
            self.hide_empty_terminals();
            return;
        }
        if self.groups.len() == 1 && self.group().tabs.is_empty() {
            if self.mode.is_single() {
                // Single file mode: closing the last tab quits.
                self.request_quit();
            } else if self.ui.side_visible {
                self.ui.focus = Focus::SidePanel;
            }
        }
        self.reveal_active();
    }

    fn close_group(&mut self, group: GroupId) {
        if self.groups_of_mut(group).remove(group) {
            self.reveal_active();
        }
    }

    /// The buffer Save / Save As act on: the active file buffer (a diff tab's file) or the
    /// active tab's untitled one.
    pub(super) fn active_savable_buffer(&self) -> Option<BufferId> {
        self.active_file_buffer().or_else(|| {
            let id = match self.group().active_diff() {
                Some(d) => self.compare_caret_buffer(d)?,
                None => self.group().active_tab()?.buffer,
            };
            self.buffers.get(id).filter(|b| b.is_untitled()).map(|_| id)
        })
    }

    pub(super) fn save(&mut self, id: BufferId) {
        let Some(buf) = self.buffers.get_mut(id) else { return };
        if buf.is_untitled() {
            self.open_save_as(id);
            return;
        }
        if let Some(reason) = buf.read_only.clone() {
            self.after_save = None;
            self.notify(Level::Error, format!("Can't save, read-only: {reason}"));
            return;
        }
        if buf.save_in_flight() {
            self.notify(Level::Info, "Save already in progress".into());
            return;
        }
        let job = buf.begin_save();
        self.spawn_save(id, job, None);
    }

    /// Runs `job` off the UI thread and reports `FileEvent::SaveDone` (`to`: a Save As's path).
    fn spawn_save(&mut self, id: BufferId, job: SaveJob, to: Option<PathBuf>) {
        let state = job.state;
        let history = self.history_job(&job.path);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let t = Instant::now();
            let (result, bytes) = match tokio::task::spawn_blocking(move || job.write()).await {
                Ok(Ok((stamp, bytes))) => (Ok(stamp), Some(bytes)),
                Ok(Err(e)) => (Err(e), None),
                Err(e) => (Err(SaveError::Failed(e.to_string())), None),
            };
            // The snapshot is taken after the rename, off the UI thread, and never fails the save.
            let history = history.zip(bytes);
            let _ = tx.send(AppEvent::Files(FileEvent::SaveDone {
                buffer: id,
                state,
                result,
                elapsed: t.elapsed(),
                history: history.is_some(),
                to,
            }));
            if let Some((history, bytes)) = history {
                let result = tokio::task::spawn_blocking(move || history.record(&bytes))
                    .await
                    .unwrap_or_else(|e| Err(format!("File history not saved: {e}")));
                super::history::send_done(&tx, result);
            }
        });
    }

    /// The path as the Save As prompt shows it: relative to the root when inside it.
    fn save_as_label(&self, path: &std::path::Path) -> String {
        path.strip_prefix(&self.workspace.root)
            .unwrap_or(path)
            .display()
            .to_string()
    }

    /// Opens the Save As prompt for `id`, prefilled with its path (an untitled buffer: its name).
    pub(super) fn open_save_as(&mut self, id: BufferId) {
        let Some(buf) = self.buffers.get(id) else { return };
        // Its Save As is writing already (the prompt closed when the write began).
        if buf.save_in_flight() {
            return;
        }
        if !self.mode.allows(Command::SaveAs) {
            self.cancel_save_as();
            self.notify(Level::Info, "Save As isn't available in single file mode".into());
            return;
        }
        let text = if buf.has_file() {
            self.save_as_label(&buf.path)
        } else {
            buf.name()
        };
        self.prompt = Some(Prompt::Input(save_as_input(id, text)));
    }

    /// Opens the Save As prompt of the next queued untitled buffer, if any.
    pub(super) fn next_save_as(&mut self) {
        while let Some(id) = self.save_as_queue.pop_front() {
            if self.buffers.get(id).is_some_and(Buffer::is_untitled) {
                self.open_save_as(id);
                return;
            }
        }
    }

    /// The Save As flow was abandoned: a pending close / quit and the rest of Save All stop.
    pub(super) fn cancel_save_as(&mut self) {
        self.after_save = None;
        self.save_as_queue.clear();
    }

    /// Whether a Save As prompt (or its overwrite question) is open.
    fn save_as_pending(&self) -> bool {
        match &self.prompt {
            Some(Prompt::ConfirmOverwrite { .. }) => true,
            Some(Prompt::Input(i)) => matches!(i.kind, InputKind::SaveAs { .. }),
            _ => false,
        }
    }

    /// The absolute path a Save As prompt's `text` names for `buffer`, or why it can't be.
    /// Nothing is read from disk here: the write job reports existing files and folders.
    pub(super) fn save_as_target(&self, buffer: BufferId, text: &str) -> Result<PathBuf, &'static str> {
        if text.is_empty() {
            return Err("Enter a file name");
        }
        if text.ends_with('/') {
            return Err("That is a folder: add a file name");
        }
        // `.` and `..` resolved lexically (no disk access), so `sub/../a.c` is `a.c`.
        let mut path = PathBuf::new();
        for part in self.workspace.root.join(text).components() {
            match part {
                std::path::Component::ParentDir => {
                    path.pop();
                }
                std::path::Component::CurDir => {}
                part => path.push(part),
            }
        }
        if self.buffers.find_path(&path).is_some_and(|other| other != buffer) {
            return Err("That file is open in another tab");
        }
        Ok(path)
    }

    /// Saves `buffer` to `path` and makes it the buffer's file (a Save As). To its own path it's
    /// a plain save.
    pub(super) fn save_as_to(&mut self, buffer: BufferId, path: PathBuf, overwrite: bool) {
        let Some(buf) = self.buffers.get_mut(buffer) else {
            return;
        };
        if buf.has_file() && buf.path == path {
            self.save(buffer);
            return;
        }
        if let Some(reason) = buf.read_only.clone() {
            self.cancel_save_as();
            self.notify(Level::Error, format!("Can't save, read-only: {reason}"));
            return;
        }
        if buf.save_in_flight() {
            self.notify(Level::Info, "Save already in progress".into());
            return;
        }
        let job = buf.begin_save_as(path.clone(), overwrite);
        self.spawn_save(buffer, job, Some(path));
    }

    /// Drops what was computed for a buffer's old path: gutter markers, blame and diagnostics
    /// (the next turn computes them for the new path; the language servers' documents follow at
    /// the next `sync_servers`, which `servers_dirty` makes start a server the new language needs).
    pub(super) fn forget_path_state(&mut self, id: BufferId) {
        let file = self.buffers.get(id).and_then(|b| self.config_file_of(b));
        if let Some(buf) = self.buffers.get_mut(id) {
            buf.config_file = file;
            buf.syntax.set_config_file(file);
            buf.quick_diff.reset();
            buf.blame.reset();
            buf.diagnostics.clear_all();
            // The new path may mean another language: the spell marks stay until a full re-check.
            buf.spell.want_full();
        }
        self.servers_dirty = true;
        self.needs_redraw = true;
    }

    /// A Save As gave `id` the path `to`: everything keyed by the path follows. File history
    /// needs nothing (a copy: the old file keeps its entries, the new path's start with the
    /// save's snapshot); the watcher covers the whole workspace; tab titles come from the buffer.
    fn buffer_moved(&mut self, id: BufferId, to: &std::path::Path) {
        self.forget_path_state(id);
        self.refresh_git(None);
        self.refresh_listings_above(to);
        self.reveal_path(to);
    }

    pub(super) fn save_done(
        &mut self,
        id: BufferId,
        state: u64,
        result: Result<Stamp, SaveError>,
        elapsed: Duration,
        to: Option<PathBuf>,
    ) {
        if elapsed > SLOW_TASK {
            tracing::warn!(elapsed_ms = elapsed.as_millis() as u64, "slow save");
        }
        let Some(buf) = self.buffers.get_mut(id) else {
            self.claude_apply_saved(id, Some("the buffer was closed"));
            return;
        };
        match (&result, &to) {
            (Ok(stamp), Some(to)) => {
                buf.finish_save_as(state, *stamp, to.clone());
                // The path decides the language (unless one was picked).
                let lang = self.detect_language(self.buffers.get(id).expect("just used"));
                if let Some(buf) = self.buffers.get_mut(id) {
                    buf.syntax.set_language(lang);
                }
                self.buffer_moved(id, to);
            }
            _ => buf.finish_save(state, result.as_ref().ok().copied()),
        }
        let Some(buf) = self.buffers.get(id) else { return };
        let path = to.clone().unwrap_or_else(|| buf.path.clone()).display().to_string();
        let name = buf.name();
        // A stage waiting for this save goes ahead (or is dropped if it failed).
        self.stage_save_done(id, result.is_ok());
        self.stage_all_save_done(id, result.is_ok());
        let why = match &result {
            Ok(_) => None,
            Err(SaveError::Conflict) => Some("the file changed on disk"),
            Err(_) => Some("the save failed"),
        };
        self.claude_apply_saved(id, why);
        match result {
            Ok(_) => {
                self.disk_save_done(id);
                // `saved` syncs the documents first: after a Save As the server gets didClose
                // (old path) / didOpen (new) before the didSave.
                self.lsp.saved(&mut self.buffers, id);
                self.notify(Level::Info, format!("Saved {path}"));
                if to.is_some() {
                    self.next_save_as();
                }
            }
            Err(SaveError::Conflict) => {
                self.after_save = None;
                // Shows the banner (or reloads a buffer without edits).
                self.check_disk(id, false);
                self.disk_save_done(id);
                let text = format!("{name} changed on disk: not saved. Reload it, or Keep Mine to overwrite it");
                self.notify(Level::Error, text);
                return;
            }
            Err(SaveError::Exists) => {
                self.disk_save_done(id);
                let Some(to) = to else { return };
                self.prompt = Some(Prompt::ConfirmOverwrite { buffer: id, path: to });
                return;
            }
            Err(SaveError::Failed(e)) => {
                self.disk_save_done(id);
                self.notify(Level::Error, format!("Save failed: {path}: {e}"));
                match to {
                    // Back to the prompt to pick another path.
                    Some(to) => {
                        let text = self.save_as_label(&to);
                        let mut input = save_as_input(id, text);
                        input.error = Some("Can't save there (see the message below)");
                        self.prompt = Some(Prompt::Input(input));
                    }
                    None => self.after_save = None,
                }
                return;
            }
        }
        match self.after_save {
            Some(AfterSave::Close(group, closing)) if closing == id => {
                self.after_save = None;
                if let Some(i) = self.groups.get(group).and_then(|g| g.find(id)) {
                    self.close_tab_asking(group, i);
                }
                self.close_next_queued();
            }
            Some(AfterSave::Quit)
                if !self.buffers.any_saving() && self.save_as_queue.is_empty() && !self.save_as_pending() =>
            {
                self.after_save = None;
                self.request_quit();
            }
            _ => {}
        }
    }

    pub(super) fn request_quit(&mut self) {
        if self.buffers.any_saving() {
            self.after_save = Some(AfterSave::Quit);
            self.notify(Level::Info, "Waiting for saves to finish…".into());
            return;
        }
        let dirty = self.buffers.dirty();
        if dirty.is_empty() {
            self.should_quit = true;
        } else {
            self.prompt = Some(Prompt::SaveAllBeforeQuit { buffers: dirty });
        }
    }

    pub(super) fn save_all_then_quit(&mut self, ids: Vec<BufferId>) {
        self.after_save = Some(AfterSave::Quit);
        self.save_batch(ids, true);
    }

    /// Saves `ids`: files at once, untitled buffers one Save As prompt after another. With
    /// `quit`, a refused save (read-only) stops the lot.
    pub(super) fn save_batch(&mut self, ids: Vec<BufferId>, quit: bool) {
        self.save_as_queue.clear();
        for id in ids {
            if self.buffers.get(id).is_some_and(Buffer::is_untitled) {
                self.save_as_queue.push_back(id);
                continue;
            }
            self.save(id);
            if quit && self.after_save.is_none() {
                self.save_as_queue.clear();
                return;
            }
        }
        self.next_save_as();
    }
}

/// The Save As prompt's input: `text` selected, so typing replaces it.
fn save_as_input(buffer: BufferId, text: String) -> Input {
    let mut input = Input::new(InputKind::SaveAs { buffer }, text);
    input.field.select_all();
    input
}

pub(super) fn apply_goto(view: &mut View, rope: &Rope, goto: &Goto, tab_width: usize) {
    match goto {
        Goto::Cursor(line, col) => place_cursor(view, rope, (*line, *col), tab_width),
        Goto::Match { line, range } => select_in_line(view, rope, *line, range),
        Goto::Problem { place, select } => {
            let clamp = |b: ByteIdx| ByteIdx(rope.floor_char_boundary(b.0.min(rope.len())));
            let (start, end) = match *place {
                Place::Text { start, end } => (clamp(start), clamp(end)),
                Place::Lsp { start, end, encoding } => (
                    pos::from_lsp_pos(rope, start, encoding),
                    pos::from_lsp_pos(rope, end, encoding),
                ),
            };
            let end = end.max(start);
            let head = if *select { end } else { start };
            view.selections = Selections::single(Selection::new(start, head));
            view.reveal_range = Some((start, end));
        }
        Goto::Place(p) => super::navigation::place_view(view, rope, p),
    }
}

/// Selects `range` (byte offsets) on 0-based line `line` and centres it if it's off screen. The
/// line, the offsets (to the line's end) and char boundaries are clamped: the text may have
/// changed since the search.
fn select_in_line(view: &mut View, rope: &Rope, line: usize, range: &Range<usize>) {
    let line = line.min(pos::line_count(rope) - 1);
    let (start, end, _) = pos::line_bounds(rope, line);
    let at = |offset: usize| ByteIdx(rope.floor_char_boundary(start.0 + offset.min(end.0 - start.0)));
    let (anchor, head) = (at(range.start), at(range.end.max(range.start)));
    view.selections = Selections::single(Selection::new(anchor, head));
    view.reveal_range = Some((anchor, head));
}

/// Puts a single cursor at a 1-based line and display column (both clamped) and scrolls to it.
pub(super) fn place_cursor(view: &mut View, rope: &Rope, (line, col): (usize, usize), tab_width: usize) {
    let line = line.saturating_sub(1).min(pos::line_count(rope) - 1);
    let at = pos::byte_at_col(rope, line, DisplayCol(col.saturating_sub(1)), tab_width);
    view.selections = Selections::single(Selection::cursor(at));
    view.reveal_cursor = true;
}
