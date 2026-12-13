//! Signature help (`app.signature`; model `signature.rs`, drawn by `ui::signature` and jed-gui):
//! `textDocument/signatureHelp` asked on the server's trigger characters (`(`, `,`), Cmd+Shift+Space
//! (`Command::TriggerParameterHints`) and again, as a retrigger, while the popup is shown.
//!
//! - The popup anchors at the cursor where it was first asked (the new call's, on a trigger
//!   character) and closes when the cursor goes before it, leaves the editor or its buffer, on
//!   Esc, or when a retrigger is answered with nothing (servers answer null outside a call, so
//!   typing `)` out of the call closes it).
//! - `check_signature` (after every event) asks again when the cursor or the text changed while
//!   it is shown, which moves the active parameter on `,` and back on Backspace; a typed
//!   character in the server's trigger / retrigger set asks at once (`signature_typed`).
//! - A request is current while the editor still shows its buffer (typing on doesn't make it
//!   stale); a newer request cancels it.
//! - With several overloads Up / Down cycle them (`Context::ParameterHints`, only while the
//!   completion list isn't shown: its keys win).

use lsp_types::ServerCapabilities;
use serde_json::{Value, json};

use super::App;
use super::lsp::Request;
use crate::buffer::BufferId;
use crate::buffer::pos::ByteIdx;
use crate::command::SignatureCommand;
use crate::layout::GroupId;
use crate::signature::{self as model, Help};

/// The popup on screen: where it is anchored and what it shows.
#[derive(Debug, Clone)]
pub struct Popup {
    pub group: GroupId,
    pub buffer: BufferId,
    pub anchor: ByteIdx,
    pub help: Help,
    /// The cursor and buffer revision the answer was asked at (a change asks again).
    seen: (ByteIdx, u64),
}

/// A request in flight.
#[derive(Debug, Clone)]
struct Ask {
    generation: u64,
    group: GroupId,
    buffer: BufferId,
    /// Where the popup anchors when this makes it (or replaces its anchor).
    anchor: ByteIdx,
    reanchor: bool,
    seen: (ByteIdx, u64),
}

#[derive(Debug, Default)]
pub struct State {
    pub popup: Option<Popup>,
    ask: Option<Ask>,
    generation: u64,
}

/// What asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trigger {
    /// The command (LSP `Invoked`).
    Invoked,
    /// A trigger or retrigger character typed (`TriggerCharacter`); `reanchor`: a trigger
    /// character, which starts a call (a retrigger one only moves within it).
    Character { c: char, reanchor: bool },
    /// The cursor or text changed while shown (`ContentChange`).
    Content,
}

fn supports_signature(caps: &ServerCapabilities) -> bool {
    caps.signature_help_provider.is_some()
}

impl App {
    /// The popup is shown for the active editor.
    pub(super) fn signature_shown(&self) -> bool {
        let Some(p) = &self.signature.popup else {
            return false;
        };
        self.editor_cursor()
            .is_some_and(|(g, b, _)| (g, b) == (p.group, p.buffer))
    }

    /// The first request is still in flight (Esc cancels it).
    pub(super) fn signature_asking(&self) -> bool {
        self.signature.ask.is_some()
    }

    /// Up / Down cycle overloads: shown with more than one.
    pub(super) fn signature_cycles(&self) -> bool {
        self.signature_shown()
            && self
                .signature
                .popup
                .as_ref()
                .is_some_and(|p| p.help.signatures.len() > 1)
    }

    /// Cmd+Shift+Space: asks at the cursor ("No parameter hints." when no server can).
    pub(super) fn trigger_parameter_hints(&mut self) {
        if !self.ask_signature(Trigger::Invoked) {
            self.notify(super::Level::Info, "No parameter hints.".into());
        }
    }

    fn ask_signature(&mut self, trigger: Trigger) -> bool {
        let Some((group, buffer, at)) = self.editor_cursor() else {
            return false;
        };
        let Some(rev) = self.buffers.get(buffer).map(|b| b.revision()) else {
            return false;
        };
        // A content ask replacing a re-anchoring one still in flight (a nested `bar(` typed, then
        // more before the answer) keeps that ask's anchor and re-anchoring.
        let inherited = self
            .signature
            .ask
            .as_ref()
            .filter(|a| a.reanchor && (a.group, a.buffer) == (group, buffer))
            .filter(|_| matches!(trigger, Trigger::Content))
            .map(|a| a.anchor);
        self.signature.generation += 1;
        let generation = self.signature.generation;
        let shown = self
            .signature
            .popup
            .as_ref()
            .filter(|p| (p.group, p.buffer) == (group, buffer));
        let (kind, character) = match trigger {
            Trigger::Invoked => (1, None),
            Trigger::Character { c, .. } => (2, Some(c.to_string())),
            Trigger::Content => (3, None),
        };
        let mut context = json!({
            "triggerKind": kind,
            "isRetrigger": shown.is_some(),
        });
        if let Some(c) = character {
            context["triggerCharacter"] = json!(c);
        }
        if let Some(p) = shown {
            context["activeSignatureHelp"] = active_help(&p.help);
        }
        let sent = self.send_request_with(
            group,
            buffer,
            at,
            "textDocument/signatureHelp",
            supports_signature,
            Request::Signature { generation },
            json!({ "context": context }),
        );
        if !sent {
            self.close_signature();
            return false;
        }
        self.signature.ask = Some(Ask {
            generation,
            group,
            buffer,
            anchor: inherited.unwrap_or(at),
            reanchor: inherited.is_some()
                || matches!(trigger, Trigger::Invoked | Trigger::Character { reanchor: true, .. }),
            seen: (at, rev),
        });
        if let Some(p) = self.signature.popup.as_mut() {
            p.seen = (at, rev);
        }
        true
    }

    /// A char typed in the editor (already inserted): the server's trigger characters ask, its
    /// retrigger ones too while the popup is shown.
    pub(super) fn signature_typed(&mut self, c: char) {
        let Some((_, buffer, _)) = self.editor_cursor() else {
            return;
        };
        let Some(opts) = self
            .lsp
            .server_of(buffer)
            .and_then(|(_, _, caps)| caps.signature_help_provider.clone())
        else {
            return;
        };
        let is = |list: &Option<Vec<String>>| list.iter().flatten().any(|t| t.chars().eq([c]));
        let trigger = is(&opts.trigger_characters);
        let retrigger = self.signature_shown() && is(&opts.retrigger_characters);
        if trigger || retrigger {
            self.ask_signature(Trigger::Character { c, reanchor: trigger });
        }
    }

    /// After every event: closes the popup when the editor lost the keys, the tab changed or the
    /// cursor went before its anchor; asks again when the cursor or text changed.
    pub(super) fn check_signature(&mut self) {
        let cursor = self.editor_cursor();
        if let Some(ask) = &self.signature.ask
            && cursor.is_none_or(|(g, b, _)| (g, b) != (ask.group, ask.buffer))
        {
            self.signature.ask = None;
        }
        let Some(p) = &self.signature.popup else { return };
        let now = cursor
            .filter(|(g, b, head)| (*g, *b) == (p.group, p.buffer) && *head >= p.anchor)
            .and_then(|(_, b, head)| {
                let buf = self.buffers.get(b)?;
                (p.anchor.0 <= buf.rope.len()).then_some((head, buf.revision()))
            });
        let seen = p.seen;
        match now {
            None => self.close_signature(),
            Some(now) if now != seen => {
                self.ask_signature(Trigger::Content);
            }
            Some(_) => {}
        }
    }

    /// Closes the popup and drops the request in flight.
    pub(super) fn close_signature(&mut self) {
        if self.signature.popup.take().is_some() {
            self.needs_redraw = true;
        }
        self.signature.ask = None;
        self.cancel_requests(|p| matches!(p.request, Request::Signature { .. }));
    }

    /// A request is current while it is the latest and the editor still shows its buffer.
    pub(super) fn signature_ask_current(&self, generation: u64) -> bool {
        self.signature.ask.as_ref().is_some_and(|a| {
            a.generation == generation
                && self
                    .editor_cursor()
                    .is_some_and(|(g, b, _)| (g, b) == (a.group, a.buffer))
        })
    }

    /// The server's answer: the popup (kept where it was while retriggered), or nothing.
    pub(super) fn signature_answer(&mut self, generation: u64, value: &Value) {
        let Some(ask) = self.signature.ask.take_if(|a| a.generation == generation) else {
            return;
        };
        let Some(mut help) = model::parse(value) else {
            self.close_signature();
            return;
        };
        let old = self
            .signature
            .popup
            .take()
            .filter(|p| (p.group, p.buffer) == (ask.group, ask.buffer));
        let anchor = match &old {
            Some(p) if !ask.reanchor => p.anchor,
            _ => ask.anchor,
        };
        // Typing on keeps the overload cycled to while the server's list is the same.
        if let Some(p) = &old
            && !ask.reanchor
            && p.help
                .signatures
                .iter()
                .map(|s| &s.label)
                .eq(help.signatures.iter().map(|s| &s.label))
        {
            help.active = p.help.active;
        }
        self.signature.popup = Some(Popup {
            group: ask.group,
            buffer: ask.buffer,
            anchor,
            help,
            seen: ask.seen,
        });
        self.needs_redraw = true;
    }

    /// An error answer: the ask is over (a routine one, cancelled or content modified, keeps
    /// what is shown; a real error closes it).
    pub(super) fn signature_failed(&mut self, generation: u64, routine: bool) {
        if self.signature.ask.as_ref().is_some_and(|a| a.generation == generation) {
            self.signature.ask = None;
            if !routine {
                self.close_signature();
            }
        }
    }

    pub(super) fn signature_command(&mut self, c: SignatureCommand) {
        match c {
            SignatureCommand::Previous | SignatureCommand::Next => {
                if let Some(p) = self.signature.popup.as_mut() {
                    p.help.cycle(if c == SignatureCommand::Next { 1 } else { -1 });
                    self.needs_redraw = true;
                }
            }
            SignatureCommand::Close => self.close_signature(),
        }
    }
}

/// The `activeSignatureHelp` of a retrigger: the shown signatures' labels and the active ones.
fn active_help(h: &Help) -> Value {
    json!({
        "signatures": h.signatures.iter().map(|s| json!({ "label": s.label })).collect::<Vec<_>>(),
        "activeSignature": h.active,
        "activeParameter": h.param_index(),
    })
}
