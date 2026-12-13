//! "Go to Symbol in Workspace" (quick open's `#` mode, palette command only: no key): asks the
//! server for `workspace/symbol` with the text after the `#`, again `DEBOUNCE` after each change
//! of it (an empty query at once), cancelling the older request (`Request::WorkspaceSymbols`
//! is current only for the latest `generation`). Rows show icon, name, container and the file;
//! Enter opens the file at the symbol (recorded for back / forward). Unlike `@` there's no
//! preview: the symbols are mostly in files that aren't open.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::App;
use super::lsp::{Pending, Request};
use crate::buffer::pos::{ByteIdx, PosEncoding};
use crate::palette::{self, Row};
use crate::problems::Place;
use crate::symbols::{self, WorkspaceItem};

/// How long the query rests before it is sent.
pub(super) const DEBOUNCE: Duration = Duration::from_millis(150);

/// How many times a cancelled / not-ready answer is asked again per run.
pub(super) const MAX_RETRIES: u32 = 5;

/// Shown when no running server offers `workspace/symbol`.
pub(super) const NO_PROVIDER: &str = "No workspace symbol provider";

/// One run of the `#` mode.
#[derive(Default)]
pub(super) struct WorkspacePick {
    /// The query last seen in the input (`None` before the first look).
    wanted: Option<String>,
    /// When `wanted` is due to be sent.
    deadline: Option<Instant>,
    /// The latest request's number, and the query it carried.
    generation: u64,
    sent: String,
    /// The last answer and the query it was for; `None` until one comes.
    items: Option<(String, Vec<WorkspaceItem>)>,
    encoding: PosEncoding,
    /// What the hint says instead of loading: no server with the feature, or a failure.
    problem: Option<&'static str>,
    /// Retries since the last answer or changed query.
    retries: u32,
}

impl App {
    /// Rows and hint for the `#` mode's `query`; a changed query is (re)sent after the debounce.
    pub(super) fn workspace_symbol_rows(&mut self, query: &str) -> (Vec<Row>, Option<String>) {
        let pick = self.workspace_pick.get_or_insert_with(Default::default);
        let changed = pick.wanted.as_deref() != Some(query);
        if changed {
            pick.wanted = Some(query.to_string());
            pick.retries = 0;
            if query.is_empty() {
                self.send_workspace_symbols();
            } else {
                pick.deadline = Some(Instant::now() + DEBOUNCE);
            }
        }
        let Some(pick) = &self.workspace_pick else {
            return (Vec::new(), None);
        };
        if let Some(problem) = pick.problem {
            return (Vec::new(), Some(problem.into()));
        }
        let Some((answered, items)) = &pick.items else {
            return (Vec::new(), Some("Loading symbols…".into()));
        };
        let rows = palette::workspace_symbol_rows(query, items, &self.workspace.root);
        let hint = if !rows.is_empty() {
            None
        } else if answered != query {
            Some("Loading symbols…".into())
        } else {
            Some("No matching symbols".into())
        };
        (rows, hint)
    }

    /// Sends the wanted query now, cancelling the request before.
    fn send_workspace_symbols(&mut self) {
        let buffer = self.active_buffer_id();
        let target = self.workspace_symbol_server(buffer);
        let group = self.groups.active;
        let Some(pick) = &mut self.workspace_pick else { return };
        pick.deadline = None;
        pick.generation += 1;
        pick.sent = pick.wanted.clone().unwrap_or_default();
        let (generation, query) = (pick.generation, pick.sent.clone());
        let sent = target.is_some_and(|(server, encoding)| {
            self.send_server_request(
                server,
                encoding,
                (group, buffer.unwrap_or(0), ByteIdx(0)),
                "workspace/symbol",
                json!({"query": query}),
                Request::WorkspaceSymbols { generation },
            )
        });
        if !sent {
            self.cancel_requests(|p| matches!(p.request, Request::WorkspaceSymbols { .. }));
        }
        if let Some(pick) = &mut self.workspace_pick {
            pick.problem = (!sent).then_some(NO_PROVIDER);
        }
    }

    /// When the query's debounce is due, if the mode is waiting on one.
    pub(crate) fn workspace_symbols_deadline(&self) -> Option<Instant> {
        self.workspace_pick.as_ref()?.deadline
    }

    pub(super) fn workspace_symbols_tick(&mut self, now: Instant) {
        if self.workspace_symbols_deadline().is_some_and(|d| d <= now) {
            self.send_workspace_symbols();
            self.refresh_palette();
        }
    }

    /// Arms the debounce at `at` (the deadline test).
    #[cfg(test)]
    pub(super) fn test_arm_workspace_symbols(&mut self, at: Instant) {
        self.workspace_pick.get_or_insert_with(Default::default).deadline = Some(at);
    }

    /// Fires the debounce as if `now` had come (tests).
    #[cfg(test)]
    pub(crate) fn test_workspace_symbols_tick(&mut self, now: Instant) {
        self.workspace_symbols_tick(now);
    }

    /// Workspace symbol requests in flight (tests).
    #[cfg(test)]
    pub(crate) fn test_workspace_symbols_pending(&self) -> usize {
        self.requests
            .values()
            .filter(|p| matches!(p.request, Request::WorkspaceSymbols { .. }))
            .count()
    }

    /// Delivers `value` as the answer to request `generation`, as if it came late (tests).
    #[cfg(test)]
    pub(crate) fn test_workspace_symbols_answer(&mut self, generation: u64, value: &Value) {
        let p = self
            .requests
            .values()
            .find(|p| matches!(p.request, Request::WorkspaceSymbols { .. }))
            .cloned()
            .expect("a workspace symbols request in flight");
        self.workspace_symbols_answer(&p, generation, value);
    }

    /// Whether `generation` is the request the open `#` list waits for.
    pub(crate) fn workspace_symbols_current(&self, generation: u64) -> bool {
        self.palette.is_some() && self.workspace_pick.as_ref().is_some_and(|k| k.generation == generation)
    }

    pub(super) fn workspace_symbols_answer(&mut self, p: &Pending, generation: u64, value: &Value) {
        let Some(pick) = &mut self.workspace_pick else { return };
        if pick.generation != generation {
            return;
        }
        pick.items = Some((pick.sent.clone(), symbols::workspace(value)));
        pick.encoding = p.encoding;
        pick.problem = None;
        pick.retries = 0;
        self.refresh_palette();
    }

    /// The server refused the latest request.
    pub(super) fn workspace_symbols_failed(&mut self, generation: u64) {
        let Some(pick) = &mut self.workspace_pick else { return };
        if pick.generation == generation {
            pick.problem = Some("Workspace symbols failed");
            self.refresh_palette();
        }
    }

    /// The latest request was cancelled or the server wasn't ready (rust-analyzer while it
    /// loads): ask again after the debounce, up to `MAX_RETRIES` times, then say it failed.
    pub(super) fn workspace_symbols_retry(&mut self, generation: u64) {
        let Some(pick) = &mut self.workspace_pick else { return };
        if pick.generation != generation || pick.deadline.is_some() {
            return;
        }
        if pick.retries >= MAX_RETRIES {
            pick.problem = Some("Workspace symbols failed");
            self.refresh_palette();
            return;
        }
        pick.retries += 1;
        pick.deadline = Some(Instant::now() + DEBOUNCE);
    }

    /// Ends the run (the palette closed or left the mode): the request in flight is cancelled.
    pub(super) fn end_workspace_pick(&mut self) {
        if self.workspace_pick.take().is_some() {
            self.cancel_requests(|p| matches!(p.request, Request::WorkspaceSymbols { .. }));
        }
    }

    /// Enter on the symbol at `index` of the last answer: its file opens at it.
    pub(super) fn accept_workspace_symbol(&mut self, index: usize) {
        let Some(pick) = &self.workspace_pick else { return };
        let Some(item) = pick.items.as_ref().and_then(|(_, items)| items.get(index)).cloned() else {
            return;
        };
        let encoding = pick.encoding;
        self.close_palette();
        let goto = item.start.map(|start| super::files::Goto::Problem {
            place: Place::Lsp {
                start,
                end: start,
                encoding,
            },
            select: false,
        });
        self.open_file(item.path, true, goto);
    }
}
