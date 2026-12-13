//! "Go to Symbol in Editor" (quick open's `@` mode, Cmd+Shift+O): asks the server for the active
//! file's `documentSymbol`s once, filters the flat list (`symbols::flatten`) as the input
//! changes, previews the selected symbol (scrolls the editor, the cursor stays) and goes there
//! on Enter (recorded for back / forward). Closing the palette any other way puts the scroll back.

use serde_json::Value;

use super::lsp::{Pending, Request};
use super::{App, Focus};
use crate::buffer::BufferId;
use crate::buffer::pos::{self, ByteIdx, PosEncoding};
use crate::palette::{self, Action, Row};
use crate::selection::{Selection, Selections};
use crate::symbols::{self, FlatSymbol};

/// Shown when the file has no symbol list to offer.
pub(super) const NO_SYMBOLS: &str = "No symbol information for this file";

/// One run of the `@` mode.
pub(super) struct SymbolPick {
    buffer: BufferId,
    /// `None` until the answer comes.
    items: Option<Vec<FlatSymbol>>,
    encoding: PosEncoding,
    /// No server, no `documentSymbol` support or the request failed.
    unavailable: bool,
    /// The view's scroll when the mode opened: `top_line`, `top_row`, `left_col`.
    scroll: (usize, usize, usize),
}

impl App {
    /// Rows and hint for the `@` mode's `query`; the first call of a run asks the server.
    pub(super) fn symbol_rows(&mut self, query: &str) -> (Vec<Row>, Option<String>) {
        if self
            .symbol_pick
            .as_ref()
            .is_none_or(|k| Some(k.buffer) != self.active_buffer_id())
        {
            self.end_symbol_pick(true);
            self.begin_symbol_pick();
        }
        let Some(pick) = &self.symbol_pick else {
            return (Vec::new(), Some(NO_SYMBOLS.into()));
        };
        if pick.unavailable {
            return (Vec::new(), Some(NO_SYMBOLS.into()));
        }
        let Some(items) = &pick.items else {
            return (Vec::new(), Some("Loading symbols…".into()));
        };
        let rows = palette::symbol_rows(query, items);
        let hint = if items.is_empty() {
            Some("No symbols in this file".into())
        } else if rows.is_empty() {
            Some("No matching symbols".into())
        } else {
            None
        };
        (rows, hint)
    }

    /// Opens the `@` list with `items` as its symbols (no request) and row `select` chosen: the
    /// breadcrumbs' sibling picker. Moving previews, Enter jumps and Esc restores as ever.
    pub(super) fn open_symbol_list(&mut self, items: Vec<FlatSymbol>, encoding: PosEncoding, select: Option<usize>) {
        let Some(tab) = self.group().active_tab() else { return };
        let scroll = (tab.view.top_line(), tab.view.top_row(), tab.view.left_col);
        let buffer = tab.buffer;
        self.end_symbol_pick(true);
        self.end_workspace_pick();
        self.symbol_pick = Some(SymbolPick {
            buffer,
            items: Some(items),
            encoding,
            unavailable: false,
            scroll,
        });
        self.palette = Some(palette::Palette::new(palette::Picker::QuickOpen, "@"));
        self.refresh_palette();
        if let Some(i) = select
            && let Some(p) = &mut self.palette
        {
            p.select(i);
            self.preview_symbol();
        }
    }

    pub(super) fn active_buffer_id(&self) -> Option<BufferId> {
        self.group().active_tab().map(|t| t.buffer)
    }

    /// Saves the scroll and sends the request (`symbol_pick` stays `None` on a tab without text).
    fn begin_symbol_pick(&mut self) {
        let Some((group, buffer, at)) = self.lsp_target() else {
            return;
        };
        let Some(tab) = self.group().active_tab() else { return };
        let scroll = (tab.view.top_line(), tab.view.top_row(), tab.view.left_col);
        let mut pick = SymbolPick {
            buffer,
            items: None,
            encoding: PosEncoding::default(),
            unavailable: false,
            scroll,
        };
        self.symbol_pick = None;
        pick.unavailable = !self.send_symbols_request((group, buffer, at));
        self.symbol_pick = Some(pick);
    }

    fn send_symbols_request(&mut self, target: (crate::layout::GroupId, BufferId, ByteIdx)) -> bool {
        self.send_doc_request(
            target,
            "textDocument/documentSymbol",
            super::claude_lsp::supports_document_symbols,
            Request::DocumentSymbols,
            Value::Null,
        )
    }

    /// A pending `documentSymbol` request of `buffer` was dropped as stale (the text changed
    /// while it was in flight): the open list still waiting for it asks again.
    pub(super) fn symbols_rerequest(&mut self, buffer: BufferId) {
        if self.palette.is_none()
            || !self
                .symbol_pick
                .as_ref()
                .is_some_and(|k| k.items.is_none() && k.buffer == buffer)
        {
            return;
        }
        let Some(target) = self.lsp_target().filter(|t| t.1 == buffer) else {
            return;
        };
        let sent = self.send_symbols_request(target);
        if let Some(pick) = &mut self.symbol_pick {
            pick.unavailable = !sent;
        }
        self.refresh_palette();
    }

    /// Whether an answer for `buffer` at `revision` is the one the open list waits for.
    pub(super) fn symbols_request_current(&self, buffer: BufferId, revision: u64) -> bool {
        self.palette.is_some()
            && self.symbol_pick.as_ref().is_some_and(|k| {
                k.items.is_none()
                    && k.buffer == buffer
                    && self.buffers.get(buffer).is_some_and(|b| b.revision() == revision)
            })
    }

    pub(super) fn symbols_answer(&mut self, p: &Pending, value: &Value) {
        let Some(pick) = &mut self.symbol_pick else { return };
        pick.items = Some(symbols::flatten(&symbols::document(value)));
        pick.encoding = p.encoding;
        self.refresh_palette();
    }

    pub(super) fn symbols_failed(&mut self) {
        let Some(pick) = &mut self.symbol_pick else { return };
        pick.unavailable = true;
        self.refresh_palette();
    }

    /// The selected row's symbol as a range of the pick's buffer.
    fn selected_symbol(&self) -> Option<(&SymbolPick, ByteIdx)> {
        let pick = self.symbol_pick.as_ref()?;
        let Action::GoToSymbol(i) = self.palette.as_ref()?.selected_row()?.action else {
            return None;
        };
        let start = pick.items.as_ref()?.get(i)?.start;
        let rope = &self.buffers.get(pick.buffer)?.rope;
        Some((pick, pos::from_lsp_pos(rope, start, pick.encoding)))
    }

    /// Scrolls the editor to the selected symbol (the cursor stays).
    pub(super) fn preview_symbol(&mut self) {
        let Some((pick, at)) = self.selected_symbol() else {
            return;
        };
        let buffer = pick.buffer;
        let Some(buf) = self.buffers.get(buffer) else { return };
        let (rope, tab_width) = (buf.rope.clone(), self.settings.for_buffer(buf).tab_width);
        if let Some(tab) = self.group_mut().active_tab_mut()
            && tab.buffer == buffer
        {
            tab.view.reveal_in_center(&rope, at, at, tab_width);
        }
    }

    /// Ends the run: `restore` puts the scroll back (the palette closed without a pick).
    pub(super) fn end_symbol_pick(&mut self, restore: bool) {
        let Some(pick) = self.symbol_pick.take() else { return };
        self.cancel_requests(|p| p.request == Request::DocumentSymbols);
        if !restore {
            return;
        }
        let Some(buf) = self.buffers.get(pick.buffer) else {
            return;
        };
        let rope = buf.rope.clone();
        if let Some(tab) = self.group_mut().active_tab_mut()
            && tab.buffer == pick.buffer
        {
            tab.view.set_top(&rope, pick.scroll.0, pick.scroll.1);
            tab.view.left_col = pick.scroll.2;
        }
    }

    /// Enter on the selected symbol: the cursor goes to its name.
    pub(super) fn accept_symbol(&mut self) {
        let Some((pick, at)) = self.selected_symbol() else {
            return;
        };
        let buffer = pick.buffer;
        self.end_symbol_pick(false);
        self.close_palette();
        self.nav_jump();
        if let Some(tab) = self.group_mut().active_tab_mut()
            && tab.buffer == buffer
        {
            tab.view.selections = Selections::single(Selection::cursor(at));
            tab.view.reveal_cursor = true;
            self.ui.focus = Focus::Editor;
        }
        if let Some(buf) = self.buffers.get_mut(buffer) {
            buf.seal_undo();
        }
    }
}
