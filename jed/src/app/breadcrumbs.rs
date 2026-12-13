//! Breadcrumbs (`breadcrumbs` setting): the row above each text editor with the file's path and
//! the symbols enclosing the cursor (model: `breadcrumbs`; drawn by `ui/breadcrumbs.rs` and
//! jed-gui from `crumbs`). Sticky scroll (`sticky_scroll`) reads the same outlines
//! (`State::sticky_lines`, called by `editor_rows` through `Overlay::sticky`; `sticky_click`).
//!
//! - Source of the symbols: the server's `documentSymbol` outline when the buffer's document is
//!   open on a running server that offers it (`Doc::outline`, kept per buffer), else the parse
//!   tree (`breadcrumbs::ts_chain`: the last chain is shown while the tree is behind the text).
//!   Separate from the `@` mode's request (`symbol_pick`), which asks again whenever it opens.
//! - `check_breadcrumbs` runs after every event: while the setting is on, each buffer shown as a
//!   group's active tab with such a server gets a `Doc`; a new one is due at once, an edit makes
//!   it due `DELAY` after the last one (`Timer::Breadcrumbs` -> `breadcrumbs_tick`). A newer
//!   request replaces the older (`Request::Breadcrumbs`, never cancelled by the cursor); the last
//!   answer stays until the next, its positions read in the current text. Turning the setting off
//!   or losing the server drops the outline.
//! - A click on a symbol crumb opens the `@` list with that crumb's siblings in it
//!   (`open_symbol_list`): moving previews, Enter jumps, Esc restores.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::lsp::{Pending, Request};
use super::{App, Focus, claude_lsp};
use crate::breadcrumbs::{self, Item, Scope};
use crate::buffer::pos::{self, ByteIdx, PosEncoding};
use crate::buffer::{Buffer, BufferId};
use crate::layout::GroupId;
use crate::lsp::ServerId;
use crate::selection::{Selection, Selections};
use crate::symbols::{self, Symbol};
use crate::syntax::Language;

/// How long after the last edit the outline is asked for again.
pub const DELAY: Duration = Duration::from_millis(300);

struct Outline {
    symbols: Vec<Symbol>,
    encoding: PosEncoding,
}

struct Doc {
    server: ServerId,
    /// The language and path the document was opened with: a change drops the outline.
    language: Language,
    path: PathBuf,
    /// The buffer revision last seen (an edit sets `deadline`).
    seen: u64,
    deadline: Option<Instant>,
    outline: Option<Outline>,
}

#[derive(Default)]
pub struct State {
    docs: HashMap<BufferId, Doc>,
    /// The last chain read from a parse tree, shown while the tree is behind the text.
    stale: HashMap<BufferId, Vec<Scope>>,
}

impl State {
    pub fn deadline(&self) -> Option<Instant> {
        self.docs.values().filter_map(|d| d.deadline).min()
    }

    /// Tests: a document of buffer `id` whose outline is due at `at`.
    #[cfg(test)]
    pub fn test_arm(&mut self, id: BufferId, at: Instant) {
        self.docs.insert(
            id,
            Doc {
                server: ServerId::none(),
                language: Language::default(),
                path: PathBuf::new(),
                seen: 0,
                deadline: Some(at),
                outline: None,
            },
        );
    }

    /// Tests: the names of the buffer's outline's top level (`None` before its first answer).
    #[cfg(test)]
    pub fn test_outline(&self, id: BufferId) -> Option<Vec<String>> {
        let o = self.docs.get(&id)?.outline.as_ref()?;
        Some(o.symbols.iter().map(|s| s.name.clone()).collect())
    }

    /// The scopes enclosing `at` from the outline, else the parse tree (none without either),
    /// outermost first; no state touched.
    fn chain_at(&self, id: BufferId, buf: &Buffer, at: ByteIdx) -> Vec<Scope> {
        if let Some(o) = self.docs.get(&id).and_then(|d| d.outline.as_ref()) {
            return breadcrumbs::enclosing(&o.symbols, pos::lsp_pos(&buf.rope, at, o.encoding));
        }
        match buf.syntax.tree() {
            Some(tree) => breadcrumbs::ts_chain(tree, &buf.rope, buf.syntax.language(), at),
            None => Vec::new(),
        }
    }

    /// Sticky scroll: the lines to pin over the top of `buf`'s editor whose first drawn line is
    /// `top`, outermost first, at most `max` (the outermost dropped beyond it). They are the name
    /// lines of the scopes holding the start of `top` that begin above it, one per line, and a
    /// scope that ends before the first row left under the stack is not pinned. O(depth · log n).
    pub fn sticky_lines(&self, id: BufferId, buf: &Buffer, top: usize, max: usize) -> Vec<usize> {
        if max == 0 || top == 0 {
            return Vec::new();
        }
        let at = pos::line_start(&buf.rope, top);
        let mut scopes: Vec<(usize, usize)> = Vec::new();
        for s in self.chain_at(id, buf, at) {
            let first = s.name_at.line as usize;
            let end = s.range.1;
            let last = if end.character == 0 && end.line > s.range.0.line {
                end.line - 1
            } else {
                end.line
            } as usize;
            if first < top && scopes.last().is_none_or(|&(l, _)| l < first) {
                scopes.push((first, last));
            }
        }
        // The rows under the stack are lines `top..top + len`: a scope over before the first
        // one after them is unpinned (inner scopes end first, so popping from the end is stable).
        while scopes.last().is_some_and(|&(_, last)| last < top + scopes.len()) {
            scopes.pop();
        }
        let skip = scopes.len().saturating_sub(max);
        scopes[skip..].iter().map(|&(first, _)| first).collect()
    }

    /// The symbols enclosing `cursor` in `buf`, outermost first.
    fn chain(&mut self, id: BufferId, buf: &Buffer, cursor: ByteIdx) -> Vec<Scope> {
        if let Some(o) = self.docs.get(&id).and_then(|d| d.outline.as_ref()) {
            let at = pos::lsp_pos(&buf.rope, cursor, o.encoding);
            return breadcrumbs::enclosing(&o.symbols, at);
        }
        match buf.syntax.tree() {
            Some(tree) => {
                let chain = breadcrumbs::ts_chain(tree, &buf.rope, buf.syntax.language(), cursor);
                if self.stale.get(&id) != Some(&chain) {
                    self.stale.insert(id, chain.clone());
                }
                chain
            }
            None => self.stale.get(&id).cloned().unwrap_or_default(),
        }
    }

    /// The crumbs of `buf`'s row: its path below `root`, then the symbols around `cursor`.
    pub fn crumbs(&mut self, id: BufferId, buf: &Buffer, cursor: ByteIdx, root: &Path) -> Vec<Item> {
        let mut out = Vec::new();
        let segment = |text: String| Item {
            text,
            icon: None,
            depth: None,
        };
        if buf.has_file() {
            match buf.path.strip_prefix(root) {
                Ok(rel) => out.extend(
                    rel.components()
                        .map(|c| segment(c.as_os_str().to_string_lossy().into_owned())),
                ),
                Err(_) => out.push(segment(buf.name())),
            }
        } else {
            out.push(segment(buf.name()));
        }
        for (i, s) in self.chain(id, buf, cursor).into_iter().enumerate() {
            out.push(Item {
                text: s.name,
                icon: Some(symbols::icon(s.kind)),
                depth: Some(i),
            });
        }
        out
    }
}

impl App {
    /// Whether the buffers on show are asked for their outline: breadcrumbs and sticky scroll
    /// both read it.
    fn outlines_wanted(&self) -> bool {
        self.settings.breadcrumbs || self.settings.sticky_scroll
    }

    /// Whether group `group`'s editor shows the breadcrumbs row (the setting, a text tab).
    pub(crate) fn breadcrumbs_shown(&self, group: GroupId) -> bool {
        self.settings.breadcrumbs
            && !crate::group::is_terminal_group(group)
            && self.groups.get(group).is_some_and(|g| g.active_tab().is_some())
    }

    /// The crumbs of group `group`'s active text tab (empty for any other).
    pub(crate) fn group_crumbs(&mut self, group: GroupId) -> Vec<Item> {
        let Some(tab) = self.groups.get(group).and_then(|g| g.active_tab()) else {
            return Vec::new();
        };
        let (id, cursor) = (tab.buffer, tab.view.selections.primary().head);
        let Some(buf) = self.buffers.get(id) else {
            return Vec::new();
        };
        self.breadcrumbs.crumbs(id, buf, cursor, &self.workspace.root)
    }

    /// After every event: the buffers on show follow their servers, and edits arm the debounce.
    pub(super) fn check_breadcrumbs(&mut self) {
        if !self.outlines_wanted() || !self.lsp.started() {
            self.breadcrumbs.docs.clear();
            self.breadcrumbs.stale.clear();
            return;
        }
        let now = Instant::now();
        let shown: Vec<BufferId> = self
            .groups
            .ids()
            .into_iter()
            .filter_map(|g| self.groups.get(g)?.active_tab().map(|t| t.buffer))
            .collect();
        self.breadcrumbs
            .docs
            .retain(|id, _| shown.contains(id) && self.buffers.get(*id).is_some());
        self.breadcrumbs.stale.retain(|id, _| self.buffers.get(*id).is_some());
        for id in shown {
            let server = self
                .lsp
                .server_of(id)
                .filter(|(_, _, caps)| claude_lsp::supports_document_symbols(caps))
                .map(|(s, ..)| s);
            let (Some(server), Some(buf)) = (server, self.buffers.get(id)) else {
                self.breadcrumbs.docs.remove(&id);
                continue;
            };
            let (revision, language) = (buf.revision(), buf.syntax.language());
            match self.breadcrumbs.docs.get_mut(&id) {
                Some(d) if d.server == server && d.language == language && d.path == buf.path => {
                    if d.seen != revision {
                        d.seen = revision;
                        d.deadline = Some(now + DELAY);
                    }
                }
                _ => {
                    self.breadcrumbs.docs.insert(
                        id,
                        Doc {
                            server,
                            language,
                            path: buf.path.clone(),
                            seen: revision,
                            deadline: Some(now),
                            outline: None,
                        },
                    );
                }
            }
        }
    }

    /// The debounce passed: the due buffers ask.
    pub(super) fn breadcrumbs_tick(&mut self, now: Instant) {
        let due: Vec<BufferId> = self
            .breadcrumbs
            .docs
            .iter()
            .filter(|(_, d)| d.deadline.is_some_and(|t| t <= now))
            .map(|(id, _)| *id)
            .collect();
        for id in due {
            if let Some(d) = self.breadcrumbs.docs.get_mut(&id) {
                d.deadline = None;
            }
            self.lsp.sync_documents(&mut self.buffers);
            let place = (self.groups.active, id, ByteIdx(0));
            self.send_doc_request(
                place,
                "textDocument/documentSymbol",
                claude_lsp::supports_document_symbols,
                Request::Breadcrumbs { buffer: id },
                Value::Null,
            );
        }
    }

    /// The answer to a `Request::Breadcrumbs`: the buffer's outline.
    pub(super) fn breadcrumbs_answer(&mut self, p: &Pending, value: &Value) {
        let Some(doc) = self
            .breadcrumbs
            .docs
            .get_mut(&p.buffer)
            .filter(|d| d.server == p.server)
        else {
            return;
        };
        doc.outline = Some(Outline {
            symbols: symbols::document(value),
            encoding: p.encoding,
        });
        self.needs_redraw = true;
    }

    /// A `Request::Breadcrumbs` failed: a routine error (cancelled, content modified) asks again
    /// after the delay unless a newer request is out; the old outline stays.
    pub(super) fn breadcrumbs_failed(&mut self, buffer: BufferId, routine: bool) {
        let pending = self
            .requests
            .values()
            .any(|p| matches!(p.request, Request::Breadcrumbs { buffer: b } if b == buffer));
        if routine
            && !pending
            && let Some(d) = self.breadcrumbs.docs.get_mut(&buffer)
            && d.deadline.is_none()
        {
            d.deadline = Some(Instant::now() + DELAY);
        }
    }

    /// A click on a pinned line of group `group`'s editor (`MouseTarget::StickyLine`): focuses
    /// the group and takes the cursor to the line's first character (a recorded jump), centred
    /// so it shows below the pinned rows.
    pub(super) fn sticky_click(&mut self, group: GroupId, line: usize) {
        self.focus_group(group);
        let Some(tab) = self.group().active_tab() else { return };
        let id = tab.buffer;
        let Some(buf) = self.buffers.get(id) else { return };
        if line >= pos::line_count(&buf.rope) {
            return;
        }
        let at = pos::first_non_blank(&buf.rope, line);
        let (rope, tab_width) = (buf.rope.clone(), self.settings.for_buffer(buf).tab_width);
        self.nav_jump();
        if let Some(tab) = self.group_mut().active_tab_mut() {
            tab.view.selections = Selections::single(Selection::cursor(at));
            tab.view.reveal_in_center(&rope, at, at, tab_width);
        }
        if let Some(buf) = self.buffers.get_mut(id) {
            buf.seal_undo();
        }
        self.ui.focus = Focus::Editor;
    }

    /// A click on crumb `depth` of group `group`'s row (`None`: a path crumb): focuses the group
    /// and, on a symbol, lists the symbols beside it in the `@` list with the crumb's selected.
    pub(super) fn breadcrumb_click(&mut self, group: GroupId, depth: Option<usize>) {
        self.focus_group(group);
        let Some(depth) = depth else { return };
        let Some(tab) = self.group().active_tab() else { return };
        let (id, cursor) = (tab.buffer, tab.view.selections.primary().head);
        let Some(buf) = self.buffers.get(id) else { return };
        let chain = self.breadcrumbs.chain(id, buf, cursor);
        let Some(here) = chain.get(depth) else { return };
        let (items, encoding) = match self.breadcrumbs.docs.get(&id).and_then(|d| d.outline.as_ref()) {
            Some(o) => {
                let at = pos::lsp_pos(&buf.rope, cursor, o.encoding);
                (breadcrumbs::level(&o.symbols, at, depth), o.encoding)
            }
            None => {
                let Some(tree) = buf.syntax.tree() else { return };
                let lang = buf.syntax.language();
                (
                    breadcrumbs::ts_level(tree, &buf.rope, lang, cursor, depth),
                    PosEncoding::Utf8,
                )
            }
        };
        if items.is_empty() {
            return;
        }
        let current = items.iter().position(|s| s.start == here.name_at);
        self.open_symbol_list(items, encoding, current);
    }
}
