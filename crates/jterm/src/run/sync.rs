//! Synchronized output (`CSI ? 2026 h` … `CSI ? 2026 l`,
//! <https://gitlab.com/gnachman/iterm2/-/wikis/synchronized-updates-spec>): while a program has it
//! on, its output is held back unparsed and fed to the screen in one go once it turns it off, so
//! no redraw (a frame, another pane's output) shows a half-drawn screen.
//!
//! `Hold` is the reader thread's side. It finds the two sequences in the raw bytes, in the form
//! programs send them (no other modes in the same sequence); a `CSI ? 2026 h` split across two reads
//! is missed, which only means that update isn't held. The end is found across reads. A program
//! that never ends its update must not freeze its screen: past `TIMEOUT` (the notifier task calls
//! `expire`) or `MAX` held bytes, or at the end of output (`release`), what is held goes through.
//! The parser still sees both sequences (the begin before the hold, the end last in it), so its
//! own idea of the mode, which DECRQM reports, follows the program's.

use std::time::{Duration, Instant};

/// The sequence that starts an update.
const BEGIN: &[u8] = b"\x1b[?2026h";
/// The sequence that ends one.
const END: &[u8] = b"\x1b[?2026l";
/// How long an update may hold output back.
pub(super) const TIMEOUT: Duration = Duration::from_secs(1);
/// The most output an update may hold back.
pub(super) const MAX: usize = 4 << 20;

/// Output held back while a synchronized update is open.
#[derive(Default)]
pub(super) struct Hold {
    /// The bytes after the update's `BEGIN`, not parsed yet; never contains `END`.
    held: Vec<u8>,
    /// When the open update began; `None` while there is none.
    since: Option<Instant>,
}

impl Hold {
    /// Takes a chunk of output at `now`: hands `parse` each part that may reach the screen now,
    /// in order, and keeps the rest.
    pub(super) fn push(&mut self, mut bytes: &[u8], now: Instant, parse: &mut impl FnMut(&[u8])) {
        loop {
            if self.since.is_none() {
                let Some(begun) = find(bytes, BEGIN, 0) else {
                    if !bytes.is_empty() {
                        parse(bytes);
                    }
                    return;
                };
                parse(&bytes[..begun]);
                bytes = &bytes[begun..];
                self.since = Some(now);
            }
            let old = self.held.len();
            self.held.extend_from_slice(bytes);
            let Some(ended) = find(&self.held, END, old.saturating_sub(END.len() - 1)) else {
                if self.held.len() >= MAX {
                    self.release(parse);
                }
                return;
            };
            // `held[..old]` had no `END`, so this one ends in `bytes`.
            self.held.truncate(ended);
            self.release(parse);
            bytes = &bytes[ended - old..];
        }
    }

    /// When the open update times out, if there is one.
    pub(super) fn deadline(&self) -> Option<Instant> {
        self.since.map(|since| since + TIMEOUT)
    }

    /// At `now`, lets an update that has timed out through.
    pub(super) fn expire(&mut self, now: Instant, parse: &mut impl FnMut(&[u8])) {
        if self.deadline().is_some_and(|at| now >= at) {
            self.release(parse);
        }
    }

    /// Ends the open update, handing `parse` what it held.
    pub(super) fn release(&mut self, parse: &mut impl FnMut(&[u8])) {
        let held = std::mem::take(&mut self.held);
        if !held.is_empty() {
            parse(&held);
        }
        self.since = None;
    }
}

/// The index just past the first `needle` in `hay` that starts at or after `from`.
fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let mut pos = from;
    while let Some(off) = hay.get(pos..)?.iter().position(|&b| b == needle[0]) {
        let at = pos + off;
        if hay[at..].starts_with(needle) {
            return Some(at + needle.len());
        }
        pos = at + 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pushes `chunks` in turn at `now`, returning what each push let through (joined).
    fn push_all(hold: &mut Hold, now: Instant, chunks: &[&[u8]]) -> Vec<String> {
        chunks
            .iter()
            .map(|chunk| {
                let mut out = Vec::new();
                hold.push(chunk, now, &mut |part| out.extend_from_slice(part));
                String::from_utf8(out).unwrap()
            })
            .collect()
    }

    #[test]
    fn output_outside_an_update_goes_straight_through() {
        let mut hold = Hold::default();
        assert_eq!(
            push_all(&mut hold, Instant::now(), &[b"ab", b"\x1b[?25lcd"]),
            ["ab", "\x1b[?25lcd"]
        );
        assert_eq!(hold.deadline(), None);
    }

    #[test]
    fn an_update_is_held_until_it_ends_even_across_reads() {
        let mut hold = Hold::default();
        let now = Instant::now();
        let out = push_all(
            &mut hold,
            now,
            &[b"pre\x1b[?2026hframe 1", b" more\x1b[?20", b"26lpost\x1b[?2026hframe 2"],
        );
        assert_eq!(out[0], "pre\x1b[?2026h");
        assert_eq!(out[1], "", "nothing of the open update goes through");
        assert_eq!(out[2], "frame 1 more\x1b[?2026lpost\x1b[?2026h");
        assert_eq!(hold.deadline(), Some(now + TIMEOUT), "frame 2 is held");
        let out = push_all(&mut hold, now, &[b"\x1b[?2026l\x1b[?2026hx\x1b[?2026ltail"]);
        assert_eq!(out[0], "frame 2\x1b[?2026l\x1b[?2026hx\x1b[?2026ltail");
        assert_eq!(hold.deadline(), None);
    }

    #[test]
    fn an_update_that_never_ends_goes_through_after_the_timeout_or_the_cap() {
        let mut hold = Hold::default();
        let now = Instant::now();
        push_all(&mut hold, now, &[b"\x1b[?2026hstuck"]);
        let mut out = Vec::new();
        hold.expire(now + TIMEOUT / 2, &mut |p| out.extend_from_slice(p));
        assert!(out.is_empty(), "not timed out yet");
        hold.expire(now + TIMEOUT, &mut |p| out.extend_from_slice(p));
        assert_eq!(out, b"stuck");
        assert_eq!(push_all(&mut hold, now, &[b"live\x1b[?2026l"]), ["live\x1b[?2026l"]);

        let big = vec![b'x'; MAX];
        push_all(&mut hold, now, &[b"\x1b[?2026h"]);
        let out = push_all(&mut hold, now, &[&big[..MAX - 1], b"yz"]);
        assert_eq!(
            (out[0].len(), out[1].len()),
            (0, MAX + 1),
            "the cap lets it all through"
        );
        assert_eq!(hold.deadline(), None);
    }

    #[test]
    fn release_lets_whatever_is_held_through() {
        let mut hold = Hold::default();
        push_all(&mut hold, Instant::now(), &[b"\x1b[?2026hlast"]);
        let mut out = Vec::new();
        hold.release(&mut |p| out.extend_from_slice(p));
        assert_eq!(out, b"last");
        assert_eq!(hold.deadline(), None);
    }
}
