//! Language servers from the app's side: starting the ones open files need, their events,
//! requests and their answers, and stopping them on quit. The servers themselves live in
//! `crate::lsp`.
//!
//! Requests: `send_request` asks about a position in a buffer shown in a group and keeps a
//! `Pending` in `App::requests` by (server, id). A newer request of the same kind replaces
//! (cancels: `$/cancelRequest`) the older one; after every input event `check_requests` cancels
//! those whose place moved on (an edit, the cursor or the mouse elsewhere); an answer is taken
//! only while its request is still pending and current, and goes to its kind's handler; a server
//! that fails or exits drops its pending requests (it answers none of them).

use lsp_types::ServerCapabilities;
use serde_json::Value;

use super::App;
use crate::buffer::BufferId;
use crate::buffer::pos::{ByteIdx, PosEncoding};
use crate::code_action::Purpose;
use crate::layout::GroupId;
use crate::lsp::rpc::RpcError;
use crate::lsp::{Event, Sent, ServerId, Source};
use crate::syntax::Language;

/// The idle clock (`[lsp] idle_stop_minutes`): when the user last did something.
#[derive(Debug)]
pub(super) struct IdleClock {
    /// The last key, mouse event, paste or focus gained (not output, file changes or server
    /// traffic).
    pub last_input: std::time::Instant,
}

impl Default for IdleClock {
    fn default() -> Self {
        Self {
            last_input: std::time::Instant::now(),
        }
    }
}

/// What a pending request is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Request {
    /// Hover: for the mouse resting on `word` (`Some`: the run under the pointer), else for the
    /// cursor (the command).
    Hover { word: Option<(ByteIdx, ByteIdx)> },
    /// Go to definition of `word` (the name under the cursor, for the "not found" message).
    Definition { word: String },
    /// Completion at the cursor; `app.completion.ask` with this generation holds where it was
    /// asked (current while the cursor stays in that word: typing on doesn't make it stale).
    Completion { generation: u64 },
    /// `completionItem/resolve` for item `index` of the list `generation`: current while that list
    /// is shown; with `accepted`, the item was inserted leaving the buffer at that revision, and
    /// the answer's additional edits go in while it still is.
    Resolve {
        generation: u64,
        index: usize,
        accepted: Option<u64>,
    },
    /// Find references to `word` (the name under the cursor, for the title and messages).
    References { word: String },
    /// `textDocument/prepareRename` at the cursor; `word` is the name there (offered when the
    /// server answers `defaultBehavior`).
    PrepareRename { word: String },
    /// `textDocument/rename` of `old` to `new` (for the messages).
    Rename { old: String, new: String },
    /// `textDocument/formatting` of the whole document: current like hover / definition (VS Code
    /// cancels formatting when the text or the cursor changes).
    Format,
    /// clangd's `textDocument/switchSourceHeader` for the active file: no answer (`null`) or an
    /// error falls back to the folder search (`app/switch_header.rs`).
    SwitchHeader,
    /// `textDocument/codeAction` for `range`, for the list (Cmd+.), the lightbulb or the hover
    /// (current while its popup is): each purpose its own kind.
    CodeActions {
        purpose: Purpose,
        range: (ByteIdx, ByteIdx),
    },
    /// `codeAction/resolve` of the action accepted (`code_actions.resolving`).
    ResolveAction,
    /// `workspace/executeCommand` of an applied action's command (`title`, for a failure's
    /// message): always current (its edits come as the server's `workspace/applyEdit`).
    ExecuteCommand { title: String },
    /// `textDocument/semanticTokens/full` (or `full/delta`) of `buffer`'s document as sent in
    /// `version`: never stale, the answer is read in that version's text and mapped forward.
    SemanticTokens {
        buffer: BufferId,
        version: i32,
        delta: bool,
    },
    /// `textDocument/diagnostic` of `buffer`'s document as sent in `version`: never stale (the
    /// marks are read in that version's text and mapped forward); `trigger`: an edit or opening
    /// asked, so the server's other documents are asked again when it has file dependencies.
    Diagnostics {
        buffer: BufferId,
        version: i32,
        trigger: super::diagnostics_pull::Trigger,
    },
    /// `textDocument/documentSymbol` for quick open's `@` mode (`app/symbol_pick.rs`): current
    /// while that list waits for it, whatever the cursor does.
    DocumentSymbols,
    /// `textDocument/documentSymbol` of `buffer` for its breadcrumbs (`app/breadcrumbs.rs`): never
    /// cancelled by the cursor or an edit (the outline is read in the current text); a newer one
    /// for the buffer replaces it.
    Breadcrumbs { buffer: BufferId },
    /// `workspace/symbol` for quick open's `#` mode (`app/workspace_symbol_pick.rs`): current
    /// while that mode's latest request has this `generation`; a newer one cancels it.
    WorkspaceSymbols { generation: u64 },
    /// `textDocument/signatureHelp` (`app/signature.rs`): current while it is the latest ask and
    /// the editor still shows its buffer, whatever the cursor does.
    Signature { generation: u64 },
    /// A query for Claude (`app/claude_lsp.rs`): `ask` numbers the waiting `Responder`. Never
    /// cancelled by the cursor, a tab switch or a newer request (several run at once); an edit,
    /// the deadline or the connection closing cancels it, and each of those answers the responder.
    Claude { ask: u64 },
}

impl Request {
    fn same_kind(&self, other: &Request) -> bool {
        match (self, other) {
            (Request::CodeActions { purpose: a, .. }, Request::CodeActions { purpose: b, .. }) => a == b,
            (Request::SemanticTokens { buffer: a, .. }, Request::SemanticTokens { buffer: b, .. }) => a == b,
            (Request::Diagnostics { buffer: a, .. }, Request::Diagnostics { buffer: b, .. }) => a == b,
            (Request::Breadcrumbs { buffer: a }, Request::Breadcrumbs { buffer: b }) => a == b,
            (Request::Claude { ask: a }, Request::Claude { ask: b }) => a == b,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }
}

/// A request waiting for its answer, and where it was asked.
#[derive(Debug, Clone)]
pub(super) struct Pending {
    pub request: Request,
    /// The server it went to.
    pub server: ServerId,
    pub group: GroupId,
    pub buffer: BufferId,
    /// The buffer's revision when sent: an edit since makes the answer stale.
    pub revision: u64,
    pub at: ByteIdx,
    /// The server's position encoding, to read the answer.
    pub encoding: PosEncoding,
}

impl App {
    /// Starts (or stops) servers to match the open files' languages, `.workspace` `[lsp.*]` and
    /// trust, then brings their documents up to date (`didOpen` / `didChange` / `didClose`:
    /// `lsp::documents`). Runs each event-loop turn once `start` has run; the servers only after
    /// `servers_dirty` is set (a buffer added, languages re-detected, `.workspace` reloaded,
    /// trust decided).
    pub(super) fn sync_servers(&mut self) {
        if !self.lsp.started() {
            return;
        }
        if self.servers_dirty {
            self.servers_dirty = false;
            self.start_servers();
        }
        self.lsp.sync_documents(&mut self.buffers);
        self.drop_cleared_diagnostics();
        self.claude_lsp_check();
        // Each turn: a document just opened (or a server just running) is due at once.
        self.check_semantic();
        self.check_breadcrumbs();
        self.check_pull();
    }

    /// User input: resets the idle clock (one store) and, if the servers were stopped for
    /// idleness, starts them again before the event is handled, so a request it makes waits
    /// for them as during startup.
    pub(super) fn note_input(&mut self) {
        self.lsp_idle.last_input = std::time::Instant::now();
        self.wake_servers();
    }

    /// Starts the idle-stopped servers again (user input, a Claude query).
    pub(super) fn wake_servers(&mut self) {
        if self.lsp.idle_stopped().is_empty() {
            return;
        }
        if self.lsp.wake(&self.workspace.root, &self.workspace.config, self.trust) {
            tracing::info!("language servers restarting after idle");
        }
        // `sync_documents` sends `didOpen` once they run.
        self.servers_dirty = true;
        self.drop_cleared_diagnostics();
    }

    /// When the idle stop is due: `idle_stop_minutes` after the last input, while a server
    /// is starting or running.
    pub(super) fn lsp_idle_deadline(&self) -> Option<std::time::Instant> {
        let after = self.workspace.lsp_idle_stop()?;
        self.lsp
            .servers()
            .iter()
            .any(|s| !matches!(s.state, crate::lsp::State::Failed))
            .then(|| self.lsp_idle.last_input + after)
    }

    /// The idle deadline passed (the loop's timer; `now` injected by tests): stops the servers
    /// if the setting still says so.
    pub(super) fn lsp_idle_tick(&mut self, now: std::time::Instant) {
        let Some(after) = self.workspace.lsp_idle_stop() else {
            return;
        };
        if now.saturating_duration_since(self.lsp_idle.last_input) < after {
            return;
        }
        let stopped = self.lsp.idle_stop(after);
        if stopped.is_empty() {
            return;
        }
        // They answer none of them now.
        self.requests.retain(|(s, _), _| !stopped.contains(s));
        self.claude_lsp_check();
    }

    fn start_servers(&mut self) {
        let mut languages: Vec<Language> = Vec::new();
        // A log tab has no document to open: its Plain Text mustn't start a `[lsp.plaintext]`.
        for (_, buf) in self.buffers.iter().filter(|(_, b)| b.has_file()) {
            let l = buf.syntax.language();
            if !languages.contains(&l) {
                languages.push(l);
            }
        }
        self.lsp
            .sync(&self.workspace.root, &languages, &self.workspace.config, self.trust);
        // A server `sync` restarted or stopped answers none of its requests.
        let servers = self.lsp.servers();
        self.requests.retain(|(id, _), _| servers.iter().any(|s| s.id == *id));
    }

    /// Records a hover request to `server` that is never answered.
    #[cfg(test)]
    pub fn test_track_request(&mut self, server: ServerId) {
        let (group, buffer) = (
            self.groups.ids()[0],
            self.groups.active_group().active_tab().unwrap().buffer,
        );
        let sent = Sent {
            server,
            id: 1,
            encoding: Default::default(),
        };
        self.track_request(sent, Request::Hover { word: None }, (group, buffer, ByteIdx::default()));
    }

    pub(super) fn lsp_event(&mut self, event: Event) {
        match event {
            Event::Diagnostics { server, published } => {
                let buffer = self.buffers.find_path(&published.path);
                if self.lsp.publish(server, Source::Push, *published, &mut self.buffers) {
                    self.needs_redraw = true;
                    if let Some(id) = buffer {
                        self.diagnostics_changed(id);
                    }
                }
            }
            Event::ServerRequest {
                server,
                id,
                method,
                params,
            } => self.server_request(server, id, &method, &params),
            Event::Response { server, id, result } => match self.requests.remove(&(server, id)) {
                Some(p) => self.answer(p, result),
                None => tracing::debug!(id, "answer to a request nobody waits for (cancelled or replaced)"),
            },
            Event::Notification { server, method, .. } if method == super::semantic::REFRESH => {
                self.semantic_refresh(server);
            }
            Event::Notification { server, method, .. } if method == super::diagnostics_pull::REFRESH => {
                self.pull_refresh(server);
            }
            Event::Notification { server, method, params } if method == super::semantic::INACTIVE => {
                self.semantic_inactive(server, &params);
            }
            event => {
                if let Event::Failed { server, .. } | Event::Exited { server, .. } = &event {
                    // It answers none of them now.
                    self.requests.retain(|(s, _), _| s != server);
                }
                if let Some(notice) = self.lsp.handle(event) {
                    self.notify(notice.level, notice.text);
                }
            }
        }
        self.drop_cleared_diagnostics();
        self.claude_lsp_check();
    }

    /// Drops the marks of servers whose diagnostics the manager dropped (stopped, failed,
    /// crashed, restarted) from every buffer.
    pub(super) fn drop_cleared_diagnostics(&mut self) {
        for server in self.lsp.take_cleared() {
            for (_, buf) in self.buffers.iter_mut() {
                buf.diagnostics.clear(server);
                buf.diagnostics.clear(server.source(Source::Pull));
            }
            self.needs_redraw = true;
        }
    }

    /// Sends `method` about `at` in `buffer` (shown in `group`) to the server that has it open,
    /// replacing a pending request of the same kind. False when no running server has the
    /// document or `supported` says it lacks the feature.
    pub(super) fn send_request(
        &mut self,
        group: GroupId,
        buffer: BufferId,
        at: ByteIdx,
        method: &str,
        supported: fn(&ServerCapabilities) -> bool,
        request: Request,
    ) -> bool {
        self.send_request_with(group, buffer, at, method, supported, request, Value::Null)
    }

    /// `send_request` with `extra`'s fields added to the params (`textDocument`, `position`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn send_request_with(
        &mut self,
        group: GroupId,
        buffer: BufferId,
        at: ByteIdx,
        method: &str,
        supported: fn(&ServerCapabilities) -> bool,
        request: Request,
        extra: Value,
    ) -> bool {
        self.cancel_requests(|p| p.request.same_kind(&request));
        if !self.lsp.started() {
            return false;
        }
        let Some(sent) = self
            .lsp
            .request_at(&mut self.buffers, buffer, at, method, supported, extra)
        else {
            return false;
        };
        self.track_request(sent, request, (group, buffer, at));
        true
    }

    /// `send_request_with` about the whole document (no `position`; `extra`'s fields added);
    /// `at` is the cursor that makes the answer current.
    pub(super) fn send_doc_request(
        &mut self,
        (group, buffer, at): (GroupId, BufferId, ByteIdx),
        method: &str,
        supported: fn(&ServerCapabilities) -> bool,
        request: Request,
        extra: Value,
    ) -> bool {
        self.cancel_requests(|p| p.request.same_kind(&request));
        if !self.lsp.started() {
            return false;
        }
        let Some(sent) = self
            .lsp
            .request_doc(&mut self.buffers, buffer, method, supported, extra)
        else {
            return false;
        };
        self.track_request(sent, request, (group, buffer, at));
        true
    }

    /// Keeps a sent request's `Pending` until its answer.
    fn track_request(&mut self, sent: Sent, request: Request, (group, buffer, at): (GroupId, BufferId, ByteIdx)) {
        let revision = self.buffers.get(buffer).map_or(0, |b| b.revision());
        self.requests.insert(
            (sent.server, sent.id),
            Pending {
                request,
                server: sent.server,
                group,
                buffer,
                revision,
                at,
                encoding: sent.encoding,
            },
        );
    }

    /// Sends `method` with `params` as they are to `server` (a request not about a position:
    /// `completionItem/resolve`), replacing a pending request of the same kind; the `Pending` gets
    /// `group`, `buffer` and `at`. False when the server isn't running.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn send_server_request(
        &mut self,
        server: ServerId,
        encoding: PosEncoding,
        (group, buffer, at): (GroupId, BufferId, ByteIdx),
        method: &str,
        params: Value,
        request: Request,
    ) -> bool {
        self.cancel_requests(|p| p.request.same_kind(&request));
        let Some(id) = self.lsp.request(server, method, params) else {
            return false;
        };
        let revision = self.buffers.get(buffer).map_or(0, |b| b.revision());
        self.requests.insert(
            (server, id),
            Pending {
                request,
                server,
                group,
                buffer,
                revision,
                at,
                encoding,
            },
        );
        true
    }

    /// Cancels (and forgets) the pending requests `which` picks.
    pub(super) fn cancel_requests(&mut self, which: impl Fn(&Pending) -> bool) {
        let gone: Vec<(ServerId, i64)> = self
            .requests
            .iter()
            .filter(|(_, p)| which(p))
            .map(|(k, _)| *k)
            .collect();
        for (server, id) in gone {
            self.requests.remove(&(server, id));
            self.lsp.cancel(server, id);
        }
    }

    /// After an input event: cancels the requests whose place moved on.
    pub(super) fn check_requests(&mut self) {
        self.claude_lsp_check();
        let stale: Vec<(ServerId, i64)> = self
            .requests
            .iter()
            .filter(|(_, p)| !self.request_current(p))
            .map(|(k, _)| *k)
            .collect();
        let mut symbols = None;
        for (server, id) in stale {
            if let Some(p) = self.requests.remove(&(server, id))
                && p.request == Request::DocumentSymbols
            {
                symbols = Some(p.buffer);
            }
            self.lsp.cancel(server, id);
        }
        if let Some(buffer) = symbols {
            self.symbols_rerequest(buffer);
        }
    }

    /// Whether an answer to `p` still fits: the buffer unedited, and the cursor (the active view
    /// of `p.group`, still the active group) or for a mouse hover the pointer still there.
    fn request_current(&self, p: &Pending) -> bool {
        match &p.request {
            Request::Completion { generation } => return self.completion_ask_current(*generation),
            Request::Resolve {
                generation,
                accepted: None,
                ..
            } => {
                return self
                    .completion
                    .popup
                    .as_ref()
                    .is_some_and(|c| c.generation == *generation);
            }
            Request::Resolve {
                accepted: Some(revision),
                ..
            } => return self.buffers.get(p.buffer).is_some_and(|b| b.revision() == *revision),
            Request::ExecuteCommand { .. } => return true,
            Request::Signature { generation } => return self.signature_ask_current(*generation),
            Request::DocumentSymbols => return self.symbols_request_current(p.buffer, p.revision),
            Request::WorkspaceSymbols { generation } => return self.workspace_symbols_current(*generation),
            // Its own checks (`claude_lsp_check`): they answer the responder.
            Request::Claude { .. } => return true,
            Request::SemanticTokens { buffer, .. }
            | Request::Diagnostics { buffer, .. }
            | Request::Breadcrumbs { buffer } => {
                return self.buffers.get(*buffer).is_some();
            }
            Request::CodeActions {
                purpose: Purpose::Hover,
                ..
            } => {
                return self
                    .hover
                    .popup
                    .as_ref()
                    .is_some_and(|h| (h.group, h.buffer, h.revision) == (p.group, p.buffer, p.revision));
            }
            _ => {}
        }
        if self.buffers.get(p.buffer).is_none_or(|b| b.revision() != p.revision) {
            return false;
        }
        match &p.request {
            Request::Hover { word: Some(word) } => self.hover.mouse == Some((p.group, p.buffer, *word)),
            _ => self.groups.active == p.group && self.lsp_target() == Some((p.group, p.buffer, p.at)),
        }
    }

    /// An answer to a pending request: dropped when stale or an error, else handed to its kind.
    fn answer(&mut self, p: Pending, result: Result<Value, RpcError>) {
        if let Request::Claude { ask } = p.request {
            return self.claude_lsp_response(p, ask, result);
        }
        if !self.request_current(&p) {
            tracing::debug!(request = ?p.request, "stale answer dropped");
            if p.request == Request::DocumentSymbols {
                self.symbols_rerequest(p.buffer);
            }
            return;
        }
        let value = match result {
            Ok(v) => v,
            Err(e) => {
                tracing::debug!(code = e.code, "request failed: {}", e.message);
                // Cancelled or content modified (rust-analyzer while it loads the workspace):
                // dropped quietly, no "not found" or "failed" message.
                if e.is_routine() {
                    if let Request::Completion { generation } = p.request {
                        self.completion.ask.take_if(|a| a.generation == generation);
                    }
                    if let Request::CodeActions {
                        purpose: Purpose::Bulb, ..
                    } = p.request
                    {
                        self.code_actions.asking = None;
                    }
                    if let Request::SemanticTokens { buffer, .. } = p.request {
                        self.semantic_failed(buffer);
                    }
                    if let Request::Diagnostics { buffer, .. } = p.request {
                        self.pull_retry(buffer);
                    }
                    if p.request == Request::DocumentSymbols {
                        self.symbols_failed();
                    }
                    if let Request::Breadcrumbs { buffer } = p.request {
                        self.breadcrumbs_failed(buffer, true);
                    }
                    if let Request::Signature { generation } = p.request {
                        self.signature_failed(generation, true);
                    }
                    if let Request::WorkspaceSymbols { generation } = p.request {
                        self.workspace_symbols_retry(generation);
                    }
                    return;
                }
                match &p.request {
                    Request::Definition { word } => {
                        let text = super::locations::no_definition(word);
                        self.notify(super::Level::Info, text);
                    }
                    Request::Completion { generation } => self.completion_failed(*generation),
                    Request::References { word } => {
                        let text = super::locations::no_references(word);
                        self.notify(super::Level::Info, text);
                    }
                    // The server's reason (VS Code shows it as is).
                    Request::PrepareRename { .. } => {
                        let text = if e.message.is_empty() {
                            super::rename::CANT_RENAME.to_string()
                        } else {
                            e.message.clone()
                        };
                        self.notify(super::Level::Info, text);
                    }
                    Request::Rename { .. } => {
                        self.notify(super::Level::Error, format!("Rename failed: {}", e.message));
                    }
                    Request::Format => {
                        self.notify(super::Level::Error, format!("Format Document failed: {}", e.message));
                    }
                    // Not clangd (method not found) or it failed: look in the folder.
                    Request::SwitchHeader => self.switch_header_fallback(p.buffer),
                    Request::CodeActions { purpose, range } => {
                        self.code_actions_failed(&p, *purpose, *range, &e.message)
                    }
                    Request::ResolveAction => {
                        self.code_actions.resolving = None;
                        self.notify(super::Level::Error, format!("Code action failed: {}", e.message));
                    }
                    Request::ExecuteCommand { title } => {
                        self.notify(super::Level::Error, format!("'{title}' failed: {}", e.message));
                    }
                    Request::SemanticTokens { buffer, .. } => self.semantic_failed(*buffer),
                    Request::Diagnostics { .. } => tracing::debug!("pull diagnostics failed"),
                    Request::DocumentSymbols => self.symbols_failed(),
                    Request::Breadcrumbs { buffer } => self.breadcrumbs_failed(*buffer, false),
                    Request::WorkspaceSymbols { generation } => self.workspace_symbols_failed(*generation),
                    Request::Signature { generation } => self.signature_failed(*generation, false),
                    Request::Claude { .. } => {}
                    _ => {}
                }
                return;
            }
        };
        self.needs_redraw = true;
        match p.request.clone() {
            Request::Hover { word } => self.hover_answer(&p, word, &value),
            Request::Definition { word } => self.definition_answer(&p, &word, &value),
            Request::Completion { generation } => self.completion_answer(generation, &value),
            Request::Resolve {
                generation,
                index,
                accepted,
            } => self.resolve_answer(&p, generation, index, accepted, &value),
            Request::References { word } => self.references_answer(&p, &word, &value),
            Request::PrepareRename { word } => self.prepare_rename_answer(&p, &word, &value),
            Request::Rename { old, new } => self.rename_answer(&p, &old, &new, &value),
            Request::Format => self.format_answer(&p, &value),
            Request::SwitchHeader => self.switch_header_answer(&p, &value),
            Request::CodeActions { purpose, range } => self.code_actions_answer(&p, purpose, range, &value),
            Request::ResolveAction => self.resolve_action_answer(&p, &value),
            Request::ExecuteCommand { .. } => {}
            Request::SemanticTokens { version, .. } => self.semantic_answer(&p, version, &value),
            Request::Diagnostics { version, trigger, .. } => self.pull_answer(&p, version, trigger, value),
            Request::DocumentSymbols => self.symbols_answer(&p, &value),
            Request::Breadcrumbs { .. } => self.breadcrumbs_answer(&p, &value),
            Request::WorkspaceSymbols { generation } => self.workspace_symbols_answer(&p, generation, &value),
            Request::Signature { generation } => self.signature_answer(generation, &value),
            Request::Claude { .. } => {}
        }
    }

    /// Asks every server to exit and waits for them (bounded: see `lsp::Manager::shutdown`).
    /// `run` (via `shutdown`) on quit; tests call it after `Quit`.
    #[cfg_attr(not(test), allow(dead_code))] // tests
    pub async fn shutdown_servers(&mut self) {
        self.lsp.shutdown().await;
    }
}
