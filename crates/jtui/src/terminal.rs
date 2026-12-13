//! Entering and leaving the full-screen terminal mode, the terminal's cursor and pointer
//! shapes, and the window's identity (title, user vars, OSC 7).

use std::io::{self, Stdout, Write, stdout};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crossterm::cursor::{SetCursorStyle, Show};
use crossterm::event::{
    DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste, EnableFocusChange,
    EnableMouseCapture, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

pub type Term = Terminal<CrosstermBackend<Stdout>>;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static KITTY_PUSHED: AtomicBool = AtomicBool::new(false);
/// A pointer shape other than the default was set (`restore` puts it back).
static POINTER_SET: AtomicBool = AtomicBool::new(false);
/// The app name of the `Identity` `enter` sent (`restore` pops the title and clears the user
/// vars named after it); `None` if none was sent.
static IDENTITY_APP: Mutex<Option<String>> = Mutex::new(None);

/// Store the app name `enter` sent (`Some`) or take it for `restore` (`None`, leaving `None`
/// behind). A poisoned lock is used anyway: `restore` runs from the panic hook and must not panic.
fn remember_identity(app: Option<String>) -> Option<String> {
    let mut slot = IDENTITY_APP.lock().unwrap_or_else(|e| e.into_inner());
    if app.is_some() {
        std::mem::replace(&mut *slot, app)
    } else {
        slot.take()
    }
}

/// What the terminal is told about the app's window: its title (`<app> <workspace root>`, or
/// `<app> <file>` in single file mode, `~` for home; a title override replaces the root; the
/// git branch, when the app sets one, follows in parentheses),
/// the user vars `<app>` (always) and `<app>_workspace` (the root, workspace mode only; kitty's
/// `--when-focus-on var:<app>` scopes mappings to the app, `kitten @ ls` finds the window by
/// `<app>_workspace`) and OSC 7's current directory (the root, workspace mode only: kitty starts
/// new windows opened from the app's in it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// The app's name: the title's first word, and the user vars `<app>` and `<app>_workspace`.
    app: String,
    /// The default `<app> <root>` (or `<app> <file>`) title.
    title: String,
    /// A title override, when set: `<app> <title>` instead.
    title_override: Option<String>,
    /// The current git branch (or detached commit), shown after the title: `<app> <root> (<branch>)`.
    branch: Option<String>,
    workspace: Option<PathBuf>,
    host: String,
}

impl Identity {
    /// `app`: the application's name. `single`: single file mode's file (the title shows it; no
    /// workspace var or OSC 7).
    pub fn new(app: &str, root: &Path, single: Option<&Path>, home: &Path) -> Self {
        Self {
            app: app.to_owned(),
            title: format!("{app} {}", crate::paths::display(single.unwrap_or(root), home)),
            title_override: None,
            branch: None,
            workspace: single.is_none().then(|| root.to_path_buf()),
            host: hostname(),
        }
    }

    /// `.workspace` `[window] title`: names the window `<app> <title>` instead of the root.
    pub fn with_title(mut self, title: Option<&str>) -> Self {
        self.set_title(title);
        self
    }

    /// Changes the title's override; `None` is the root's title again.
    pub fn set_title(&mut self, title: Option<&str>) {
        self.title_override = title.map(str::to_owned);
    }

    pub fn title_override(&self) -> Option<&str> {
        self.title_override.as_deref()
    }

    /// Sets the git branch shown after the title; returns whether it changed (the app re-sends
    /// the title then).
    pub fn set_branch(&mut self, branch: Option<&str>) -> bool {
        if self.branch.as_deref() == branch {
            return false;
        }
        self.branch = branch.map(str::to_owned);
        true
    }

    /// The window's title, `<app> <root>` or `<app> <override>`, then ` (<branch>)` when one is
    /// set (also the title bar's text).
    pub fn title_text(&self) -> String {
        let mut text = match &self.title_override {
            Some(title) => format!("{} {title}", self.app),
            None => self.title.clone(),
        };
        if let Some(branch) = &self.branch {
            text.push_str(&format!(" ({branch})"));
        }
        text
    }

    /// OSC 2: the window's title, control characters dropped; not wrapped (tmux takes titles
    /// itself). `start` sends it after pushing the title stack; to rename the window later the app
    /// re-sends only this.
    pub fn title_sequence(&self) -> String {
        let title: String = self.title_text().chars().filter(|c| !c.is_control()).collect();
        format!("\x1b]2;{title}\x1b\\")
    }

    /// The sequences `start` sends: push the title stack (`CSI 22;0 t`), the title (OSC 2), the
    /// user vars (OSC 1337 `SetUserVar`, base64 values, wrapped for tmux) and OSC 7.
    fn start(&self) -> String {
        let mut out = format!("\x1b[22;0t{}", self.title_sequence());
        out.push_str(&passthrough(&set_user_var(&self.app, Some(b"1"))));
        if let Some(root) = &self.workspace {
            use std::os::unix::ffi::OsStrExt;
            out.push_str(&passthrough(&set_user_var(
                &format!("{}_workspace", self.app),
                Some(root.as_os_str().as_bytes()),
            )));
            out.push_str(&format!("\x1b]7;file://{}{}\x1b\\", self.host, percent_encode(root)));
        }
        out
    }
}

/// What `finish` sends after an `Identity`: the user vars cleared and the title popped. OSC 7
/// needs nothing: the shell sends its own at its next prompt.
fn identity_finish(app: &str) -> String {
    let mut out = passthrough(&set_user_var(app, None));
    out.push_str(&passthrough(&set_user_var(&format!("{app}_workspace"), None)));
    out.push_str("\x1b[23;0t");
    out
}

/// OSC 1337 `SetUserVar` (iTerm2's; kitty and WezTerm read it too, others ignore it): `None`
/// clears the var. The value's raw bytes are encoded (a non-UTF-8 root stays exact).
fn set_user_var(name: &str, value: Option<&[u8]>) -> String {
    match value {
        Some(v) => format!("\x1b]1337;SetUserVar={name}={}\x07", crate::clipboard::base64(v)),
        None => format!("\x1b]1337;SetUserVar={name}\x07"),
    }
}

/// `path`'s bytes for a `file://` URL: unreserved characters and `/` as they are, the rest `%XX`.
fn percent_encode(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::new();
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// This machine's host name for OSC 7 (empty if it can't be read: `file:///path`); also what a
/// local OSC 8 `file://` link names.
pub fn hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: `buf` is valid for `buf.len()` bytes; the name is NUL-terminated within it, or
    // truncated, which the scan below handles.
    if unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } != 0 {
        return String::new();
    }
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..len])
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-.".contains(*c))
        .collect()
}

/// The mouse pointer's shape over the app's window (OSC 22, CSS names: kitty, foot, WezTerm,
/// Ghostty; other terminals ignore it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pointer {
    #[default]
    Default,
    /// Over a border dragged left / right (the side panel's edge, a side-by-side split).
    ColResize,
    /// Over a border dragged up / down (the bottom panel's top, a stacked split, Git History's).
    RowResize,
    /// Over text you can type or select in (the I-beam).
    Text,
    /// A shape a program in a terminal asked for with its own OSC 22: one of `POINTER_NAMES`.
    Named(&'static str),
}

impl Pointer {
    fn name(self) -> &'static str {
        match self {
            Pointer::Default => "default",
            Pointer::ColResize => "ew-resize",
            Pointer::RowResize => "ns-resize",
            Pointer::Text => "text",
            Pointer::Named(name) => name,
        }
    }
}

/// The pointer shapes OSC 22 names (CSS's cursor names, which kitty, foot, WezTerm and Ghostty
/// take). A program's request is only passed on when it is one of these, so a terminal's output
/// never reaches the outer terminal as raw bytes.
pub const POINTER_NAMES: &[&str] = &[
    "default",
    "none",
    "context-menu",
    "help",
    "pointer",
    "progress",
    "wait",
    "cell",
    "crosshair",
    "text",
    "vertical-text",
    "alias",
    "copy",
    "move",
    "no-drop",
    "not-allowed",
    "grab",
    "grabbing",
    "e-resize",
    "n-resize",
    "ne-resize",
    "nw-resize",
    "s-resize",
    "se-resize",
    "sw-resize",
    "w-resize",
    "ew-resize",
    "ns-resize",
    "nesw-resize",
    "nwse-resize",
    "col-resize",
    "row-resize",
    "all-scroll",
    "zoom-in",
    "zoom-out",
];

/// `name` as one of `POINTER_NAMES` (also from the X11 names kitty accepts for the common ones:
/// `xterm` / `ibeam`, `hand2`, `left_ptr`, …), or `None` for one we don't pass on.
pub fn pointer_name(name: &str) -> Option<&'static str> {
    let css = match name {
        "left_ptr" | "arrow" => "default",
        "xterm" | "ibeam" => "text",
        "hand" | "hand1" | "hand2" | "pointing_hand" => "pointer",
        "watch" | "clock" => "wait",
        "question_arrow" | "whats_this" => "help",
        "crosshair" | "tcross" | "cross" => "crosshair",
        "fleur" | "move" | "size_all" => "move",
        "sb_h_double_arrow" | "h_double_arrow" | "size_hor" => "ew-resize",
        "sb_v_double_arrow" | "v_double_arrow" | "size_ver" => "ns-resize",
        other => other,
    };
    POINTER_NAMES.iter().copied().find(|n| *n == css)
}

/// Asks the terminal for `pointer`'s shape.
pub fn set_pointer(out: &mut impl Write, pointer: Pointer) -> io::Result<()> {
    POINTER_SET.store(pointer != Pointer::Default, Ordering::SeqCst);
    out.write_all(passthrough(&format!("\x1b]22;{}\x1b\\", pointer.name())).as_bytes())?;
    out.flush()
}

/// `seq` wrapped for tmux so it reaches the outer terminal (needs `set -g allow-passthrough on`).
pub fn passthrough(seq: &str) -> String {
    if std::env::var_os("TMUX").is_some() {
        format!("\x1bPtmux;{}\x1b\\", seq.replace('\x1b', "\x1b\x1b"))
    } else {
        seq.to_string()
    }
}

/// The look of the terminal cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CursorStyle {
    #[default]
    Line,
    Block,
    Underline,
}

/// The terminal cursor's shape: a style and whether it blinks (DECSCUSR `CSI n q`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorShape {
    pub style: CursorStyle,
    pub blinking: bool,
}

impl CursorShape {
    fn command(self) -> SetCursorStyle {
        match (self.style, self.blinking) {
            (CursorStyle::Line, true) => SetCursorStyle::BlinkingBar,
            (CursorStyle::Line, false) => SetCursorStyle::SteadyBar,
            (CursorStyle::Block, true) => SetCursorStyle::BlinkingBlock,
            (CursorStyle::Block, false) => SetCursorStyle::SteadyBlock,
            (CursorStyle::Underline, true) => SetCursorStyle::BlinkingUnderScore,
            (CursorStyle::Underline, false) => SetCursorStyle::SteadyUnderScore,
        }
    }
}

/// Asks the terminal for the cursor `shape`. Not wrapped for tmux: tmux takes DECSCUSR itself
/// and passes it on to the outer terminal (its `Ss` / `Se` capabilities; older tmux needs them in
/// `terminal-overrides`), per pane.
pub fn set_cursor_shape(out: &mut impl Write, shape: CursorShape) -> io::Result<()> {
    execute!(out, shape.command())
}

/// Whether `buf` holds a whole primary device attributes reply, `CSI ? <params> c`.
fn da1_complete(buf: &[u8]) -> bool {
    buf.windows(3)
        .position(|w| w == b"\x1b[?")
        .is_some_and(|at| buf[at..].contains(&b'c'))
}

/// Collects the reply bytes to [`graphics_query`]: [`feed`](Self::feed) answers only once the DA1
/// reply is in (it follows the graphics reply), so the loop reading stdin consumes both.
#[derive(Default)]
struct ReplyReader {
    buf: Vec<u8>,
}

impl ReplyReader {
    /// Adds bytes; the verdict once the whole DA1 reply has arrived, else `None` (read on).
    fn feed(&mut self, bytes: &[u8]) -> Option<GraphicsReply> {
        self.buf.extend_from_slice(bytes);
        da1_complete(&self.buf).then(|| self.verdict())
    }

    /// The verdict from what came so far (the timeout's).
    fn verdict(&self) -> GraphicsReply {
        parse_graphics_reply(&self.buf)
    }
}

/// Asks the terminal whether it implements the kitty keyboard protocol.
pub fn kitty_supported() -> bool {
    crossterm::terminal::supports_keyboard_enhancement().unwrap_or(false)
}

/// The id the start-up query uses (any; the reply echoes it).
const QUERY_ID: u32 = 31;

/// The kitty graphics query (a 1 × 1 RGB pixel, `a=q`: answered, never shown) followed by a
/// primary device attributes request, which every terminal answers: the DA1 reply arriving
/// without an `OK` before it means "no graphics".
pub fn graphics_query() -> String {
    format!("\x1b_Gi={QUERY_ID},s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[c")
}

/// What the terminal's bytes so far say about graphics support (`parse_graphics_reply`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicsReply {
    /// The terminal answered `OK` to the query.
    Supported,
    /// It answered an error, or the DA1 reply came without any graphics reply.
    Unsupported,
    /// Neither yet: read more.
    Incomplete,
}

/// Reads the reply to [`graphics_query`] from `buf` (all bytes read so far; replies may arrive in
/// pieces).
pub fn parse_graphics_reply(buf: &[u8]) -> GraphicsReply {
    let mut rest = buf;
    while let Some(at) = rest.windows(3).position(|w| w == b"\x1b_G") {
        let body = &rest[at + 3..];
        let Some(end) = body.windows(2).position(|w| w == b"\x1b\\") else {
            break;
        };
        let reply = &body[..end];
        let mut parts = reply.splitn(2, |&b| b == b';');
        let (keys, message) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        let ours = keys
            .split(|&b| b == b',')
            .any(|k| k == format!("i={QUERY_ID}").as_bytes());
        if ours {
            return if message == b"OK" {
                GraphicsReply::Supported
            } else {
                GraphicsReply::Unsupported
            };
        }
        rest = &body[end + 2..];
    }
    if da1_complete(buf) {
        GraphicsReply::Unsupported
    } else {
        GraphicsReply::Incomplete
    }
}

/// Asks the terminal whether it implements the kitty graphics protocol: raw mode on, the query
/// written, stdin read until the reply or `timeout` (so a terminal that answers nothing costs
/// the timeout once). Reads on until the DA1 reply has arrived too (it follows the graphics
/// reply), so no reply bytes are left in stdin for the event stream to read as keys. Call before the event stream starts reading stdin. `false` when stdin or
/// stdout isn't a terminal. Never assumed from `TERM`.
pub fn graphics_supported(timeout: std::time::Duration) -> bool {
    #[cfg(unix)]
    {
        use std::time::Instant;
        // SAFETY: isatty only reads the descriptor's state.
        if unsafe { libc::isatty(0) == 0 || libc::isatty(1) == 0 } || enable_raw_mode().is_err() {
            return false;
        }
        let mut out = stdout();
        let asked = out.write_all(graphics_query().as_bytes()).and_then(|()| out.flush());
        let deadline = Instant::now() + timeout;
        let mut reader = ReplyReader::default();
        let mut done = None;
        while asked.is_ok() && done.is_none() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let mut fd = libc::pollfd {
                fd: 0,
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: one valid pollfd; the timeout is clamped to what poll takes.
            let ready = unsafe { libc::poll(&mut fd, 1, left.as_millis().min(1000) as libc::c_int) };
            if ready < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                break;
            }
            if ready > 0 {
                let mut chunk = [0u8; 256];
                // SAFETY: reads into a buffer of the length given.
                let n = unsafe { libc::read(0, chunk.as_mut_ptr().cast(), chunk.len()) };
                if n <= 0 {
                    break;
                }
                done = reader.feed(&chunk[..n as usize]);
            }
        }
        let verdict = done.unwrap_or_else(|| reader.verdict());
        let _ = disable_raw_mode();
        tracing::info!(?verdict, "graphics protocol");
        verdict == GraphicsReply::Supported
    }
    #[cfg(not(unix))]
    {
        let _ = timeout;
        false
    }
}

/// The terminal's cell size in pixels, from the window's pixel size (re-read on resize);
/// `None` when the terminal doesn't report it.
pub fn cell_pixels() -> Option<(u32, u32)> {
    let w = crossterm::terminal::window_size().ok()?;
    if w.columns == 0 || w.rows == 0 || w.width == 0 || w.height == 0 {
        return None;
    }
    Some((
        u32::from(w.width / w.columns).max(1),
        u32::from(w.height / w.rows).max(1),
    ))
}

/// The ids of the images the app has transmitted and not yet deleted: `restore` (also from the
/// panic hook) deletes them.
static IMAGES: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Notes that image `id` is in the terminal (`on`) or gone.
pub fn track_image(id: u32, on: bool) {
    let mut ids = IMAGES.lock().unwrap_or_else(|e| e.into_inner());
    ids.retain(|&i| i != id);
    if on {
        ids.push(id);
    }
}

/// The sequence that deletes image `id` and its placements, freeing its data.
pub fn delete_image(id: u32) -> String {
    format!("\x1b_Ga=d,d=I,i={id},q=2\x1b\\")
}

/// Raw mode, then `start`'s sequences on stdout. `cursor`: the app's shape (it sends
/// [`set_cursor_shape`] again when that changes).
pub fn enter(kitty: bool, cursor: CursorShape, identity: &Identity) -> io::Result<Term> {
    enable_raw_mode()?;
    ACTIVE.store(true, Ordering::SeqCst);
    let mut out = stdout();
    remember_identity(Some(identity.app.clone()));
    start(&mut out, kitty, cursor, Some(identity))?;
    KITTY_PUSHED.store(kitty, Ordering::SeqCst);
    Terminal::new(CrosstermBackend::new(out))
}

/// What `enter` writes: the alternate screen, the window's `identity`, mouse capture, bracketed
/// paste, the kitty keyboard flags (when `kitty`) and the cursor's shape.
fn start(out: &mut impl Write, kitty: bool, cursor: CursorShape, identity: Option<&Identity>) -> io::Result<()> {
    execute!(out, EnterAlternateScreen)?;
    if let Some(identity) = identity {
        out.write_all(identity.start().as_bytes())?;
    }
    execute!(out, EnableMouseCapture, EnableBracketedPaste, EnableFocusChange)?;
    if kitty {
        execute!(
            out,
            PushKeyboardEnhancementFlags(
                KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES | KeyboardEnhancementFlags::REPORT_ALTERNATE_KEYS
            )
        )?;
    }
    set_cursor_shape(out, cursor)
}

/// Puts the terminal back as it was. Idempotent and safe to call from the panic hook.
pub fn restore() {
    if !ACTIVE.swap(false, Ordering::SeqCst) {
        return;
    }
    let kitty = KITTY_PUSHED.swap(false, Ordering::SeqCst);
    let identity = remember_identity(None);
    let images = std::mem::take(&mut *IMAGES.lock().unwrap_or_else(|e| e.into_inner()));
    let mut out = stdout();
    for id in images {
        let _ = out.write_all(delete_image(id).as_bytes());
    }
    let _ = finish(&mut out, kitty, POINTER_SET.load(Ordering::SeqCst), identity.as_deref());
    let _ = disable_raw_mode();
}

/// What `restore` writes: undoes `start` (the kitty flags when `kitty` pushed them, the pointer
/// when `pointer` was set, the title and user vars of the app named by `identity`), the cursor back to
/// the user's shape (`CSI 0 q`) and shown.
fn finish(out: &mut impl Write, kitty: bool, pointer: bool, identity: Option<&str>) -> io::Result<()> {
    if kitty {
        execute!(out, PopKeyboardEnhancementFlags)?;
    }
    if pointer {
        set_pointer(out, Pointer::Default)?;
    }
    execute!(
        out,
        SetCursorStyle::DefaultUserShape,
        DisableBracketedPaste,
        DisableFocusChange,
        DisableMouseCapture,
        LeaveAlternateScreen,
        Show
    )?;
    if let Some(app) = identity {
        out.write_all(identity_finish(app).as_bytes())?;
        out.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(f: impl FnOnce(&mut Vec<u8>) -> io::Result<()>) -> String {
        let mut out = Vec::new();
        f(&mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn the_query_is_a_graphics_probe_then_da1() {
        let q = graphics_query();
        assert!(q.starts_with("\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\"));
        assert!(q.ends_with("\x1b[c"));
    }

    #[test]
    fn graphics_replies() {
        use GraphicsReply::*;
        assert_eq!(parse_graphics_reply(b"\x1b_Gi=31;OK\x1b\\\x1b[?62;c"), Supported);
        assert_eq!(parse_graphics_reply(b"\x1b_Gi=31;OK\x1b\\"), Supported, "OK is enough");
        assert_eq!(
            parse_graphics_reply(b"\x1b_Gi=31;ENOSYS:no\x1b\\\x1b[?62;c"),
            Unsupported
        );
        assert_eq!(
            parse_graphics_reply(b"\x1b[?62;4;c"),
            Unsupported,
            "DA1 alone: no graphics"
        );
        assert_eq!(parse_graphics_reply(b""), Incomplete);
        assert_eq!(parse_graphics_reply(b"\x1b_Gi=31;O"), Incomplete, "split read");
        assert_eq!(
            parse_graphics_reply(b"\x1b_Gi=31;OK\x1b"),
            Incomplete,
            "split terminator"
        );
        assert_eq!(parse_graphics_reply(b"\x1b[?62;4"), Incomplete, "split DA1");
        assert_eq!(
            parse_graphics_reply(b"\x1b_Gi=7;OK\x1b\\\x1b[?6c"),
            Unsupported,
            "someone else's id"
        );
    }

    #[test]
    fn the_query_is_read_to_the_end_of_the_da1_reply() {
        // The OK comes first; stdin is read on until DA1 so none of it reaches the key reader.
        assert!(!da1_complete(b"\x1b_Gi=31;OK\x1b\\"));
        assert!(!da1_complete(b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4"));
        assert!(da1_complete(b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4c"));
    }

    #[test]
    fn the_reader_reports_only_when_da1_is_in() {
        let mut r = ReplyReader::default();
        assert_eq!(r.feed(b"\x1b_Gi=31;OK\x1b\\"), None, "OK alone: read on");
        assert_eq!(r.verdict(), GraphicsReply::Supported, "what a timeout here would say");
        assert_eq!(r.feed(b"\x1b[?62;"), None);
        assert_eq!(r.feed(b"4c"), Some(GraphicsReply::Supported));
        let mut r = ReplyReader::default();
        assert_eq!(r.feed(b"\x1b_Gi=31;ENOSYS:x\x1b\\"), None);
        assert_eq!(r.feed(b"\x1b[?6c"), Some(GraphicsReply::Unsupported));
        // Nothing at all: the timeout's verdict is "not yet", read as unsupported.
        assert_eq!(ReplyReader::default().verdict(), GraphicsReply::Incomplete);
    }

    #[test]
    fn tracked_images_are_deleted_once() {
        track_image(900_001, true);
        track_image(900_001, true);
        track_image(900_002, true);
        track_image(900_002, false);
        let ids = IMAGES.lock().unwrap().clone();
        assert_eq!(ids.iter().filter(|&&i| i == 900_001).count(), 1);
        assert!(!ids.contains(&900_002));
        track_image(900_001, false);
        assert_eq!(delete_image(5), "\x1b_Ga=d,d=I,i=5,q=2\x1b\\");
    }

    #[test]
    fn each_cursor_shape_is_its_decscusr() {
        for (style, blinking, want) in [
            (CursorStyle::Block, true, "\x1b[1 q"),
            (CursorStyle::Block, false, "\x1b[2 q"),
            (CursorStyle::Underline, true, "\x1b[3 q"),
            (CursorStyle::Underline, false, "\x1b[4 q"),
            (CursorStyle::Line, true, "\x1b[5 q"),
            (CursorStyle::Line, false, "\x1b[6 q"),
        ] {
            let shape = CursorShape { style, blinking };
            assert_eq!(written(|o| set_cursor_shape(o, shape)), want, "{shape:?}");
        }
    }

    #[test]
    fn enter_sets_the_cursor_shape_and_restore_resets_it() {
        let line = CursorShape {
            style: CursorStyle::Line,
            blinking: true,
        };
        let entered = written(|o| start(o, false, line, None));
        assert!(
            entered.starts_with("\x1b[?1049h"),
            "the alternate screen first: {entered:?}"
        );
        assert!(entered.ends_with("\x1b[5 q"), "{entered:?}");
        assert!(entered.contains("\x1b[?1004h"), "focus reporting on: {entered:?}");
        let block = CursorShape {
            style: CursorStyle::Block,
            blinking: false,
        };
        let entered = written(|o| start(o, true, block, None));
        assert!(
            entered.ends_with("\x1b[>5u\x1b[2 q"),
            "after the kitty flags: {entered:?}"
        );

        let restored = written(|o| finish(o, false, false, None));
        assert!(restored.starts_with("\x1b[0 q"), "the user's shape: {restored:?}");
        assert!(restored.contains("\x1b[?1049l"), "{restored:?}");
        assert!(restored.contains("\x1b[?1004l"), "focus reporting off: {restored:?}");
        assert_eq!(restored.matches(" q").count(), 1, "{restored:?}");
        let restored = written(|o| finish(o, true, false, None));
        assert!(restored.starts_with("\x1b[<1u\x1b[0 q"), "{restored:?}");
    }

    #[test]
    fn set_pointer_sends_osc_22() {
        if std::env::var_os("TMUX").is_some() {
            return; // wrapped for tmux: covered by `passthrough`
        }
        let mut out = Vec::new();
        set_pointer(&mut out, Pointer::ColResize).unwrap();
        set_pointer(&mut out, Pointer::RowResize).unwrap();
        set_pointer(&mut out, Pointer::Text).unwrap();
        set_pointer(&mut out, Pointer::Default).unwrap();
        set_pointer(&mut out, Pointer::Named("pointer")).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "\x1b]22;ew-resize\x1b\\\x1b]22;ns-resize\x1b\\\x1b]22;text\x1b\\\x1b]22;default\x1b\\\x1b]22;pointer\x1b\\"
        );
    }

    #[test]
    fn pointer_names_are_css_names_or_x11_aliases() {
        assert_eq!(pointer_name("pointer"), Some("pointer"));
        assert_eq!(pointer_name("hand2"), Some("pointer"));
        assert_eq!(pointer_name("xterm"), Some("text"));
        assert_eq!(pointer_name("nwse-resize"), Some("nwse-resize"));
        assert_eq!(pointer_name("evil\x1b[2J"), None);
        assert_eq!(pointer_name(""), None);
    }

    fn identity(root: &str, single: Option<&str>) -> Identity {
        Identity {
            host: "box.local".into(),
            ..Identity::new("jed", Path::new(root), single.map(Path::new), Path::new("/Users/me"))
        }
    }

    fn cursor() -> CursorShape {
        CursorShape {
            style: CursorStyle::Line,
            blinking: true,
        }
    }

    #[test]
    fn start_names_the_window_and_finish_clears_it() {
        let id = identity("/Users/me/my 100%/é", None);
        let entered = written(|o| start(o, false, cursor(), Some(&id)));
        assert!(
            entered.starts_with("\x1b[?1049h\x1b[22;0t"),
            "the title pushed: {entered:?}"
        );
        assert!(entered.contains("\x1b]2;jed ~/my 100%/é\x1b\\"), "{entered:?}");
        let jed = passthrough("\x1b]1337;SetUserVar=jed=MQ==\x07");
        let root = passthrough("\x1b]1337;SetUserVar=jed_workspace=L1VzZXJzL21lL215IDEwMCUvw6k=\x07");
        assert!(entered.contains(&format!("{jed}{root}")), "both user vars: {entered:?}");
        assert!(
            entered.contains("\x1b]7;file://box.local/Users/me/my%20100%25/%C3%A9\x1b\\"),
            "OSC 7, percent-encoded: {entered:?}"
        );
        assert!(
            entered.ends_with("\x1b[5 q"),
            "the cursor shape still last: {entered:?}"
        );

        let restored = written(|o| finish(o, false, false, Some("jed")));
        let cleared = format!(
            "{}{}\x1b[23;0t",
            passthrough("\x1b]1337;SetUserVar=jed\x07"),
            passthrough("\x1b]1337;SetUserVar=jed_workspace\x07")
        );
        assert!(restored.ends_with(&cleared), "vars cleared, title popped: {restored:?}");
        let plain = written(|o| finish(o, false, false, None));
        assert!(!plain.contains("1337") && !plain.contains("\x1b[23;0t"), "{plain:?}");
    }

    #[test]
    fn a_workspace_title_overrides_only_the_title() {
        let id = identity("/Users/me/proj", None).with_title(Some("api ~ box"));
        assert_eq!(id.title_sequence(), "\x1b]2;jed api ~ box\x1b\\");
        let entered = written(|o| start(o, false, cursor(), Some(&id)));
        assert!(
            entered.starts_with("\x1b[?1049h\x1b[22;0t\x1b]2;jed api ~ box\x1b\\"),
            "pushed once, then the override: {entered:?}"
        );
        assert!(
            entered.contains(&passthrough(
                "\x1b]1337;SetUserVar=jed_workspace=L1VzZXJzL21lL3Byb2o=\x07"
            )),
            "the real root: {entered:?}"
        );
        assert!(
            entered.contains("\x1b]7;file://box.local/Users/me/proj\x1b\\"),
            "{entered:?}"
        );
        assert_eq!(id.title_override(), Some("api ~ box"));
    }

    #[test]
    fn a_reload_re_sends_the_title_without_pushing_it() {
        let mut id = identity("/Users/me/proj", None);
        id.set_title(Some("api\x1b]2;evil\x07"));
        assert_eq!(
            id.title_sequence(),
            "\x1b]2;jed api]2;evil\x1b\\",
            "control characters dropped"
        );
        assert!(
            !id.title_sequence().contains("\x1b[22;0t"),
            "the title stack is pushed only at start"
        );
        id.set_title(None);
        assert_eq!(id.title_sequence(), "\x1b]2;jed ~/proj\x1b\\", "the root's title again");
    }

    #[test]
    fn the_branch_follows_the_title() {
        let mut id = identity("/Users/me/proj", None);
        assert!(id.set_branch(Some("main")));
        assert!(!id.set_branch(Some("main")), "unchanged");
        assert_eq!(id.title_text(), "jed ~/proj (main)");
        id.set_title(Some("api"));
        assert_eq!(id.title_text(), "jed api (main)", "after an override too");
        assert!(id.set_branch(Some("x\x1b]2;evil\x07")));
        assert_eq!(
            id.title_sequence(),
            "\x1b]2;jed api (x]2;evil)\x1b\\",
            "control characters dropped"
        );
        assert!(id.set_branch(None));
        assert_eq!(id.title_text(), "jed api");
    }

    #[test]
    fn a_non_utf8_root_is_sent_as_its_bytes() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let root = Path::new(OsStr::from_bytes(b"/tmp/a\xffb"));
        let id = Identity {
            host: String::new(),
            ..Identity::new("jed", root, None, Path::new("/Users/me"))
        };
        let entered = id.start();
        // base64 of the bytes `/tmp/a\xffb`, not of a lossy U+FFFD.
        assert!(
            entered.contains(&passthrough("\x1b]1337;SetUserVar=jed_workspace=L3RtcC9h/2I=\x07")),
            "{entered:?}"
        );
        assert!(entered.contains("\x1b]7;file:///tmp/a%FFb\x1b\\"), "{entered:?}");
        assert!(entered.contains("\x1b]2;jed /tmp/a\u{fffd}b\x1b\\"), "{entered:?}");
    }

    #[test]
    fn single_file_mode_titles_the_file_without_a_workspace() {
        let id = identity("/Users/me/proj", Some("/Users/me/proj/notes.txt"));
        let entered = written(|o| start(o, false, cursor(), Some(&id)));
        assert!(entered.contains("\x1b]2;jed ~/proj/notes.txt\x1b\\"), "{entered:?}");
        assert!(entered.contains(&passthrough("\x1b]1337;SetUserVar=jed=MQ==\x07")));
        assert!(!entered.contains("jed_workspace"), "{entered:?}");
        assert!(!entered.contains("\x1b]7;"), "{entered:?}");
    }

    #[test]
    fn the_title_drops_control_characters() {
        let id = identity("/tmp/a\x1b]2;evil\x07b\u{9b}c\x7f", None);
        let title = id.start();
        assert!(title.contains("\x1b]2;jed /tmp/a]2;evilbc\x1b\\"), "{title:?}");
    }

    /// A name other than "jed" reaches the title, both user vars and their clearing.
    #[test]
    fn the_app_name_is_the_callers() {
        let id = Identity {
            host: "box.local".into(),
            ..Identity::new("alice", Path::new("/Users/me/proj"), None, Path::new("/Users/me"))
        };
        assert_eq!(id.title_text(), "alice ~/proj");
        assert_eq!(id.clone().with_title(Some("api")).title_text(), "alice api");
        let entered = written(|o| start(o, false, cursor(), Some(&id)));
        assert!(entered.contains("\x1b]2;alice ~/proj\x1b\\"), "{entered:?}");
        let vars = format!(
            "{}{}",
            passthrough("\x1b]1337;SetUserVar=alice=MQ==\x07"),
            passthrough("\x1b]1337;SetUserVar=alice_workspace=L1VzZXJzL21lL3Byb2o=\x07")
        );
        assert!(entered.contains(&vars), "{entered:?}");
        assert!(!entered.contains("jed"), "{entered:?}");

        let restored = written(|o| finish(o, false, false, Some("alice")));
        let cleared = format!(
            "{}{}\x1b[23;0t",
            passthrough("\x1b]1337;SetUserVar=alice\x07"),
            passthrough("\x1b]1337;SetUserVar=alice_workspace\x07")
        );
        assert!(restored.ends_with(&cleared), "{restored:?}");
        assert!(!restored.contains("jed"), "{restored:?}");

        let single = Identity::new("alice", Path::new("/p"), Some(Path::new("/p/f.txt")), Path::new("/h"));
        let entered = written(|o| start(o, false, cursor(), Some(&single)));
        assert!(entered.contains("SetUserVar=alice="), "{entered:?}");
        assert!(!entered.contains("alice_workspace"), "{entered:?}");
    }

    /// `restore` reads the app name `enter` stored, even after the lock was poisoned by a panic.
    #[test]
    fn the_remembered_app_survives_a_poisoned_lock() {
        assert_eq!(remember_identity(None), None, "nothing sent yet");
        assert_eq!(remember_identity(Some("alice".into())), None);
        let _ = std::thread::spawn(|| {
            let _guard = IDENTITY_APP.lock().unwrap();
            panic!("poison the lock");
        })
        .join();
        assert!(IDENTITY_APP.is_poisoned());
        assert_eq!(remember_identity(None).as_deref(), Some("alice"));
        assert_eq!(remember_identity(None), None, "taken once");
        IDENTITY_APP.clear_poison();
    }
}
