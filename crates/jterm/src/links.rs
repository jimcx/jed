//! OSC 8 hyperlinks (`ESC ] 8 ; params ; URI ST` … text … `ESC ] 8 ; ; ST`): what `ls
//! --hyperlink`, gcc, cargo and delta print. vt100 keeps no link per cell, so a run's
//! `TitleCallback` records each link here when it closes: the cells the cursor moved over since it
//! opened, as spans of absolute rows (`Screen::scrolled_lines` + the row; a wrapped link is one
//! span per row) with the text they showed. A lookup (`Run::link_at`, a Cmd/Ctrl+click) finds the
//! span under a cell and checks the cells still show that text, so a link whose text was cleared
//! or overwritten is gone without tracking every write. The newest `LIMIT` spans are kept.
//!
//! The URI is the program's, unchecked: hosts open only the schemes they trust (`web` /
//! `local_file`).

use std::collections::VecDeque;
use std::path::PathBuf;

/// How many spans are kept (oldest dropped first).
pub const LIMIT: usize = 4096;
/// A link's URI longer than this is ignored (kitty and VTE cap theirs near here).
pub const URI_MAX: usize = 8192;
/// A link covering more rows than this is cut to its first ones.
const ROWS_MAX: u64 = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Span {
    alternate: bool,
    row: u64,
    start: u16,
    end: u16,
    text: String,
    uri: std::sync::Arc<str>,
}

/// The links a run's screens showed, and the one open now.
#[derive(Debug, Default)]
pub struct Links {
    /// The open link: its URI, the screen and absolute cell it started at.
    open: Option<(std::sync::Arc<str>, bool, u64, u16)>,
    spans: VecDeque<Span>,
}

impl Links {
    /// An OSC 8 with `params` (after `8`: the `id=` list, then the URI, which may hold `;`): an
    /// empty URI closes the open link; another opens one, closing any open first.
    pub fn osc(&mut self, screen: &mut vt100::Screen, params: &[&[u8]]) {
        self.close(screen);
        let uri = params.get(1..).map(|p| p.join(&b';')).unwrap_or_default();
        if uri.is_empty() || uri.len() > URI_MAX {
            return;
        }
        // Control characters would reach a log line or a browser's argument: drop the link.
        let Ok(uri) = std::str::from_utf8(&uri) else { return };
        if uri.chars().any(char::is_control) {
            return;
        }
        let (row, col) = cursor(screen);
        self.open = Some((uri.into(), screen.alternate_screen(), row, col));
    }

    /// A reset (`ESC c`): everything goes.
    pub fn clear(&mut self) {
        self.open = None;
        self.spans.clear();
    }

    /// Records the open link, if any, from where it started to the cursor.
    fn close(&mut self, screen: &mut vt100::Screen) {
        let Some((uri, alternate, row0, col0)) = self.open.take() else {
            return;
        };
        if screen.alternate_screen() != alternate {
            return;
        }
        let (row1, col1) = cursor(screen);
        if (row1, col1) <= (row0, col0) {
            return;
        }
        let cols = screen.size().1.get();
        let base = screen.scrolled_lines();
        // Read the live screen, not the view the user scrolled back to.
        let back = screen.scrollback();
        screen.set_scrollback(0);
        for row in row0..=row1.min(row0 + ROWS_MAX - 1) {
            let start = if row == row0 { col0 } else { 0 };
            let end = if row == row1 { col1 } else { cols };
            let Some(on_screen) = row.checked_sub(base).and_then(|r| u16::try_from(r).ok()) else {
                continue;
            };
            if end <= start {
                continue;
            }
            let text = screen.contents_between(on_screen, start, on_screen, end);
            if self.spans.len() == LIMIT {
                self.spans.pop_front();
            }
            self.spans.push_back(Span {
                alternate,
                row,
                start,
                end,
                text,
                uri: uri.clone(),
            });
        }
        screen.set_scrollback(back);
    }

    /// The URI of the link at viewport cell (`row`, `col`) of `screen` (scrolled back or not),
    /// if its cells still show the text they showed when it was printed.
    pub fn at(&self, screen: &vt100::Screen, (row, col): (u16, u16)) -> Option<&str> {
        let abs = (screen.scrolled_lines() + u64::from(row)).checked_sub(screen.scrollback() as u64)?;
        let alternate = screen.alternate_screen();
        // The newest first: a rewritten row's old span may also cover the cell.
        self.spans
            .iter()
            .rev()
            .find(|s| s.alternate == alternate && s.row == abs && (s.start..s.end).contains(&col))
            .filter(|s| screen.contents_between(row, s.start, row, s.end) == s.text)
            .map(|s| &*s.uri)
    }
}

/// The cursor as an absolute (row, column). A pending wrap leaves the column at the width.
fn cursor(screen: &vt100::Screen) -> (u64, u16) {
    let (row, col) = screen.cursor_position();
    (screen.scrolled_lines() + u64::from(row), col)
}

/// `uri` when it is a web link (`http` / `https`), the only scheme a click hands the browser.
pub fn web(uri: &str) -> Option<&str> {
    let lower = uri.get(..8).unwrap_or(uri).to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://")).then_some(uri)
}

/// The path of a `file://` URI on this machine: no host, `localhost` or `host` (this machine's
/// name, `jtui::terminal::hostname`). A file on another machine (a shell over SSH) is `None`.
pub fn local_file(uri: &str, host: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let named = &rest[..rest.find('/')?];
    if !(named.is_empty() || named.eq_ignore_ascii_case("localhost") || named.eq_ignore_ascii_case(host)) {
        return None;
    }
    crate::run::file_url_path(uri.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Cb(Links);

    impl vt100::Callbacks for Cb {
        fn unhandled_osc(&mut self, screen: &mut vt100::Screen, params: &[&[u8]]) {
            if let [b"8", rest @ ..] = params {
                self.0.osc(screen, rest);
            }
        }
    }

    fn parser(rows: u16, cols: u16) -> vt100::Parser<Cb> {
        let n = |v: u16| std::num::NonZeroU16::new(v).unwrap();
        vt100::Parser::new_with_callbacks(n(rows), n(cols), 100, Cb(Links::default()))
    }

    fn at(p: &vt100::Parser<Cb>, row: u16, col: u16) -> Option<String> {
        p.callbacks().0.at(p.screen(), (row, col)).map(str::to_string)
    }

    #[test]
    fn a_link_covers_the_text_printed_while_open() {
        let mut p = parser(5, 20);
        p.process(b"see \x1b]8;;https://a.io/x\x1b\\docs\x1b]8;;\x1b\\ now");
        assert_eq!(at(&p, 0, 3), None);
        assert_eq!(at(&p, 0, 4).as_deref(), Some("https://a.io/x"));
        assert_eq!(at(&p, 0, 7).as_deref(), Some("https://a.io/x"));
        assert_eq!(at(&p, 0, 8), None);
        // BEL ends it too; params (`id=`) are skipped and a `;` in the URI kept.
        p.process(b"\r\n\x1b]8;id=1;file:///tmp/a;b\x07f\x1b]8;;\x07");
        assert_eq!(at(&p, 1, 0).as_deref(), Some("file:///tmp/a;b"));
    }

    #[test]
    fn links_follow_their_rows_into_scrollback_and_wrap() {
        let mut p = parser(3, 10);
        p.process(b"\x1b]8;;https://a.io/\x1b\\abcdefghijkl\x1b]8;;\x1b\\");
        assert_eq!(at(&p, 0, 0).as_deref(), Some("https://a.io/"));
        assert_eq!(at(&p, 1, 1).as_deref(), Some("https://a.io/"), "the wrapped row");
        assert_eq!(at(&p, 1, 2), None);
        p.process(b"\r\n\r\n\r\nx");
        assert_eq!(at(&p, 0, 0), None, "scrolled off the screen");
        p.screen_mut().set_scrollback(2);
        assert_eq!(at(&p, 0, 0).as_deref(), Some("https://a.io/"), "seen scrolled back");
        assert_eq!(at(&p, 1, 0).as_deref(), Some("https://a.io/"));
    }

    #[test]
    fn overwritten_text_and_other_screens_drop_the_link() {
        let mut p = parser(3, 20);
        p.process(b"\x1b]8;;https://a.io/\x1b\\link\x1b]8;;\x1b\\");
        p.process(b"\x1b[2J\x1b[Hplain");
        assert_eq!(at(&p, 0, 1), None, "cleared and rewritten");
        p.process(b"\x1b[?1049h\x1b]8;;https://b.io/\x1b\\alt\x1b]8;;\x1b\\");
        assert_eq!(at(&p, 0, 1).as_deref(), Some("https://b.io/"));
        p.process(b"\x1b[?1049l");
        assert_eq!(at(&p, 0, 1), None, "the alternate screen's link isn't on the main one");
        // An unterminated link closes at the next one.
        p.process(b"\r\n\x1b]8;;https://c.io/\x1b\\c\x1b]8;;https://d.io/\x1b\\d\x1b]8;;\x1b\\");
        assert_eq!(at(&p, 1, 0).as_deref(), Some("https://c.io/"));
        assert_eq!(at(&p, 1, 1).as_deref(), Some("https://d.io/"));
    }

    #[test]
    fn schemes() {
        assert_eq!(web("HTTPS://a.io"), Some("HTTPS://a.io"));
        assert_eq!(web("http://a.io"), Some("http://a.io"));
        assert_eq!(web("file:///etc/passwd"), None);
        assert_eq!(web("javascript:alert(1)"), None);
        let file = |u| local_file(u, "box");
        assert_eq!(file("file:///tmp/a%20b"), Some(PathBuf::from("/tmp/a b")));
        assert_eq!(file("file://localhost/tmp/a"), Some(PathBuf::from("/tmp/a")));
        assert_eq!(file("file://BOX/tmp/a"), Some(PathBuf::from("/tmp/a")));
        assert_eq!(file("file://other/tmp/a"), None);
        assert_eq!(file("https://a.io/x"), None);
    }
}
