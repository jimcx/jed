//! One task run in a PTY (`portable-pty`), its output parsed into a `vt100` screen with
//! scrollback.
//!
//! Threads per run (none on the UI thread): the spawn (`spawn_blocking`: `openpty`, then
//! `posix_spawn` on Linux with glibc (`run/posix_spawn.rs`: no fork of the app), portable-pty's fork
//! / exec elsewhere),
//! then a reader (PTY output → `Shared::parser`), a waiter (the exit status) and a tokio task that
//! turns output into at most one `Event::Output` per `FRAME`. The child is a session leader
//! (`setsid`) and the PTY its controlling terminal, so its process group is
//! everything the shell started: kills signal the whole group.
//!
//! Input (`write`: keys, pastes) goes through a channel to a writer thread, so a process that
//! doesn't read never blocks the UI thread. Input written while the run is still starting is kept
//! and sent first once the process runs.
//!
//! The waiter sees the exit with `waitid(WNOWAIT)` and reaps only with the state locked, so a kill
//! never signals a reaped (reusable) pid. It reaps after the reader hit end of output (bounded by
//! `OUTPUT_GRACE`: a background process can hold the PTY open; longer, up to `OUTPUT_MAX`, while
//! output is still unread or being parsed), so `Exited` means the screen holds all the output.
//!
//! A shell's tab follows the OSC codes its terminal sends: `133;B` (a command starts) and
//! `133;D;<code>` (it finished) from the shell integration, and a program's own window title
//! (OSC 0 / 2, vim's for one) while it runs. `TitleCallback` turns them into
//! `Event::Foreground`. A program's OSC 52 copy becomes `Event::Clipboard`. The same codes (plus `633;E`, the command line, and OSC 7, the directory)
//! fill a ring of the last `StartOptions::command_ring` `CommandRecord`s, each anchored to absolute rows so
//! `Run::command_output` can read its text back while the scrollback still holds it. A run whose env has the
//! app's IPC variable also gets the terminal variable `=<RunId>` (`EnvNames`, set in `Run::start`).
//!
//! Synchronized output (`CSI ? 2026 h` … `l`): the reader holds an update's output back unparsed
//! and feeds it to the screen in one go when it ends (`run/sync.rs`, timed out by the notifier).
//!
//! The program's kitty keyboard protocol flags (`CSI > f u` push, `CSI < n u` pop, `CSI = f ; m u` set; a
//! stack per screen, capped, cleared by `ESC c` and when the output ends) are `Run::kitty_flags`, read
//! by the apps for `keys::encode`. The parser answers only `CSI ? u` (`CSI ? flags u`), DA1
//! (`CSI ? 62 ; 22 c`), DSR and DECRQM for mode 2026: the reader thread queues the answer into the writer's channel as
//! `Input::Reply` (kept in `State::queued` while the process starts, dropped once it ended).
//!
//! The scroll bar (`TerminalScroll`, `Run::scrollable`) is the scrollback as a `Scrollable` in
//! rows; the kept-line count the bar needs as `max_top` is `Screen::scrollback_len()`
//! (`scrollbar_extent`).

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use portable_pty::{CommandBuilder, MasterPty, PtySize};

use crate::select;
use crate::spec::Spec;
use jtui::scrollbar::{Scroll, Scrollable};

/// Lines of output kept above the screen unless the `scrollback` setting says otherwise.
pub const SCROLLBACK: usize = 5_000;

/// How a run keeps its output above the screen (the `scrollback` and `scrollback_compression`
/// settings, read when the run is created). A bare line count means no compression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scrollback {
    pub lines: usize,
    /// Keep old lines zstd-compressed (`vt100`'s `compress` feature).
    pub compress: bool,
}

impl From<usize> for Scrollback {
    fn from(lines: usize) -> Self {
        Self { lines, compress: false }
    }
}
/// At most one `Event::Output` per run this often.
pub const FRAME: Duration = Duration::from_millis(20);
/// `kill`: SIGHUP first, SIGKILL if the process is still there this much later.
pub const KILL_GRACE: Duration = Duration::from_secs(1);
/// After the process exits, how long to wait for the rest of its output.
const OUTPUT_GRACE: Duration = Duration::from_millis(250);
/// Past `OUTPUT_GRACE`, the wait goes on while output is left to read (a reader thread starved on
/// a loaded machine), up to this: a background process writing on can't hold the exit back.
const OUTPUT_MAX: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RunId(pub u64);

/// What a run tells the app (through the `Sink`); its `status()` / `screen()` say the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The process is running.
    Started(RunId),
    /// New output is on the screen (at most one per `FRAME`).
    Output(RunId),
    /// The terminal's title changed through its OSC codes: `name` runs in it now, or the shell is
    /// back at its prompt (`idle`), the last command having failed (`error`). A shell's tab title
    /// follows it.
    Foreground {
        id: RunId,
        name: String,
        idle: bool,
        error: bool,
    },
    /// The program set the clipboard through OSC 52 (`ESC ] 52 ; c ; <base64> BEL`): `text`, decoded
    /// (invalid UTF-8 replaced), never empty, at most `CLIPBOARD_MAX` bytes. The app puts it on its
    /// own clipboard, so it reaches the outer terminal. Reads (`52;c;?`) aren't answered: a program
    /// in a pane can't read the clipboard.
    Clipboard { id: RunId, text: String },
    /// The process exited (all its output read) or never started: `Exited` / `Failed`.
    Ended(RunId),
}

/// The most an OSC 52 copy can carry, decoded; a bigger one is dropped (and logged).
pub const CLIPBOARD_MAX: usize = 1 << 20;

pub type Sink = Arc<dyn Fn(Event) + Send + Sync>;

/// The title a terminal sets through its OSC codes (FinalTerm's semantic prompts, which the shell
/// integration's preexec / precmd hooks send, and a program's own OSC 0 / 2). Runs on the reader
/// thread inside the parser: `133;B` starts a command (the `OSC 0 <first word>` that follows names
/// it), `133;D;<code>` finishes it (a non-zero code marks `error`), and an OSC 0 / 2 title shows
/// while it runs until `133;D` resets it. Reports each state as `Event::Foreground`.
pub struct TitleCallback {
    id: RunId,
    sink: Sink,
    /// The shell's own name: the title at its prompt, and until a command names itself.
    base: String,
    /// The title the terminal last set (sanitized); `None` means the base one.
    title: Option<String>,
    /// Between `133;B` and `133;D`: a command runs.
    running: bool,
    /// The last command finished with a non-zero exit code.
    error: bool,
    /// The last `ring` commands, oldest first.
    commands: VecDeque<CommandRecord>,
    /// How many commands the ring keeps.
    ring: usize,
    /// The id the next command gets.
    next_command: u64,
    /// The directory the shell last reported (OSC 7), the cwd of the next command.
    cwd: Option<PathBuf>,
    /// The program's kitty keyboard flags, a stack per screen.
    kitty: KittyStacks,
    /// The mouse pointer shapes the program asked for (OSC 22), a stack per screen.
    pointer: PointerStacks,
    /// Alternate scroll (`CSI ? 1007 h`, on by default as in most terminals): the wheel on the
    /// alternate screen, with no mouse reporting, sends cursor keys.
    alternate_scroll: bool,
    /// Focus reporting (`CSI ? 1004 h`): the program is sent `CSI I` / `CSI O` when its terminal
    /// gains or loses the focus (`Run::set_focused`).
    focus_reporting: bool,
    /// Whether the host last said this terminal has the focus (false until it says so).
    focused: bool,
    /// Synchronized output (`CSI ? 2026 h`) as the parser last saw it, for DECRQM; the reader
    /// holds the update's output back itself (`run/sync.rs`).
    synchronized: bool,
    /// Answers to the program's queries, waiting for the reader thread to send them.
    replies: Vec<u8>,
    /// The last chunk fed to the parser ended in `ESC`: an `ESC c` (RIS) may straddle chunks.
    esc_pending: bool,
    /// The OSC 8 hyperlinks printed (`links`).
    links: crate::links::Links,
}

/// kitty's limit on a flag stack, so a program pushing in a loop can't grow it without bound; a
/// push onto a full stack drops the oldest entry.
const KITTY_STACK_LIMIT: usize = 256;

/// The flags the kitty keyboard protocol's `CSI > f u` pushes, one stack per screen (the main and
/// the alternate one, as the spec says). The top of the active screen's stack is in force.
#[derive(Default)]
struct KittyStacks {
    main: Vec<u8>,
    alternate: Vec<u8>,
}

impl KittyStacks {
    fn stack(&mut self, alternate: bool) -> &mut Vec<u8> {
        if alternate { &mut self.alternate } else { &mut self.main }
    }

    fn push(&mut self, alternate: bool, flags: u8) {
        let stack = self.stack(alternate);
        if stack.len() == KITTY_STACK_LIMIT {
            stack.remove(0);
        }
        stack.push(flags);
    }

    /// Pops `n` entries (popping past the bottom empties the stack).
    fn pop(&mut self, alternate: bool, n: usize) {
        let stack = self.stack(alternate);
        stack.truncate(stack.len().saturating_sub(n));
    }

    /// `CSI = flags ; mode u` on the top entry: 1 set, 2 or, 3 and-not.
    fn set(&mut self, alternate: bool, flags: u8, mode: u16) {
        let stack = self.stack(alternate);
        if stack.is_empty() {
            stack.push(0);
        }
        let top = stack.last_mut().expect("just filled");
        match mode {
            1 => *top = flags,
            2 => *top |= flags,
            3 => *top &= !flags,
            _ => {}
        }
    }

    fn current(&self, alternate: bool) -> u8 {
        let stack = if alternate { &self.alternate } else { &self.main };
        stack.last().copied().unwrap_or(0)
    }

    fn clear(&mut self) {
        self.main.clear();
        self.alternate.clear();
    }
}

/// The most OSC 22 pushes a screen's stack keeps (the oldest is dropped past it).
const POINTER_STACK_LIMIT: usize = 64;

/// The pointer shapes a program set with OSC 22, kitty's form: `OSC 22 ; name ST` (or `=name`)
/// replaces the top of the active screen's stack, `>name` pushes, `<` pops, and an empty name
/// resets it; `name` may be a comma-separated list of fallbacks (the first one jtui knows wins).
/// Queries (`?name`) aren't answered. An entry of `None` is a name we don't pass on: kept so a
/// later pop stays balanced, but it asks for nothing. The top of the active screen's stack is the
/// program's shape; none (empty stack) leaves the app's own.
#[derive(Default)]
struct PointerStacks {
    main: Vec<Option<&'static str>>,
    alternate: Vec<Option<&'static str>>,
}

impl PointerStacks {
    fn osc(&mut self, alternate: bool, payload: &[u8]) {
        let stack = if alternate { &mut self.alternate } else { &mut self.main };
        let text = String::from_utf8_lossy(payload);
        let name = |list: &str| list.split(',').find_map(|n| jtui::terminal::pointer_name(n.trim()));
        match text.as_bytes().first() {
            Some(b'?') => {}
            Some(b'<') => {
                stack.pop();
            }
            Some(b'>') => {
                if stack.len() == POINTER_STACK_LIMIT {
                    stack.remove(0);
                }
                stack.push(name(&text[1..]));
            }
            _ => {
                let list = text.strip_prefix('=').unwrap_or(&text);
                if list.is_empty() {
                    stack.clear();
                } else if let Some(top) = stack.last_mut() {
                    *top = name(list);
                } else {
                    stack.push(name(list));
                }
            }
        }
    }

    fn current(&self, alternate: bool) -> Option<&'static str> {
        let stack = if alternate { &self.alternate } else { &self.main };
        stack.last().copied().flatten()
    }

    fn clear(&mut self) {
        self.main.clear();
        self.alternate.clear();
    }
}

/// DA1's answer: a VT220 with colour (`CSI ? 62 ; 22 c`). Programs send `CSI ? u` then DA1 and
/// take the first answer as the verdict, so it has to be answered.
const DEVICE_ATTRIBUTES: &[u8] = b"\x1b[?62;22c";

/// The two environment variables an app uses to tell a process which app instance and which
/// terminal it runs in (the app's socket variable and a terminal-number variable).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnvNames {
    /// The variable holding the app's socket path; set by the app on the spec.
    pub ipc: &'static str,
    /// Set by `Run::start` to the run's id when the spec has `ipc`.
    pub terminal: &'static str,
}

/// What `Run::start` takes beyond the process and its screen.
#[derive(Debug, Clone, Copy)]
pub struct StartOptions {
    pub env: EnvNames,
    /// How many finished commands a run remembers (jed: 50).
    pub command_ring: usize,
}

/// One command a shell with the integration ran: what it typed (`633;E`, `None` from a snippet
/// that doesn't send it), where, when, how it ended, and where its output sits in the terminal as
/// absolute rows (`Screen::scrolled_lines` + the row on screen) so the text can be read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRecord {
    /// Counts up per run, from 1.
    pub id: u64,
    pub command: Option<String>,
    pub cwd: Option<PathBuf>,
    pub started: Instant,
    /// The wall-clock time it started (for showing a time of day).
    pub started_at: SystemTime,
    /// `None` while it runs.
    pub finished: Option<Instant>,
    pub exit: Option<i32>,
    /// The first row of its output.
    pub start_row: u64,
    /// One past the last row of its output (not known while it runs).
    pub end_row: u64,
}

/// A command's output as read back from the terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub text: String,
    /// Lines were dropped: the scrollback no longer holds the start, or `max_lines` cut it (the
    /// last lines are kept).
    pub truncated: bool,
    pub running: bool,
}

impl TitleCallback {
    fn new(id: RunId, sink: Sink, base: String, ring: usize) -> TitleCallback {
        TitleCallback {
            id,
            sink,
            base,
            title: None,
            running: false,
            error: false,
            commands: VecDeque::new(),
            ring,
            next_command: 1,
            cwd: None,
            kitty: KittyStacks::default(),
            pointer: PointerStacks::default(),
            alternate_scroll: true,
            focus_reporting: false,
            focused: false,
            synchronized: false,
            replies: Vec::new(),
            esc_pending: false,
            links: crate::links::Links::default(),
        }
    }

    /// The kitty keyboard flags in force on the screen `alternate` says (0 = legacy keys).
    fn kitty_flags(&self, alternate: bool) -> u8 {
        self.kitty.current(alternate)
    }

    /// The modes a reset (`ESC c`) or the end of output drops: kitty keyboard flags, pointer
    /// shapes, focus reporting, synchronized output, alternate scroll back on.
    fn reset_modes(&mut self) {
        self.kitty.clear();
        self.pointer.clear();
        self.alternate_scroll = true;
        self.focus_reporting = false;
        self.synchronized = false;
    }

    /// The answers queued since the last call (no allocation when there are none).
    fn take_replies(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.replies)
    }

    /// The remembered commands, oldest first.
    pub fn commands(&self) -> &VecDeque<CommandRecord> {
        &self.commands
    }

    /// Starts a record at the cursor's row, unless one is running: a second `133;B` is bash's DEBUG
    /// trap firing for the next simple command of the same line (it changes nothing).
    fn start_command(&mut self, screen: &vt100::Screen) {
        let row = absolute_cursor_row(screen);
        if self.commands.back().is_some_and(|c| c.finished.is_none()) {
            return;
        }
        if self.commands.len() == self.ring {
            self.commands.pop_front();
        }
        self.commands.push_back(CommandRecord {
            id: self.next_command,
            command: None,
            cwd: self.cwd.clone(),
            started: Instant::now(),
            started_at: SystemTime::now(),
            finished: None,
            exit: None,
            start_row: row,
            end_row: row,
        });
        self.next_command += 1;
    }

    /// A `133;C`: the running command's output starts at the cursor, where its command line ended.
    fn reanchor_command(&mut self, screen: &vt100::Screen) {
        let row = absolute_cursor_row(screen);
        if let Some(c) = self.commands.back_mut().filter(|c| c.finished.is_none()) {
            c.start_row = row;
        } else {
            self.start_command(screen);
        }
    }

    fn finish_command(&mut self, screen: &vt100::Screen, exit: Option<i32>) {
        let (row, col) = screen.cursor_position();
        // Output that ended without a newline leaves its last line under the cursor.
        let end = screen.scrolled_lines() + u64::from(row) + u64::from(col > 0);
        if let Some(c) = self.commands.back_mut().filter(|c| c.finished.is_none()) {
            c.finished = Some(Instant::now());
            c.exit = exit;
            c.end_row = end.max(c.start_row);
        }
    }

    /// The snippets name a command by its first word, which for `sudo dnf update` is `sudo`: a
    /// title that is the running command line's first word becomes [`program_of`] that line
    /// (`dnf`). A program's own title, or one with no command line (an old snippet), is kept.
    fn unwrapped(&self, title: String) -> String {
        let line = self
            .commands
            .back()
            .filter(|c| self.running && c.finished.is_none())
            .and_then(|c| c.command.as_deref());
        match line.and_then(|l| Some((l.split_whitespace().next()?, program_of(l)?))) {
            Some((first, program)) if first == title => sanitized(program).unwrap_or(title),
            _ => title,
        }
    }

    /// Reports the current state through the sink.
    fn report(&self) {
        (self.sink)(Event::Foreground {
            id: self.id,
            name: self.title.clone().unwrap_or_else(|| self.base.clone()),
            idle: !self.running,
            error: self.error,
        });
    }
}

impl vt100::Callbacks for TitleCallback {
    /// OSC 52: a copy, whatever selection it names (`c`, `p`, `s`, …), sent on as
    /// `Event::Clipboard`. An empty one (xterm's "clear") is ignored.
    fn copy_to_clipboard(&mut self, _screen: &mut vt100::Screen, _ty: &[u8], data: &[u8]) {
        if data.is_empty() {
            return;
        }
        // The encoded length first, so a huge one isn't decoded only to be dropped.
        if data.len() > CLIPBOARD_MAX.div_ceil(3) * 4 {
            tracing::warn!(id = ?self.id, bytes = data.len(), "OSC 52 copy too large, dropped");
            return;
        }
        let Some(bytes) = jtui::clipboard::base64_decode(data) else {
            tracing::debug!(id = ?self.id, "OSC 52 copy with invalid base64, dropped");
            return;
        };
        if bytes.is_empty() || bytes.len() > CLIPBOARD_MAX {
            return;
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        (self.sink)(Event::Clipboard { id: self.id, text });
    }

    /// OSC 0 and 2: the window title (a program's own, while it runs).
    fn set_window_title(&mut self, _screen: &mut vt100::Screen, title: &[u8]) {
        self.title = sanitized(&String::from_utf8_lossy(title)).map(|t| self.unwrapped(t));
        self.report();
    }

    /// OSC 133: FinalTerm's semantic-prompt markers. Only `B` (preexec) and `D` (precmd) carry
    /// what a tab shows; the command's start (`C`) doesn't change it. A prompt's start (`A`)
    /// marks the cursor's row for Terminal: Clear and changes nothing else.
    fn unhandled_osc(&mut self, screen: &mut vt100::Screen, params: &[&[u8]]) {
        match params {
            [b"133", b"A", ..] => screen.mark_prompt(),
            [b"133", b"B"] => {
                self.start_command(screen);
                self.running = true;
                self.error = false;
                // The snippet's OSC 0 with the command's first word comes next.
                self.title = None;
                self.report();
            }
            // The command's output starts here (the snippets send only `B`).
            [b"133", b"C"] => self.reanchor_command(screen),
            // `633;E;<command line>` (VS Code's): what was typed, escaped (`\\`, `\xNN`).
            [b"633", b"E", rest @ ..] => {
                let line = rest.join(&b';');
                // The first one wins: bash sends one per simple command of a line.
                if let Some(c) = self
                    .commands
                    .back_mut()
                    .filter(|c| c.finished.is_none() && c.command.is_none())
                {
                    c.command = Some(unescape_command(&line));
                }
            }
            // OSC 7 `file://host/path`: the shell's directory (a `;` in it split the params).
            [b"7", rest @ ..] => self.cwd = file_url_path(&rest.join(&b';')),
            // OSC 8: a hyperlink opens or closes (`links`).
            [b"8", rest @ ..] => self.links.osc(screen, rest),
            // OSC 22: the mouse pointer's shape over the terminal (`PointerStacks`).
            [b"22", rest @ ..] => self.pointer.osc(screen.alternate_screen(), &rest.join(&b';')),
            // `133;D;<code>`; FinalTerm also allows `133;D` with no code, a success.
            [b"133", b"D", rest @ ..] => {
                let code = match rest {
                    [] => Some(0),
                    [c, ..] => std::str::from_utf8(c).ok().and_then(|c| c.parse().ok()),
                };
                self.finish_command(screen, code);
                self.running = false;
                self.error = !matches!(rest, [] | [b"0"]);
                self.title = None;
                self.report();
            }
            _ => {}
        }
    }

    /// The kitty keyboard protocol's `CSI > f u` (push), `CSI < n u` (pop), `CSI = f ; m u` (set)
    /// and `CSI ? u` (query, answered `CSI ? flags u`), DA1 (`CSI c`, `CSI 0 c`) and DSR: status
    /// (`CSI 5 n`, answered `CSI 0 n`) and the cursor position (`CSI 6 n`, answered `CSI row ; col R`,
    /// 1-based, the row from the scroll region's top in origin mode), and DECRQM for synchronized
    /// output (`CSI ? 2026 $ p`, answered `CSI ? 2026 ; 1 $ y` while it is set, `; 2` while not).
    /// Nothing else is answered (not DECRQM for other modes, DECXCPR `CSI ? 6 n`, DA2 `CSI > c`,
    /// XTVERSION).
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        let param = |n: usize| params.get(n).and_then(|p| p.first().copied());
        if (i1, i2, c) == (Some(b'?'), Some(b'$'), 'p') && param(0) == Some(2026) {
            let state = if self.synchronized { 1 } else { 2 };
            self.replies
                .extend_from_slice(format!("\x1b[?2026;{state}$y").as_bytes());
        }
        if i2.is_some() {
            return;
        }
        let alternate = screen.alternate_screen();
        match (i1, c) {
            (Some(b'>'), 'u') => self.kitty.push(alternate, kitty_bits(param(0))),
            (Some(b'<'), 'u') => self.kitty.pop(alternate, param(0).map_or(1, |n| usize::from(n).max(1))),
            (Some(b'='), 'u') => self.kitty.set(alternate, kitty_bits(param(0)), param(1).unwrap_or(1)),
            (Some(b'?'), 'u') => {
                let flags = self.kitty.current(alternate);
                self.replies.extend_from_slice(format!("\x1b[?{flags}u").as_bytes());
            }
            (None, 'c') if matches!(param(0), None | Some(0)) => self.replies.extend_from_slice(DEVICE_ATTRIBUTES),
            (None, 'n') if param(0) == Some(5) => self.replies.extend_from_slice(b"\x1b[0n"),
            (None, 'n') if param(0) == Some(6) => {
                let (mut row, col) = screen.cursor_position();
                // A pending wrap leaves the cursor one past the last column; xterm reports the last.
                let col = col.min(screen.size().1.get() - 1);
                if screen.origin_mode() {
                    row = row.saturating_sub(screen.scroll_region().0);
                }
                let reply = format!("\x1b[{};{}R", u32::from(row) + 1, u32::from(col) + 1);
                self.replies.extend_from_slice(reply.as_bytes());
            }
            // DECSET / DECRST 1007, alternate scroll, 1004, focus reporting, and 2026, synchronized
            // output (vt100 hands over each mode it doesn't know).
            (Some(b'?'), 'h' | 'l') => {
                for p in params {
                    match p.first() {
                        Some(1007) => self.alternate_scroll = c == 'h',
                        Some(1004) => self.focus_reporting = c == 'h',
                        Some(2026) => self.synchronized = c == 'h',
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

/// A flags parameter as the protocol's five bits (default 0).
fn kitty_bits(p: Option<u16>) -> u8 {
    (p.unwrap_or(0) & 0x1f) as u8
}

/// Commands that run the command after them, which a tab title sees through: each one's name,
/// its short options that take a value (`-u root`, `-uroot`) and its long ones (`--user root`;
/// `--user=root` needs no entry). sudo's `-h` is left out: alone it is `--help`.
const WRAPPERS: &[(&str, &str, &[&str])] = &[
    (
        "sudo",
        "CDgpRrTtUu",
        &[
            "chdir",
            "chroot",
            "close-from",
            "command-timeout",
            "group",
            "host",
            "other-user",
            "prompt",
            "role",
            "type",
            "user",
        ],
    ),
    ("doas", "Cu", &[]),
    ("env", "CSu", &["chdir", "split-string", "unset"]),
    ("nice", "n", &["adjustment"]),
    ("ionice", "cn", &["class", "classdata"]),
    ("nohup", "", &[]),
    ("time", "fo", &["format", "output"]),
    ("exec", "a", &[]),
    ("command", "", &[]),
    ("builtin", "", &[]),
];

/// The program a command line runs, past `NAME=value` assignments and [`WRAPPERS`] with their
/// options: `dnf` for `sudo -u root dnf update`, `make` for `FOO=1 nice -n 5 make`. A wrapper
/// with no command after it (`sudo -i`) is itself; `None` for a line of no words. The line is
/// split on whitespace only (no quoting): it names a tab, nothing runs it.
pub(crate) fn program_of(line: &str) -> Option<&str> {
    let mut words = line.split_whitespace().peekable();
    let mut wrapper = None;
    while let Some(word) = words.next() {
        if is_assignment(word) {
            continue;
        }
        if matches!(word, "|" | "||" | "&&" | ";" | "&") {
            break;
        }
        let Some(&(_, short, long)) = WRAPPERS.iter().find(|(name, ..)| *name == word) else {
            return Some(word);
        };
        wrapper = Some(word);
        while let Some(option) = words.next_if(|w| w.len() > 1 && w.starts_with('-')) {
            if option == "--" {
                break;
            }
            let takes_value = match option.strip_prefix("--") {
                Some(name) => long.contains(&name),
                // The first value-taking letter ends the cluster: its value is the rest, else
                // the next word.
                None => option[1..]
                    .char_indices()
                    .find(|&(_, c)| short.contains(c))
                    .is_some_and(|(i, c)| i + c.len_utf8() == option.len() - 1),
            };
            if takes_value {
                words.next();
            }
        }
    }
    wrapper
}

/// A shell assignment before a command: `NAME=value`, `NAME` a letter or `_` then letters,
/// digits and `_`.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// The cursor's row counted from the first row the terminal ever had.
fn absolute_cursor_row(screen: &vt100::Screen) -> u64 {
    screen.scrolled_lines() + u64::from(screen.cursor_position().0)
}

/// Undoes `633;E`'s escaping: `\\` is a backslash and `\xNN` a byte.
fn unescape_command(raw: &[u8]) -> String {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'\\' {
            if raw.get(i + 1) == Some(&b'\\') {
                out.push(b'\\');
                i += 2;
                continue;
            }
            if raw.get(i + 1) == Some(&b'x')
                && let Some(b) = raw.get(i + 2..i + 4).and_then(hex_byte)
            {
                out.push(b);
                i += 4;
                continue;
            }
        }
        out.push(raw[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_byte(two: &[u8]) -> Option<u8> {
    // `from_str_radix` alone would take a sign (`+f`).
    if !two.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    u8::from_str_radix(std::str::from_utf8(two).ok()?, 16).ok()
}

/// The path of a `file://host/path` URL, percent-decoded; `None` for anything else.
pub(crate) fn file_url_path(url: &[u8]) -> Option<PathBuf> {
    let rest = url.strip_prefix(b"file://")?;
    let path = &rest[rest.iter().position(|&b| b == b'/')?..];
    let mut out = Vec::with_capacity(path.len());
    let mut i = 0;
    while i < path.len() {
        if path[i] == b'%'
            && let Some(b) = path.get(i + 1..i + 3).and_then(hex_byte)
        {
            out.push(b);
            i += 3;
        } else {
            out.push(path[i]);
            i += 1;
        }
    }
    // Paths are bytes on Unix: a non-UTF-8 name must survive.
    #[cfg(unix)]
    let path = PathBuf::from(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(out));
    #[cfg(not(unix))]
    let path = PathBuf::from(String::from_utf8_lossy(&out).into_owned());
    (!path.as_os_str().as_encoded_bytes().contains(&0)).then_some(path)
}

/// [`Run::scroll_to_command`] on a parser.
fn scroll_to_start(parser: &mut vt100::Parser<TitleCallback>, id: u64) -> bool {
    let Some(start) = parser
        .callbacks()
        .commands()
        .iter()
        .find(|c| c.id == id)
        .map(|c| c.start_row)
    else {
        return false;
    };
    let screen = parser.screen_mut();
    let oldest = screen.scrolled_lines().saturating_sub(screen.scrollback_len() as u64);
    if start < oldest {
        return false;
    }
    let top = (start - oldest) as usize;
    screen.set_scrollback(usize::MAX);
    let max = screen.scrollback();
    screen.set_scrollback(max.saturating_sub(top));
    true
}

/// [`Run::command_output`] on a parser.
fn command_text(parser: &mut vt100::Parser<TitleCallback>, id: u64, max_lines: usize) -> Option<CommandOutput> {
    let rec = parser.callbacks().commands().iter().find(|c| c.id == id)?.clone();
    let screen = parser.screen_mut();
    let running = rec.finished.is_none();
    let top = screen.scrolled_lines();
    let (rows, cols) = screen.size();
    let (cursor_row, cursor_col) = screen.cursor_position();
    let end = if running {
        top + u64::from(cursor_row) + u64::from(cursor_col > 0)
    } else {
        rec.end_row
    };
    let oldest = top - screen.scrollback_len() as u64;
    let mut truncated = rec.start_row < oldest;
    let mut start = rec.start_row.max(oldest);
    let wanted = max_lines.max(1) as u64;
    if end.saturating_sub(start) > wanted {
        start = end - wanted;
        truncated = true;
    }
    let saved = screen.scrollback();
    let mut text = String::new();
    let mut row = start;
    while row < end {
        // Scroll so `row` is the top line (rows on the live screen: no scrolling, skip down).
        screen.set_scrollback(top.saturating_sub(row) as usize);
        let skip = row - (top - screen.scrollback() as u64);
        let shown = (end - row).min(u64::from(rows.get()) - skip);
        for (i, line) in screen
            .rows(0, cols.get())
            .enumerate()
            .skip(skip as usize)
            .take(shown as usize)
        {
            text.push_str(&line);
            if !screen.row_wrapped(i as u16) {
                text.push('\n');
            }
        }
        row += shown;
    }
    screen.set_scrollback(saved);
    Some(CommandOutput {
        text,
        truncated,
        running,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Being spawned off the UI thread.
    Starting,
    Running,
    Exited(Exit),
    /// Couldn't start (no such cwd, spawn error): the message.
    Failed(String),
}

impl Status {
    pub fn is_running(&self) -> bool {
        matches!(self, Status::Starting | Status::Running)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit {
    /// The exit code (1 when killed by a signal, as portable-pty reports it).
    pub code: u32,
    /// The signal that ended it, as `strsignal` names it ("Hangup", "Killed").
    pub signal: Option<String>,
    /// `kill` (or dropping the run) ended it.
    pub killed: bool,
}

impl Exit {
    pub fn success(&self) -> bool {
        self.code == 0 && self.signal.is_none()
    }
}

/// A task run. Dropping it kills the process (group) if it's still running.
pub struct Run {
    pub id: RunId,
    pub name: String,
    /// The command line, as the template has it.
    pub command: String,
    pub cwd: PathBuf,
    shared: Arc<Shared>,
}

struct Shared {
    id: RunId,
    parser: Mutex<vt100::Parser<TitleCallback>>,
    state: Mutex<State>,
    /// The text a mouse drag selected, in the screen's visible-viewport cells. Cleared when the
    /// view moves (new output, a scroll) or a click clears it.
    selection: Mutex<Option<select::Selection>>,
    /// A left drag is held on this screen (`Run::set_dragging`): output then moves only the
    /// selection's anchor, and `drag_lines` counts the lines it scrolled meanwhile.
    dragging: AtomicBool,
    /// The scrolled-up fraction of the top row while scrolled back, as `f32` bits
    /// (`Run::scroll_by_frac`); read as 0 on the live screen.
    scroll_frac: AtomicU32,
    drag_lines: AtomicUsize,
    /// Output arrived since the last `Event::Output`.
    pending: AtomicBool,
    /// The reader is done (end of output) or there's none (failed to start).
    reader_done: AtomicBool,
    /// The reader has a chunk it hasn't parsed yet.
    reader_busy: AtomicBool,
    /// A `force_kill` sent SIGKILL (not the `kill` escalation): for tests.
    force_killed: AtomicBool,
    /// Wakes the notifier task (output, or the reader ending).
    notify: tokio::sync::Notify,
    /// Output a synchronized update holds back (`run/sync.rs`). Locked before the parser.
    hold: Mutex<sync::Hold>,
}

/// What the writer thread is sent.
enum Input {
    /// Keys, a paste: always written.
    Bytes(Vec<u8>),
    /// A mouse report (`motion`: a move or drag, of which only the latest matters): written only
    /// while the program still asks for the mouse, so reports queued behind a slow writer never
    /// reach the shell after the program reset the mode.
    Mouse { bytes: Vec<u8>, motion: bool },
    /// The terminal's answer to a query the program sent (`CSI ? u`, DA1): always written.
    Reply(Vec<u8>),
}

struct State {
    status: Status,
    /// The process (group) id while it can be signalled: set when spawned, until reaped.
    pid: Option<i32>,
    master: Option<Box<dyn MasterPty + Send>>,
    /// To the writer thread (the PTY's input), while the process runs.
    input: Option<std::sync::mpsc::Sender<Input>>,
    /// Input written while starting, sent once the writer thread exists.
    queued: Vec<u8>,
    /// The process group (= the first process's pid), kept after reaping: background processes
    /// it started may still be in it (`Shared::has_leftovers`), and dropping the run kills them.
    group: Option<i32>,
    /// A kill asked for before the process existed: `Some(force)`.
    kill_when_started: Option<bool>,
    killed: bool,
}

/// Locks, ignoring poisoning (a panicking reader leaves the screen usable).
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Run {
    /// Starts `spec` in a `rows` × `cols` PTY, off the UI thread (needs a tokio runtime; without
    /// one the run fails at once). `sink` hears about it from other threads; `scrollback` is the
    /// lines kept above the screen (the `scrollback` setting, read when the run is created).
    pub fn start(
        id: RunId,
        mut spec: Spec,
        rows: u16,
        cols: u16,
        sink: Sink,
        scrollback: impl Into<Scrollback>,
        options: StartOptions,
    ) -> Run {
        // A run that can reach its app (it has the IPC variable) says which terminal it is.
        let names = options.env;
        if spec.env.iter().any(|(k, _)| k == names.ipc) {
            spec.env.retain(|(k, _)| k != names.terminal);
            spec.env.push((names.terminal.into(), id.0.to_string()));
        }
        let scrollback = scrollback.into();
        let (rows, cols) = (rows.max(1), cols.max(1));
        let callbacks = TitleCallback::new(id, sink.clone(), spec.name.clone(), options.command_ring);
        let shared = Arc::new(Shared {
            id,
            parser: Mutex::new({
                let mut parser =
                    vt100::Parser::new_with_callbacks(nonzero(rows), nonzero(cols), scrollback.lines, callbacks);
                if scrollback.compress {
                    parser.screen_mut().set_scrollback_compression(true);
                }
                parser
            }),
            selection: Mutex::new(None),
            dragging: AtomicBool::new(false),
            scroll_frac: AtomicU32::new(0),
            drag_lines: AtomicUsize::new(0),
            state: Mutex::new(State {
                status: Status::Starting,
                pid: None,
                group: None,
                master: None,
                input: None,
                queued: Vec::new(),
                kill_when_started: None,
                killed: false,
            }),
            pending: AtomicBool::new(false),
            reader_done: AtomicBool::new(false),
            reader_busy: AtomicBool::new(false),
            force_killed: AtomicBool::new(false),
            notify: tokio::sync::Notify::new(),
            hold: Mutex::new(sync::Hold::default()),
        });
        let run = Run {
            id,
            name: spec.name.clone(),
            command: spec.command.clone(),
            cwd: spec.cwd.clone(),
            shared: shared.clone(),
        };
        match tokio::runtime::Handle::try_current() {
            Ok(rt) => {
                rt.spawn(notifier(shared.clone(), sink.clone()));
                rt.spawn_blocking(move || spawn(shared, spec, sink, names));
            }
            Err(_) => shared.fail("no runtime to run tasks".into(), &sink),
        }
        run
    }

    /// The kitty keyboard protocol flags the program set on the screen it is on (0: legacy keys;
    /// `keys::KITTY_*` name the bits).
    pub fn kitty_flags(&self) -> u8 {
        let parser = self.screen();
        parser.callbacks().kitty_flags(parser.screen().alternate_screen())
    }

    /// The mouse pointer shape the program asked for (OSC 22) on the screen it is on, one of
    /// `jtui::terminal::POINTER_NAMES`; `None` leaves the app's own.
    pub fn pointer(&self) -> Option<&'static str> {
        let parser = self.screen();
        parser.callbacks().pointer.current(parser.screen().alternate_screen())
    }

    /// Whether the wheel sends cursor keys (`mouse::alternate_scroll`): the program is on the
    /// alternate screen without mouse reporting, and hasn't turned alternate scroll off (1007).
    /// Returns the screen's application-cursor mode for the keys' encoding.
    pub fn alternate_scroll(&self) -> Option<bool> {
        let parser = self.screen();
        let s = parser.screen();
        (parser.callbacks().alternate_scroll
            && s.alternate_screen()
            && s.mouse_protocol_mode() == vt100::MouseProtocolMode::None
            && s.scrollback() == 0)
            .then(|| s.application_cursor())
    }

    /// The host says whether this terminal has the focus (the active tab of the active group in
    /// a focused window): on a change, a program that turned focus reporting on (1004) is sent
    /// `CSI I` (gained) or `CSI O` (lost). Calling it again with the same state sends nothing.
    pub fn set_focused(&self, focused: bool) {
        let report = {
            let mut parser = self.screen();
            let cb = parser.callbacks_mut();
            if cb.focused == focused {
                return;
            }
            cb.focused = focused;
            cb.focus_reporting
        };
        if report {
            self.write(if focused { b"\x1b[I" } else { b"\x1b[O" });
        }
    }

    pub fn status(&self) -> Status {
        lock(&self.shared.state).status.clone()
    }

    /// The process (group) id while it runs (also between its exit and its reaping).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn pid(&self) -> Option<u32> {
        lock(&self.shared.state).pid.map(|p| p as u32)
    }

    /// The terminal: `screen()` for drawing (`ui::task`), `screen().contents()`, scrollback via
    /// `screen_mut().set_scrollback(n)`. Held briefly: the reader waits on it.
    pub fn screen(&self) -> MutexGuard<'_, vt100::Parser<TitleCallback>> {
        lock(&self.shared.parser)
    }

    /// The URI of the OSC 8 hyperlink at viewport cell (`row`, `col`) (as `select::screen_cell`
    /// gives), if one is there and still shows its text (`links`).
    pub fn link_at(&self, cell: (u16, u16)) -> Option<String> {
        let parser = self.screen();
        parser.callbacks().links.at(parser.screen(), cell).map(str::to_string)
    }

    /// The remembered commands (a shell with the integration), oldest first.
    pub fn commands(&self) -> Vec<CommandRecord> {
        self.screen().callbacks().commands().iter().cloned().collect()
    }

    /// Command `id`'s output read back from the screen and scrollback, at most the last
    /// `max_lines` lines; `None` for an id that's gone from the ring. A command still running
    /// returns what's on screen so far (up to the cursor).
    pub fn command_output(&self, id: u64, max_lines: usize) -> Option<CommandOutput> {
        command_text(&mut self.screen(), id, max_lines)
    }

    /// Scrolls the view so command `id`'s first row is at the top (or as near as the live screen
    /// allows). False, the view untouched, when the command is gone from the ring or its first
    /// row has left the scrollback.
    pub fn scroll_to_command(&self, id: u64) -> bool {
        let moved = scroll_to_start(&mut self.screen(), id);
        if moved {
            self.clear_scroll_frac();
        }
        moved
    }

    /// Resizes the screen and the PTY (the process gets SIGWINCH). Zero is taken as one. A size
    /// change reflows the rows, so it clears the mouse selection.
    pub fn resize(&self, rows: u16, cols: u16) {
        let (rows, cols) = (rows.max(1), cols.max(1));
        let state = lock(&self.shared.state);
        let mut parser = lock(&self.shared.parser);
        let (nz_rows, nz_cols) = (nonzero(rows), nonzero(cols));
        if parser.screen().size() == (nz_rows, nz_cols) {
            return;
        }
        parser.screen_mut().set_size(nz_rows, nz_cols);
        if let Some(master) = &state.master
            && let Err(e) = master.resize(pty_size(rows, cols))
        {
            tracing::debug!(run = self.id.0, "resize: {e}");
        }
        self.clear_selection();
    }

    /// Sends `bytes` to the process's terminal input (keys, a paste); while it's starting they're
    /// queued and sent once it runs (dropped if it fails to start). False once it ended.
    pub fn write(&self, bytes: &[u8]) -> bool {
        let mut state = lock(&self.shared.state);
        match (&state.status, &state.input) {
            (Status::Running, Some(input)) => input.send(Input::Bytes(bytes.to_vec())).is_ok(),
            (Status::Starting, _) => {
                state.queued.extend_from_slice(bytes);
                true
            }
            _ => false,
        }
    }

    /// Sends a mouse report (`tasks::mouse::encode`) to the process. Unlike `write` it is dropped
    /// when the program no longer asks for the mouse by the time it would be written, and while
    /// the writer is behind a `motion` report is replaced by a newer one. Nothing while starting.
    pub fn write_mouse(&self, bytes: Vec<u8>, motion: bool) -> bool {
        let state = lock(&self.shared.state);
        match (&state.status, &state.input) {
            (Status::Running, Some(input)) => input.send(Input::Mouse { bytes, motion }).is_ok(),
            _ => false,
        }
    }

    /// Scrolls the view through the scrollback by `lines` (negative: up, to older output),
    /// clamped; 0 rows back is the live screen. The selection stays on its text (its cells are
    /// scroll-independent).
    pub fn scroll(&self, lines: isize) {
        self.clear_scroll_frac();
        let mut parser = self.screen();
        let back = parser.screen().scrollback();
        parser.screen_mut().set_scrollback(back.saturating_add_signed(-lines));
    }

    /// Drops the sub-row offset: every whole-row move of the view (`scroll`, `scroll_to`,
    /// `set_scrollback_from_top`, a command or search reveal) lands row-aligned.
    pub(crate) fn clear_scroll_frac(&self) {
        self.shared.scroll_frac.store(0, Ordering::Relaxed);
    }

    /// How far the scrollback's first row is scrolled up, as a fraction of a row in `[0, 1)` (a
    /// pixel frontend's wheel, `scroll_by_frac`); 0 on the live screen. The frontend draws the
    /// rows that far up, one more at the bottom (`term_rows`).
    pub fn scroll_frac(&self) -> f32 {
        let back = self.screen().screen().scrollback();
        if back == 0 {
            return 0.0;
        }
        f32::from_bits(self.shared.scroll_frac.load(Ordering::Relaxed))
    }

    /// Scrolls the view by `rows`, fractional (negative: up, to older output), through the
    /// scrollback's whole rows plus [`Self::scroll_frac`]; clamped, with no offset on the live
    /// screen or at the oldest row. Scrolling back from the live screen starts at the bottom
    /// row's edge: the first older row appears at the top, partly. Output arriving while
    /// scrolled back moves the rows, not the fraction.
    pub fn scroll_by_frac(&self, rows: f32) {
        let mut parser = self.screen();
        let back = parser.screen().scrollback();
        let n = parser.screen().scrollback_len();
        let frac = if back == 0 {
            0.0
        } else {
            f32::from_bits(self.shared.scroll_frac.load(Ordering::Relaxed))
        };
        // The first row shown counts from the oldest row, so the live screen is `n` and down.
        let (top, frac) = jtui::scrollbar::carry_frac(n.saturating_sub(back), frac, rows, n);
        parser.screen_mut().set_scrollback(n - top);
        self.shared.scroll_frac.store(frac.to_bits(), Ordering::Relaxed);
    }

    /// Terminal: Clear. At a shell's prompt with a prompt mark (`OSC 133;A` from the shell
    /// integration) everything before the last mark goes, scrollback included, and the prompt
    /// (all its lines) is the top of the screen. Without a mark, or while a command runs (between
    /// `133;B` and `133;D`: going back to its prompt would keep all its output), it blanks the
    /// screen (cursor home) and empties the kept lines. Either way the
    /// view is back on the live screen, and only the parser is touched, never the PTY: the program
    /// runs on and its next prompt redraws. The mouse selection is dropped (its rows are gone). On
    /// the alternate screen (a full-screen program) it blanks that screen until the program redraws
    /// and empties only its (empty) scrollback: the main screen's kept lines are back when the
    /// program leaves.
    pub fn clear(&self) {
        {
            let mut parser = self.screen();
            let at_prompt = !parser.callbacks().running;
            if !(at_prompt && parser.screen_mut().clear_before_prompt()) {
                parser.process(b"\x1b[2J\x1b[H");
                parser.screen_mut().clear_scrollback();
            }
            parser.screen_mut().set_scrollback(0);
        }
        self.clear_selection();
    }

    /// Scrolls to the oldest output kept (`top`) or back to the live screen. The selection stays
    /// on its text.
    pub fn scroll_to(&self, top: bool) {
        self.clear_scroll_frac();
        self.screen()
            .screen_mut()
            .set_scrollback(if top { usize::MAX } else { 0 });
    }

    /// The scroll bar's extent: `(back, max, rows)` — the current offset (0 = the live screen),
    /// the kept lines, and the screen's rows.
    pub fn scrollbar_extent(&self) -> (usize, usize, usize) {
        let mut parser = self.screen();
        let screen = parser.screen_mut();
        (
            screen.scrollback(),
            screen.scrollback_len(),
            screen.size().0.get() as usize,
        )
    }

    /// Puts the scrollback `top` rows from the oldest output (the `Scroll::rows` space; `max` is
    /// the live screen). Keeps the selection, as `scroll` / `scroll_to` do.
    pub fn set_scrollback_from_top(&self, top: usize) {
        self.clear_scroll_frac();
        let mut parser = self.screen();
        let screen = parser.screen_mut();
        screen.set_scrollback(usize::MAX);
        let max = screen.scrollback();
        screen.set_scrollback(max.saturating_sub(top));
    }

    /// The scroll bar (`TerminalScroll`): the scrollback as a [`Scrollable`] whose `Scroll` is in
    /// rows. `set_top` is `top` rows from the oldest output, so the live screen is `top == max`
    /// (thumb at the bottom) and the oldest output `top == 0` (thumb at the top).
    pub fn scrollable(&self) -> TerminalScroll<'_> {
        TerminalScroll { run: self }
    }

    /// The mouse selection on the screen, if any.
    pub fn selection(&self) -> Option<select::Selection> {
        *lock(&self.shared.selection)
    }

    /// Sets the mouse selection to the `anchor`–`head` cells (`select::Cell`, scroll-independent).
    pub fn set_selection(&self, selection: select::Selection) {
        *lock(&self.shared.selection) = Some(selection);
    }

    /// Marks a left drag as held (or released). While held, output keeps the selection's anchor
    /// on its text and leaves the head on its screen cell; starting one forgets `take_drag_lines`.
    pub fn set_dragging(&self, on: bool) {
        if on {
            self.shared.drag_lines.store(0, Ordering::Release);
        }
        self.shared.dragging.store(on, Ordering::Release);
    }

    /// The lines output scrolled into the scrollback since the last call (or since the drag
    /// began), for the app's copy of the drag's anchor.
    pub fn take_drag_lines(&self) -> usize {
        self.shared.drag_lines.swap(0, Ordering::AcqRel)
    }

    /// Drops the mouse selection (a click, a resize, Clear, or output that changed its text).
    pub fn clear_selection(&self) {
        *lock(&self.shared.selection) = None;
    }

    /// The selection's text (`select::copy_text`: `contents_between`, trailing spaces trimmed),
    /// `None` without a selection.
    pub fn copy_selection(&self) -> Option<String> {
        let selection = self.selection()?;
        let mut parser = self.screen();
        Some(select::copy_text(parser.screen_mut(), &selection))
    }

    /// Writes `text` on a line of its own below the output (attributes reset): the exit note.
    pub fn append_line(&self, text: &str) {
        let mut parser = self.screen();
        let at_line_start = parser.screen().cursor_position().1 == 0;
        let mut bytes = Vec::with_capacity(text.len() + 8);
        if !at_line_start {
            bytes.extend_from_slice(b"\r\n");
        }
        bytes.extend_from_slice(b"\x1b[0m");
        bytes.extend_from_slice(text.as_bytes());
        parser.process(&bytes);
    }

    /// SIGHUP to the process group (what closing a terminal sends), SIGKILL to the group after
    /// `KILL_GRACE` if it's still running, or if it ended but processes it started still hold the
    /// terminal. Once it ended: SIGKILL to such leftovers, else nothing.
    pub fn kill(&self) {
        self.shared.kill(false);
    }

    /// SIGKILL to the process group now.
    pub fn force_kill(&self) {
        self.shared.kill(true);
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.shared.kill(false);
    }
}

/// A run's scroll bar (`Run::scrollable`): the scrollback as a [`Scrollable`]. Its `Scroll` is in
/// rows — `Scroll::rows(max + rows, rows, max - back)` — so the live screen is `top == max` (thumb
/// at the bottom), the oldest output `top == 0` (thumb at the top), and the last page stays full
/// as a terminal view is always `rows` tall. `set_top` moves the scrollback there, keeping the
/// selection on its text. A `Scrollable` on a borrow, not on `Run`, so its `scroll()` doesn't
/// clash with `Run::scroll(&self, isize)`.
pub struct TerminalScroll<'a> {
    pub run: &'a Run,
}

impl Scrollable for TerminalScroll<'_> {
    fn scroll(&self) -> Scroll {
        let (back, max, rows) = self.run.scrollbar_extent();
        Scroll::rows(max + rows, rows, max - back)
    }

    fn set_top(&mut self, top: usize) {
        self.run.set_scrollback_from_top(top);
    }

    fn frac(&self) -> f32 {
        self.run.scroll_frac()
    }

    /// A pixel bar's drag: the whole rows through the scrollback, the rest as `scroll_frac`
    /// (none on the live screen).
    fn set_top_f(&mut self, top: f32) {
        let top = top.max(0.0);
        self.run.set_scrollback_from_top(top.floor() as usize);
        let frac = if self.run.scrollbar_extent().0 == 0 {
            0.0
        } else {
            (top - top.floor()).min(0.999)
        };
        self.run.shared.scroll_frac.store(frac.to_bits(), Ordering::Relaxed);
    }
}

/// Test hooks (always compiled, `cfg(test)` doesn't cross crates) for how a run was killed, and for
/// the lock order: the spawn holds the state lock while it takes the screen's, so
/// a caller that took the screen first and then waited for the state would deadlock with it.
impl Run {
    /// Holds the state lock until the guard is dropped.
    #[doc(hidden)]
    pub fn test_hold_state(&self) -> impl Drop + '_ {
        lock(&self.shared.state)
    }

    /// Whether `force_kill` sent the running process SIGKILL (the `kill` escalation doesn't count).
    #[doc(hidden)]
    pub fn test_force_killed(&self) -> bool {
        self.shared.force_killed.load(Ordering::Acquire)
    }

    /// Whether the screen's lock is free right now (nothing holds it).
    #[doc(hidden)]
    pub fn test_screen_free(&self) -> bool {
        self.shared.parser.try_lock().is_ok()
    }
}

impl Shared {
    fn kill(self: &Arc<Self>, force: bool) {
        let mut state = lock(&self.state);
        match state.status {
            Status::Starting => state.kill_when_started = Some(force || state.kill_when_started == Some(true)),
            Status::Running => {
                let Some(pid) = state.pid else { return };
                state.killed = true;
                signal_group(pid, force);
                if force {
                    self.force_killed.store(true, Ordering::Release);
                }
                // Out of threads (a panic here would abort a drop during unwinding): no grace.
                if !force && let Err(e) = escalate_later(self.clone()) {
                    tracing::warn!(run = self.id.0, "task kill thread: {e}; killing now");
                    signal_group(pid, true);
                }
            }
            // Leftovers in its group.
            Status::Exited(_) => {
                if let Some(group) = state.group
                    && self.has_leftovers(group)
                {
                    signal_group(group, true);
                }
            }
            Status::Failed(_) => {}
        }
    }

    /// `kill`'s escalation, `KILL_GRACE` after its SIGHUP: SIGKILL to the group if the leader is
    /// still running, or if it died but processes it started ignored the SIGHUP.
    fn escalate(&self) {
        let state = lock(&self.state);
        match (&state.status, state.pid, state.group) {
            (Status::Running, Some(pid), _) => signal_group(pid, true),
            (Status::Exited(_), _, Some(group)) if self.has_leftovers(group) => signal_group(group, true),
            _ => {}
        }
    }

    /// Processes the ended leader started are still in its group `group`. On Linux they hold the
    /// PTY open, so the reader hasn't seen its end. macOS revokes the terminal when the session
    /// leader exits (the reader ends at once), so there they're looked for: members of the group
    /// in the session the leader made (its id = the group's), which a reused pid can't be unless
    /// it wrapped around and leads a session of its own.
    fn has_leftovers(&self, group: i32) -> bool {
        !self.reader_done.load(Ordering::Acquire) || (cfg!(target_os = "macos") && session_members(group))
    }

    fn fail(&self, message: String, sink: &Sink) {
        tracing::warn!(run = self.id.0, "task failed to start: {message}");
        {
            let mut state = lock(&self.state);
            state.status = Status::Failed(message);
            state.queued = Vec::new();
        }
        self.reader_done.store(true, Ordering::Release);
        self.notify.notify_one();
        sink(Event::Ended(self.id));
    }
}

/// SIGKILL, or SIGHUP + SIGCONT (so a stopped process sees it), to the group `pid` leads.
fn signal_group(pid: i32, force: bool) {
    // SAFETY: plain kill(2) calls on a process group we created and haven't reaped the leader of.
    unsafe {
        if force {
            libc::kill(-pid, libc::SIGKILL);
        } else {
            libc::kill(-pid, libc::SIGHUP);
            libc::kill(-pid, libc::SIGCONT);
        }
    }
}

/// Some process is in the group `group` and the session of the same id.
#[cfg(target_os = "macos")]
fn session_members(group: i32) -> bool {
    // <libproc.h>'s PROC_PGRP_ONLY: the pids in one process group.
    const PROC_PGRP_ONLY: u32 = 2;
    let mut pids = [0 as libc::pid_t; 64];
    let size = std::mem::size_of_val(&pids) as libc::c_int;
    // SAFETY: the buffer and its size in bytes match; getsid only reads.
    unsafe {
        let bytes = libc::proc_listpids(PROC_PGRP_ONLY, group as u32, pids.as_mut_ptr().cast(), size);
        let n = (bytes.max(0) as usize / std::mem::size_of::<libc::pid_t>()).min(pids.len());
        pids[..n].iter().any(|&pid| pid > 0 && libc::getsid(pid) == group)
    }
}

#[cfg(not(target_os = "macos"))]
fn session_members(_group: i32) -> bool {
    false
}

/// A title for a tab bar, its control characters dropped (as the window title drops them): a
/// program can put ESC or other control bytes into its title, which must not reach the rendered
/// tab bar. `None` when nothing printable is left, so the title falls back to the base one.
fn sanitized(name: &str) -> Option<String> {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    (!name.is_empty()).then_some(name)
}

/// `n` as the non-zero size `vt100` takes (zero is taken as one).
fn nonzero(n: u16) -> std::num::NonZeroU16 {
    std::num::NonZeroU16::new(n).unwrap_or(std::num::NonZeroU16::MIN)
}

fn pty_size(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}

/// Test hook: while set, every run fails at the spawn instead of starting its process.
#[doc(hidden)]
pub static NO_SPAWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Blocking: opens the PTY and spawns the process, then starts the reader and the waiter.
fn spawn(shared: Arc<Shared>, spec: Spec, sink: Sink, env: EnvNames) {
    // Test hook: hold the run `Starting` until the test releases it, so a quit-while-starting
    // test is deterministic instead of racing this off-thread spawn.
    if let Some(gate) = &spec.start_gate {
        gate.wait();
    }
    // Test-only: the fuzzer sets this so no random command, key or click starts a real process.
    if NO_SPAWN.load(std::sync::atomic::Ordering::Relaxed) {
        return shared.fail("spawning is disabled in this test".into(), &sink);
    }
    if !spec.cwd.is_dir() {
        return shared.fail(format!("{}: no such folder", spec.cwd.display()), &sink);
    }
    let (rows, cols) = select::size(lock(&shared.parser).screen());
    // One PTY opened and spawned at a time: macOS's `openpty` isn't thread-safe (its `ptsname`
    // is a static buffer: concurrent starts failed), and portable-pty marks the new fds
    // close-on-exec only after it, so another run's fork in between would inherit this slave.
    static OPENING: Mutex<()> = Mutex::new(());
    let opening = lock(&OPENING);
    let pair = match portable_pty::native_pty_system().openpty(pty_size(rows, cols)) {
        Ok(p) => p,
        Err(e) => return shared.fail(format!("can't open a terminal: {e}"), &sink),
    };
    let reader = match pair.master.try_clone_reader() {
        Ok(r) => r,
        Err(e) => return shared.fail(format!("can't read the terminal: {e}"), &sink),
    };
    let writer = match pair.master.take_writer() {
        Ok(w) => w,
        Err(e) => return shared.fail(format!("can't write to the terminal: {e}"), &sink),
    };
    let t = Instant::now();
    let (pid, reap) = match start_process(&pair, &spec, env) {
        Ok(started) => started,
        Err(e) => return shared.fail(format!("can't run {}: {e}", spec.argv[0].to_string_lossy()), &sink),
    };
    // Our copy of the slave side must go, or the reader never sees the end of output.
    drop(pair.slave);
    drop(opening);
    tracing::info!(run = shared.id.0, pid, task = %spec.name, cwd = %spec.cwd.display(), elapsed_ms = t.elapsed().as_millis() as u64, "task started");
    let kill = {
        let mut state = lock(&shared.state);
        state.status = Status::Running;
        state.pid = Some(pid);
        state.group = Some(pid);
        // Resized while starting.
        let size = select::size(lock(&shared.parser).screen());
        if size != (rows, cols) {
            let _ = pair.master.resize(pty_size(size.0, size.1));
        }
        state.master = Some(pair.master);
        let (input, keys) = std::sync::mpsc::channel();
        let queued = std::mem::take(&mut state.queued);
        if !queued.is_empty() {
            let _ = input.send(Input::Bytes(queued));
        }
        let weak = Arc::downgrade(&shared);
        let spawned = std::thread::Builder::new()
            .name(format!("task-{}-in", shared.id.0))
            .spawn(move || write_input(writer, keys, weak));
        match spawned {
            Ok(_) => state.input = Some(input),
            Err(e) => tracing::error!("task writer thread: {e}"),
        }
        state.kill_when_started.take()
    };
    sink(Event::Started(shared.id));
    if let Some(force) = kill {
        shared.kill(force);
    }
    let reader_shared = shared.clone();
    let spawned = std::thread::Builder::new()
        .name(format!("task-{}-out", shared.id.0))
        .spawn(move || read_output(reader_shared, reader));
    if let Err(e) = spawned {
        tracing::error!("task reader thread: {e}");
        shared.reader_done.store(true, Ordering::Release);
        shared.notify.notify_one();
    }
    let waiter_shared = shared.clone();
    let spawned = std::thread::Builder::new()
        .name(format!("task-{}-wait", shared.id.0))
        .spawn(move || wait_exit(waiter_shared, reap, pid, sink));
    if let Err(e) = spawned {
        // Can't wait for it: kill it rather than leave it unreaped and unkillable.
        tracing::error!("task waiter thread: {e}");
        signal_group(pid, true);
    }
}

/// The queue of [`Shared::escalate`]s that `kill` schedules, served by one thread (`task-kill`)
/// started on first use rather than one sleeping thread per kill: closing many shells at once
/// would otherwise hold a thread each for `KILL_GRACE`, which can pass a container's task limit.
static ESCALATIONS: Mutex<Option<std::sync::mpsc::Sender<Escalation>>> = Mutex::new(None);

/// When to escalate, and the run.
type Escalation = (Instant, Arc<Shared>);

/// Schedules `shared.escalate()` for `KILL_GRACE` from now. Err when the thread can't be started.
fn escalate_later(shared: Arc<Shared>) -> std::io::Result<()> {
    let mut sender = lock(&ESCALATIONS);
    if sender.is_none() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("task-kill".into())
            .spawn(move || escalations(rx))?;
        *sender = Some(tx);
    }
    let tx = sender.as_ref().expect("set above");
    tx.send((Instant::now() + KILL_GRACE, shared)).map_err(|_| {
        // The thread is gone (it never returns while the sender lives): start a new one next time.
        *sender = None;
        std::io::Error::other("task-kill thread ended")
    })
}

/// The `task-kill` thread: every deadline is `KILL_GRACE` after its send, so the queue is in
/// deadline order and a FIFO serves it.
fn escalations(rx: std::sync::mpsc::Receiver<Escalation>) {
    use std::sync::mpsc::RecvTimeoutError;
    let mut due: VecDeque<Escalation> = VecDeque::new();
    loop {
        let next = match due.front() {
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some((at, _)) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
        };
        match next {
            Ok(item) => due.push_back(item),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let now = Instant::now();
        while let Some((at, _)) = due.front()
            && *at <= now
        {
            let (_, shared) = due.pop_front().expect("front is some");
            shared.escalate();
        }
    }
}

/// Reaps a started process (blocking), with its status as portable-pty reports one.
type Reap = Box<dyn FnOnce() -> std::io::Result<portable_pty::ExitStatus> + Send>;

/// Blocking: starts `spec`'s process on the PTY's slave side, a session leader with the PTY as
/// its controlling terminal. On Linux with glibc through `posix_spawn` ([`posix_spawn`]: no fork
/// of this process), elsewhere through portable-pty (a fork).
fn start_process(pair: &portable_pty::PtyPair, spec: &Spec, env: EnvNames) -> Result<(i32, Reap), String> {
    // A run gets the IPC variable only from its spec (the app's own socket). Never inherit one
    // leaked from a parent process: an app started inside another's shell would otherwise hand
    // its own tasks the outer app's socket.
    let inherited = |k: &std::ffi::OsStr| k != env.ipc && k != env.terminal;
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    if let Some(tty) = pair.master.tty_name() {
        let mut vars: Vec<(std::ffi::OsString, std::ffi::OsString)> =
            std::env::vars_os().filter(|(k, _)| inherited(k)).collect();
        for (k, v) in &spec.env {
            vars.retain(|(old, _)| old != k.as_str());
            vars.push((k.into(), v.into()));
        }
        // portable-pty sets SHELL when it isn't inherited (from the user's passwd entry).
        if !vars.iter().any(|(k, _)| k == "SHELL") {
            vars.push(("SHELL".into(), CommandBuilder::new_default_prog().get_shell().into()));
        }
        let pid = posix_spawn::spawn(&spec.argv, &spec.cwd, &vars, &tty).map_err(|e| e.to_string())?;
        return Ok((pid, Box::new(move || posix_spawn::reap(pid))));
    }
    let mut cmd = CommandBuilder::from_argv(spec.argv.clone());
    cmd.cwd(&spec.cwd);
    for (k, _) in std::env::vars_os().filter(|(k, _)| !inherited(k)) {
        cmd.env_remove(k);
    }
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }
    let mut child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
    let pid = child.process_id().ok_or("no process id")? as i32;
    Ok((pid, Box::new(move || child.wait())))
}

/// Feeds `bytes` to the parser and keeps the mouse selection on its text (`select::follow`).
/// Locks the parser, then the selection (as `resize` does), so a click can't be overwritten.
/// Returns the answers the program's queries got (empty mostly): the caller sends them.
fn process_chunk(shared: &Shared, bytes: &[u8]) -> Vec<u8> {
    let mut parser = lock(&shared.parser);
    let mut selection = lock(&shared.selection);
    let Some(current) = *selection else {
        feed(&mut parser, bytes);
        return parser.callbacks_mut().take_replies();
    };
    let before = select::snapshot(parser.screen_mut(), &current);
    feed(&mut parser, bytes);
    let dragging = shared.dragging.load(Ordering::Acquire);
    let scrolled = parser.screen().scrolled_lines().saturating_sub(before.scrolled());
    if dragging {
        shared
            .drag_lines
            .fetch_add(usize::try_from(scrolled).unwrap_or(usize::MAX / 2), Ordering::AcqRel);
    }
    *selection = select::follow(parser.screen_mut(), current, &before, dragging);
    parser.callbacks_mut().take_replies()
}

/// `parser.process(bytes)`, except that an `ESC c` (RIS, which vt100 handles without a callback)
/// also clears the kitty flag stacks: the bytes are fed in parts, split after each one. With none
/// in them (nearly always) it is one `process` call after a scan for `ESC`.
fn feed(parser: &mut vt100::Parser<TitleCallback>, bytes: &[u8]) {
    let mut start = 0;
    let mut pos = 0;
    if parser.callbacks().esc_pending && bytes.first() == Some(&b'c') {
        parser.process(&bytes[..1]);
        parser.callbacks_mut().reset_modes();
        parser.callbacks_mut().links.clear();
        start = 1;
        pos = 1;
    }
    while let Some(off) = bytes[pos..].iter().position(|&b| b == 0x1b) {
        let at = pos + off;
        if bytes.get(at + 1) == Some(&b'c') {
            parser.process(&bytes[start..at + 2]);
            parser.callbacks_mut().reset_modes();
            parser.callbacks_mut().links.clear();
            start = at + 2;
            pos = start;
        } else {
            pos = at + 1;
        }
    }
    parser.process(&bytes[start..]);
    parser.callbacks_mut().esc_pending = bytes.last() == Some(&0x1b);
}

/// Hands `reply` (a terminal answer) to the process: queued while it starts, dropped once it
/// ended.
fn deliver_reply(state: &mut State, reply: Vec<u8>) {
    match (&state.status, &state.input) {
        (Status::Running, Some(input)) => {
            let _ = input.send(Input::Reply(reply));
        }
        (Status::Starting, _) => state.queued.extend_from_slice(&reply),
        _ => {}
    }
}

/// Parses `bytes` of output (`process_chunk`) and sends the program the answers its queries got.
fn parse_output(shared: &Shared, bytes: &[u8]) {
    let reply = process_chunk(shared, bytes);
    if !reply.is_empty() {
        deliver_reply(&mut lock(&shared.state), reply);
    }
}

/// Lets an open synchronized update's held output through to the screen (the output ended, or
/// the process did): `Exited` means the screen holds all the output.
fn release_hold(shared: &Shared) {
    let mut parsed = false;
    lock(&shared.hold).release(&mut |part| {
        parse_output(shared, part);
        parsed = true;
    });
    if parsed && !shared.pending.swap(true, Ordering::AcqRel) {
        shared.notify.notify_one();
    }
}

/// Reader thread: PTY output into the screen (through `Shared::hold`) until the end of output.
fn read_output(shared: Arc<Shared>, mut reader: Box<dyn Read + Send>) {
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                shared.reader_busy.store(true, Ordering::Release);
                let mut parsed = false;
                lock(&shared.hold).push(&buf[..n], Instant::now(), &mut |part| {
                    parse_output(&shared, part);
                    parsed = true;
                });
                shared.reader_busy.store(false, Ordering::Release);
                // Woken for held output too: the notifier times the update out.
                if !parsed || !shared.pending.swap(true, Ordering::AcqRel) {
                    shared.notify.notify_one();
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            // EIO: every slave fd closed (Linux).
            Err(_) => break,
        }
    }
    release_hold(&shared);
    lock(&shared.parser).callbacks_mut().reset_modes();
    shared.reader_done.store(true, Ordering::Release);
    shared.notify.notify_one();
}

/// Writer thread: input into the PTY until the run is dropped (or the terminal is gone). Whatever
/// is queued is taken at once: a mouse move followed by a newer one is dropped, and mouse reports
/// are written only while the screen's mouse mode is on (checked here, at write time).
fn write_input(
    mut writer: Box<dyn Write + Send>,
    input: std::sync::mpsc::Receiver<Input>,
    shared: std::sync::Weak<Shared>,
) {
    let mouse_on = || {
        shared
            .upgrade()
            .is_some_and(|s| lock(&s.parser).screen().mouse_protocol_mode() != vt100::MouseProtocolMode::None)
    };
    while let Ok(first) = input.recv() {
        let mut batch = vec![first];
        batch.extend(input.try_iter());
        let out = merge(batch, mouse_on);
        if !out.is_empty() && writer.write_all(&out).and_then(|()| writer.flush()).is_err() {
            return;
        }
    }
}

/// The bytes for `batch`: a mouse move directly followed by a newer one is dropped, and mouse
/// reports all go when `mouse_on` (asked once, lazily) says the program no longer wants them.
fn merge(batch: Vec<Input>, mouse_on: impl FnOnce() -> bool) -> Vec<u8> {
    let mut mouse_on = Some(mouse_on);
    let mut on = true;
    let mut out: Vec<u8> = Vec::new();
    let mut last_motion: Option<usize> = None;
    for item in batch {
        match item {
            Input::Bytes(bytes) | Input::Reply(bytes) => {
                out.extend_from_slice(&bytes);
                last_motion = None;
            }
            Input::Mouse { bytes, motion } => {
                if let Some(f) = mouse_on.take() {
                    on = f();
                }
                if !on {
                    continue;
                }
                if motion {
                    if let Some(at) = last_motion {
                        out.truncate(at);
                    }
                    last_motion = Some(out.len());
                } else {
                    last_motion = None;
                }
                out.extend_from_slice(&bytes);
            }
        }
    }
    out
}

/// Waiter thread: blocks until the process exits, lets the reader finish, reaps it.
fn wait_exit(shared: Arc<Shared>, reap: Reap, pid: i32, sink: Sink) {
    wait_without_reaping(pid);
    let exited = Instant::now();
    while !shared.reader_done.load(Ordering::Acquire) {
        let waited = exited.elapsed();
        if waited >= OUTPUT_MAX
            || (waited >= OUTPUT_GRACE && !shared.reader_busy.load(Ordering::Acquire) && !output_unread(&shared))
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    // A background process can hold the PTY open past an update the program never ended.
    release_hold(&shared);
    {
        let mut state = lock(&shared.state);
        let status = reap();
        state.pid = None;
        state.input = None;
        state.status = match status {
            Ok(s) => Status::Exited(Exit {
                code: s.exit_code(),
                signal: s.signal().map(str::to_string),
                killed: state.killed,
            }),
            Err(e) => Status::Exited(Exit {
                code: 1,
                signal: Some(format!("wait failed: {e}")),
                killed: state.killed,
            }),
        };
        tracing::info!(run = shared.id.0, status = ?state.status, "task ended");
        // The PTY stays open while background processes it started hold it; the reader ends
        // when they do.
    }
    sink(Event::Ended(shared.id));
}

/// The PTY holds output the reader hasn't taken yet.
fn output_unread(shared: &Shared) -> bool {
    let state = lock(&shared.state);
    let Some(fd) = state.master.as_ref().and_then(|m| m.as_raw_fd()) else {
        return false;
    };
    let mut n: libc::c_int = 0;
    // SAFETY: FIONREAD writes the count of readable bytes into `n`; the fd stays open while
    // `state` (which owns the master) is locked.
    let r = unsafe { libc::ioctl(fd, libc::FIONREAD, &mut n) };
    r == 0 && n > 0
}

/// Blocks until `pid` has exited, leaving it a zombie (its pid can't be reused until reaped).
fn wait_without_reaping(pid: i32) {
    loop {
        // SAFETY: waitid fills `info`; WNOWAIT leaves the child for `Reap` to reap.
        let r = unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            libc::waitid(libc::P_PID, pid as libc::id_t, &mut info, libc::WEXITED | libc::WNOWAIT)
        };
        if r == 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            return;
        }
    }
}

/// Notifier task: output → at most one `Event::Output` per `FRAME`; ends with the reader. While
/// a synchronized update holds output back it also wakes at the update's deadline and lets the
/// output through (`sync::Hold::expire`; a parse here, on a runtime worker, of at most `sync::MAX`).
async fn notifier(shared: Arc<Shared>, sink: Sink) {
    loop {
        let deadline = lock(&shared.hold).deadline();
        if let Some(at) = deadline {
            tokio::select! {
                () = shared.notify.notified() => {}
                () = tokio::time::sleep_until(at.into()) => {
                    lock(&shared.hold).expire(Instant::now(), &mut |part| {
                        parse_output(&shared, part);
                        shared.pending.store(true, Ordering::Release);
                    });
                }
            }
        } else {
            shared.notify.notified().await;
        }
        if shared.pending.swap(false, Ordering::AcqRel) {
            sink(Event::Output(shared.id));
        }
        if shared.reader_done.load(Ordering::Acquire) {
            return;
        }
        tokio::time::sleep(FRAME).await;
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod posix_spawn;
mod sync;

#[cfg(test)]
mod real_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// The ring size the tests' parsers use.
    const RING: usize = 50;

    /// A parser whose `TitleCallback` reports into a vector, for `zsh` as the shell's name.
    fn title_parser(base: &str) -> (vt100::Parser<TitleCallback>, Arc<Mutex<Vec<Event>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink: Sink = {
            let events = events.clone();
            Arc::new(move |ev| lock(&events).push(ev))
        };
        let parser = vt100::Parser::new_with_callbacks(
            nonzero(24),
            nonzero(80),
            0,
            TitleCallback::new(RunId(7), sink, base.into(), 50),
        );
        (parser, events)
    }

    /// The vt100 fork's calls are reachable through a run's parser: a prompt mark, then
    /// `clear_before_prompt` keeps the marked row on; with no mark nothing changes.
    #[test]
    fn the_fork_clears_before_the_last_prompt_mark() {
        let (mut parser, _) = title_parser("t");
        assert!(!parser.screen_mut().clear_before_prompt());
        parser.process(b"old\r\n");
        parser.screen_mut().mark_prompt();
        parser.process(b"$ ls\r\nout");
        assert!(parser.screen_mut().clear_before_prompt());
        assert_eq!(parser.screen().contents(), "$ ls\nout");
    }

    /// `133;A` marks the cursor's row and nothing else: no event, no title or state change.
    #[test]
    fn prompt_start_marks_the_row_and_reports_nothing() {
        let (mut parser, events) = title_parser("zsh");
        parser.process(b"old\r\n\x1b]133;A\x07$ ");
        assert!(lock(&events).is_empty(), "no tab change");
        parser.process(b"ls\r\nout");
        assert!(parser.screen_mut().clear_before_prompt(), "the row was marked");
        assert_eq!(parser.screen().contents(), "$ ls\nout");
    }

    /// A title for the tab bar drops control characters (ESC, tabs, newlines, DEL) and is `None`
    /// when nothing printable is left, so the title falls back to the shell's name.
    #[test]
    fn titles_drop_control_characters() {
        assert_eq!(sanitized("sh").as_deref(), Some("sh"));
        assert_eq!(sanitized("my shell (2)").as_deref(), Some("my shell (2)"));
        assert_eq!(sanitized("evil\x1b]2;x\x07").as_deref(), Some("evil]2;x"));
        assert_eq!(
            sanitized("a\tb\nc").as_deref(),
            Some("abc"),
            "whitespace controls dropped too"
        );
        assert_eq!(sanitized("\x1b\x07").as_deref(), None, "nothing printable left");
        assert_eq!(sanitized("").as_deref(), None);
    }

    /// The OSC codes a shell integration and its programs send: `133;B` starts a command (the
    /// snippet's `OSC 0 <first word>` then names it), `133;D;<code>` returns to the shell's name
    /// (`code` non-zero = `error`), a program's own OSC 0 / 2 title shows while it runs until
    /// `133;D`, and a title with control bytes is sanitized (an empty one falls back to the base).
    #[test]
    fn osc_52_copies_become_clipboard_events_and_reads_are_ignored() {
        let (mut parser, events) = title_parser("zsh");
        let copy = |text: &str| Event::Clipboard {
            id: RunId(7),
            text: text.into(),
        };
        // vim's / tmux's form (`c`, BEL) and the primary selection with ST; both are copies.
        let seq = format!("\x1b]52;c;{}\x07", jtui::clipboard::base64("héllo\nworld".as_bytes()));
        parser.process(seq.as_bytes());
        parser.process(b"\x1b]52;p;Zm9v\x1b\\");
        assert_eq!(*lock(&events), [copy("héllo\nworld"), copy("foo")]);

        // A read, a clear (empty data) and invalid base64 send nothing.
        lock(&events).clear();
        parser.process(b"\x1b]52;c;?\x07\x1b]52;c;\x07\x1b]52;c;Zm9vY\x07");
        assert!(lock(&events).is_empty(), "{:?}", lock(&events));
        assert!(
            parser.callbacks_mut().take_replies().is_empty(),
            "a read is never answered"
        );

        // Over the cap: dropped.
        let big = jtui::clipboard::base64(&vec![b'x'; CLIPBOARD_MAX + 3]);
        parser.process(format!("\x1b]52;c;{big}\x07").as_bytes());
        assert!(lock(&events).is_empty());
        let max = jtui::clipboard::base64(&vec![b'x'; CLIPBOARD_MAX]);
        parser.process(format!("\x1b]52;c;{max}\x07").as_bytes());
        assert_eq!(lock(&events).len(), 1, "exactly the cap still copies");
    }

    #[test]
    fn osc_codes_title_a_shell_and_its_state() {
        let id = RunId(7);
        let at = |name: &str, idle: bool, error: bool| Event::Foreground {
            id,
            name: name.into(),
            idle,
            error,
        };
        let last = |events: &Arc<Mutex<Vec<Event>>>| lock(events).last().cloned().unwrap();
        let (mut parser, events) = title_parser("zsh");

        // Output without OSC codes (a shell with no integration) sends nothing: the title stays.
        parser.process(b"hello\r\n");
        assert!(lock(&events).is_empty(), "no OSC codes, no title change");

        // Preexec (`133;B`) then the snippet's `OSC 0 sleep`: a command runs.
        parser.process(b"\x1b]133;B\x07\x1b]0;sleep\x07");
        assert_eq!(
            *lock(&events),
            [at("zsh", false, false), at("sleep", false, false)],
            "the base name first, then the command's first word"
        );

        // Precmd (`133;D;0`): back at the prompt, no error.
        parser.process(b"\x1b]133;D;0\x07");
        assert_eq!(last(&events), at("zsh", true, false));

        // A non-zero exit: idle in the error colour.
        parser.process(b"\x1b]133;B\x07\x1b]133;D;2\x07");
        assert_eq!(last(&events), at("zsh", true, true));

        // A program's own OSC 2 title while it runs, until `133;D` resets it.
        parser.process(b"\x1b]133;B\x07\x1b]2;file.rs \xe2\x80\x94 VIM\x07");
        assert_eq!(last(&events), at("file.rs — VIM", false, false));
        parser.process(b"\x1b]133;D\x07");
        assert_eq!(last(&events), at("zsh", true, false), "no code is a success");

        // Control bytes in a title never reach the tab bar; an all-control one is the base name.
        parser.process(b"\x1b]133;B\x07\x1b]2;ev\x01il\x07");
        assert_eq!(last(&events), at("evil", false, false));
        parser.process(b"\x1b]2;\x01\x07");
        assert_eq!(last(&events), at("zsh", false, false));
    }

    /// A command line's program, past assignments and wrappers with their options.
    #[test]
    fn program_of_sees_through_wrappers() {
        let cases = [
            ("make", Some("make")),
            ("sudo dnf update", Some("dnf")),
            ("sudo -u root dnf update", Some("dnf")),
            ("sudo -uroot dnf", Some("dnf")),
            ("sudo -Eu root dnf", Some("dnf")),
            ("sudo --user root dnf", Some("dnf")),
            ("sudo --user=root -E dnf", Some("dnf")),
            ("sudo -- dnf", Some("dnf")),
            ("sudo FOO=1 dnf", Some("dnf")),
            ("FOO=1 BAR_2=x make -j8", Some("make")),
            ("sudo nice -n 5 make", Some("make")),
            ("nice -5 make", Some("make")),
            ("env -i -u HOME PATH=/bin ls", Some("ls")),
            ("time sudo -v", Some("sudo")),
            ("sudo -i", Some("sudo")),
            ("sudo | cat", Some("sudo")),
            ("  ", None),
            ("", None),
            ("x=1", None),
            ("=x make", Some("=x")),
            ("1x=y", Some("1x=y")),
            ("-", Some("-")),
        ];
        for (line, want) in cases {
            assert_eq!(program_of(line), want, "{line:?}");
        }
    }

    /// The snippet's first-word title for a wrapped command (`sudo`) is the program it runs, from
    /// the `633;E` command line; a program's own title and a line-less command keep theirs.
    #[test]
    fn a_wrapped_commands_title_is_its_program() {
        let (mut parser, events) = title_parser("zsh");
        let last = |events: &Arc<Mutex<Vec<Event>>>| match lock(events).last().cloned().unwrap() {
            Event::Foreground { name, idle, .. } => (name, idle),
            ev => panic!("{ev:?}"),
        };
        parser.process(b"\x1b]133;B\x07\x1b]633;E;sudo -u root dnf update\x07\x1b]0;sudo\x07");
        assert_eq!(last(&events), ("dnf".into(), false));
        parser.process(b"\x1b]2;dnf progress\x07");
        assert_eq!(last(&events), ("dnf progress".into(), false), "the program's own title");
        parser.process(b"\x1b]133;D;0\x07");
        assert_eq!(last(&events), ("zsh".into(), true));

        // An old snippet: no `633;E`, so nothing to see through.
        parser.process(b"\x1b]133;B\x07\x1b]0;sudo\x07");
        assert_eq!(last(&events), ("sudo".into(), false));
        parser.process(b"\x1b]133;D;0\x07");

        // `sudo -i` runs a shell: the wrapper's own name.
        parser.process(b"\x1b]133;B\x07\x1b]633;E;sudo -i\x07\x1b]0;sudo\x07");
        assert_eq!(last(&events), ("sudo".into(), false));
    }

    /// FinalTerm's other semantic-prompt markers — `133;A` (a prompt starts) and `133;C` (a
    /// command's output starts) — don't change the title: only `B` and `D` carry one.
    #[test]
    fn osc_133_prompt_and_output_markers_are_ignored() {
        let (mut parser, events) = title_parser("zsh");
        parser.process(b"\x1b]133;A\x07\x1b]133;C\x07");
        assert!(lock(&events).is_empty(), "only `133;B` and `133;D` change the title");
    }

    fn mouse(bytes: &str, motion: bool) -> Input {
        Input::Mouse {
            bytes: bytes.as_bytes().to_vec(),
            motion,
        }
    }

    #[test]
    fn queued_mouse_moves_collapse_to_the_latest() {
        let batch = vec![
            mouse("a", true),
            mouse("b", true),
            mouse("P", false),
            mouse("c", true),
            Input::Bytes(b"k".to_vec()),
            mouse("d", true),
            mouse("e", true),
        ];
        assert_eq!(merge(batch, || true), b"bPcke");
    }

    #[test]
    fn mouse_reports_are_dropped_once_the_program_reset_the_mouse() {
        let batch = vec![mouse("a", true), Input::Bytes(b"k".to_vec()), mouse("P", false)];
        assert_eq!(merge(batch, || false), b"k");
    }

    /// `633;E` and OSC 7 fill the command ring: id, escaped command line (`\\`, `\xNN`, a `;`
    /// inside), cwd (percent-decoded, host dropped), exit code, and no command from a snippet
    /// that sends no `633;E`.
    #[test]
    fn command_ring_records_commands_cwds_and_exits() {
        let (mut parser, _) = title_parser("bash");
        parser.process(b"\x1b]7;file://box/home/a%20b\x07\x1b]133;B\x07\x1b]633;E;echo a\\x3bb \\\\ \\x0a\x07out\r\n");
        parser.process(b"\x1b]133;D;3\x07\x1b]133;B\x07old snippet\r\n\x1b]133;D\x07");
        let cmds: Vec<_> = parser.callbacks().commands().iter().cloned().collect();
        assert_eq!(cmds.len(), 2);
        assert_eq!((cmds[0].id, cmds[1].id), (1, 2));
        assert_eq!(cmds[0].command.as_deref(), Some("echo a;b \\ \n"));
        assert_eq!(cmds[0].cwd, Some(PathBuf::from("/home/a b")));
        assert_eq!(cmds[0].exit, Some(3));
        assert_eq!(cmds[1].command, None);
        assert_eq!(cmds[1].exit, Some(0));
        assert!(cmds.iter().all(|c| c.finished.is_some()));
        // Garbage OSC 7 and a `633;E` with no command running change nothing.
        parser.process(b"\x1b]7;http://x/y\x07\x1b]633;E;stray\x07");
        assert_eq!(parser.callbacks().commands().len(), 2);
    }

    /// The ring keeps the last `RING` commands, ids still counting up.
    #[test]
    fn command_ring_is_bounded() {
        let (mut parser, _) = title_parser("bash");
        for _ in 0..RING + 5 {
            parser.process(b"\x1b]133;B\x07x\r\n\x1b]133;D;0\x07");
        }
        let cmds = parser.callbacks().commands();
        assert_eq!(cmds.len(), RING);
        assert_eq!(cmds.front().unwrap().id, 6);
        assert_eq!(cmds.back().unwrap().id, RING as u64 + 5);
        assert!(cmds.back().unwrap().started_at <= std::time::SystemTime::now());
    }

    /// A command's first row goes to the top of the view while the scrollback holds it.
    #[test]
    fn scroll_to_command_puts_its_first_row_at_the_top() {
        let sink: Sink = Arc::new(|_| {});
        let mut parser = vt100::Parser::new_with_callbacks(
            nonzero(5),
            nonzero(20),
            12,
            TitleCallback::new(RunId(7), sink, "t".into(), 50),
        );
        parser.process(b"$ one\r\n\x1b]133;B\x07");
        for n in 1..=6 {
            parser.process(format!("a{n}\r\n").as_bytes());
        }
        parser.process(b"\x1b]133;D;0\x07$ two\r\n\x1b]133;B\x07");
        for n in 1..=3 {
            parser.process(format!("b{n}\r\n").as_bytes());
        }
        parser.process(b"\x1b]133;D;0\x07$ ");
        assert!(scroll_to_start(&mut parser, 1));
        let first = parser.screen().rows(0, 20).next().unwrap();
        assert!(first.starts_with("a1"), "{first:?}");
        assert!(!scroll_to_start(&mut parser, 99));
        // Push the first command out of the 12-line scrollback.
        for n in 1..=30 {
            parser.process(format!("n{n}\r\n").as_bytes());
        }
        assert!(!scroll_to_start(&mut parser, 1));
    }

    /// The boundary: while the command's first row is the oldest the scrollback holds it is found
    /// and shown at the top; one more line of output drops it and the jump says so.
    #[test]
    fn scroll_to_command_at_the_scrollback_boundary() {
        let sink: Sink = Arc::new(|_| {});
        let mut parser = vt100::Parser::new_with_callbacks(
            nonzero(5),
            nonzero(20),
            12,
            TitleCallback::new(RunId(7), sink, "t".into(), 50),
        );
        parser.process(b"$ one\r\n\x1b]133;B\x07a1\r\n");
        let mut last_found = None;
        for n in 1..=40 {
            parser.screen_mut().set_scrollback(0);
            if !scroll_to_start(&mut parser, 1) {
                // The first row to miss: the one before it was the oldest line, at the top.
                assert!(last_found.is_some(), "found at least once");
                assert_eq!(last_found.as_deref().map(|r: &str| r.starts_with("a1")), Some(true));
                let start = parser.callbacks().commands()[0].start_row;
                let screen = parser.screen();
                assert_eq!(screen.scrolled_lines() - screen.scrollback_len() as u64, start + 1);
                return;
            }
            last_found = parser.screen().rows(0, 20).next();
            parser.screen_mut().set_scrollback(0);
            parser.process(format!("x{n}\r\n").as_bytes());
        }
        panic!("the command never left the scrollback");
    }

    /// Output is read back by absolute row, across the scrollback; rows scrolled off are
    /// `truncated`, `max_lines` keeps the tail, and a partial last line counts.
    #[test]
    fn command_output_reads_the_scrollback() {
        let sink: Sink = Arc::new(|_| {});
        let mut parser = vt100::Parser::new_with_callbacks(
            nonzero(5),
            nonzero(20),
            12,
            TitleCallback::new(RunId(7), sink, "t".into(), 50),
        );
        parser.process(b"$ seq\r\n\x1b]133;B\x07");
        for n in 1..=12 {
            parser.process(format!("line{n}\r\n").as_bytes());
        }
        parser.process(b"tail\x1b]133;D;0\x07\r\n$ ");
        let out = command_text(&mut parser, 1, 100).unwrap();
        let mut want: String = (1..=12).map(|n| format!("line{n}\n")).collect();
        want.push_str("tail\n");
        assert_eq!(
            out,
            CommandOutput {
                text: want,
                truncated: false,
                running: false
            }
        );
        assert_eq!(parser.screen().scrollback(), 0, "the view is restored");
        let out = command_text(&mut parser, 1, 3).unwrap();
        assert_eq!(out.text, "line11\nline12\ntail\n");
        assert!(out.truncated);
        assert!(command_text(&mut parser, 99, 3).is_none());
        // A running command with more output than the 12-line scrollback holds.
        parser.process(b"\x1b]133;B\x07");
        for n in 1..=30 {
            parser.process(format!("n{n}\r\n").as_bytes());
        }
        let running = command_text(&mut parser, 2, 100).unwrap();
        assert!(running.running && running.truncated, "{running:?}");
        assert!(running.text.ends_with("n30\n"), "{running:?}");
        assert!(!running.text.contains("n1\n"), "{running:?}");
        let old = command_text(&mut parser, 1, 100).unwrap();
        assert!(old.truncated, "the first command's start is gone too");
    }

    /// Malformed input: bad escapes stay literal, a `133;D` or `633;E` with no `133;B` make
    /// no record, an unparsable exit code is `None`, a repeated `633;E` / `133;B` changes nothing,
    /// and `133;C` moves the output's start to the cursor.
    #[test]
    fn command_ring_survives_malformed_osc() {
        let same = b"a\\xZZ \\x4 \\x+f \\q end\\";
        assert_eq!(unescape_command(same).as_bytes(), same);
        assert_eq!(unescape_command(b"\\x41\\\\x41"), "A\\x41");
        assert_eq!(unescape_command(b"\\xc3\\xa9"), "\u{e9}");
        assert_eq!(file_url_path(b"file://h/a%2"), Some(PathBuf::from("/a%2")));
        assert_eq!(file_url_path(b"file://h/a%+f"), Some(PathBuf::from("/a%+f")));
        assert_eq!(file_url_path(b"file://nopath"), None);
        assert_eq!(file_url_path(b"file://h/a%00b"), None);
        let (mut parser, _) = title_parser("bash");
        parser.process(b"\x1b]133;D;1\x07\x1b]633;E;x\x07");
        assert!(parser.callbacks().commands().is_empty());
        parser.process(b"\x1b]133;B\x07\x1b]633;E;first\x07\x1b]633;E;second\x07\x1b]133;B\x07\x1b]633;E\x07");
        parser.process(b"$ first\r\n\x1b]133;C\x07o\r\n\x1b]133;D;abc\x07");
        let cmds = parser.callbacks().commands();
        assert_eq!(cmds.len(), 1);
        assert_eq!(cmds[0].command.as_deref(), Some("first"));
        assert_eq!(cmds[0].exit, None);
        assert!(cmds[0].finished.is_some());
        assert_eq!((cmds[0].start_row, cmds[0].end_row), (1, 2));
    }

    /// Soft-wrapped rows are joined into one line.
    #[test]
    fn command_output_joins_wrapped_rows() {
        let sink: Sink = Arc::new(|_| {});
        let cb = TitleCallback::new(RunId(1), sink, "t".into(), 50);
        let mut parser = vt100::Parser::new_with_callbacks(nonzero(5), nonzero(10), 12, cb);
        parser.process(b"\x1b]133;B\x07abcdefghijklmnopq\r\nz\r\n\x1b]133;D;0\x07");
        let out = command_text(&mut parser, 1, 100).unwrap();
        assert_eq!(out.text, "abcdefghijklmnopq\nz\n");
    }

    /// The flags in force on the parser's current screen.
    fn flags(parser: &vt100::Parser<TitleCallback>) -> u8 {
        parser.callbacks().kitty_flags(parser.screen().alternate_screen())
    }

    /// Feeds like the reader does (`feed`), which also watches for RIS.
    fn feed_bytes(parser: &mut vt100::Parser<TitleCallback>, bytes: &[u8]) {
        feed(parser, bytes);
    }

    #[test]
    fn kitty_push_and_pop() {
        let (mut parser, _) = title_parser("t");
        assert_eq!(flags(&parser), 0);
        feed_bytes(&mut parser, b"\x1b[>1u");
        assert_eq!(flags(&parser), 1);
        feed_bytes(&mut parser, b"\x1b[>11u\x1b[>31u");
        assert_eq!(flags(&parser), 31 & 0x1f);
        feed_bytes(&mut parser, b"\x1b[<u");
        assert_eq!(flags(&parser), 11);
        feed_bytes(&mut parser, b"\x1b[<1u");
        assert_eq!(flags(&parser), 1);
        // Popping more than there is empties the stack (flags 0).
        feed_bytes(&mut parser, b"\x1b[>5u\x1b[<9u");
        assert_eq!(flags(&parser), 0);
        // A push with no number pushes 0.
        feed_bytes(&mut parser, b"\x1b[>3u\x1b[>u");
        assert_eq!(flags(&parser), 0);
        feed_bytes(&mut parser, b"\x1b[<u");
        assert_eq!(flags(&parser), 3);
    }

    #[test]
    fn kitty_set_modes() {
        let (mut parser, _) = title_parser("t");
        feed_bytes(&mut parser, b"\x1b[=5u");
        assert_eq!(
            flags(&parser),
            5,
            "set with no mode is mode 1, and fills an empty stack"
        );
        feed_bytes(&mut parser, b"\x1b[=2;2u");
        assert_eq!(flags(&parser), 7, "mode 2: or");
        feed_bytes(&mut parser, b"\x1b[=1;3u");
        assert_eq!(flags(&parser), 6, "mode 3: and not");
        feed_bytes(&mut parser, b"\x1b[=9;1u");
        assert_eq!(flags(&parser), 9, "mode 1: set");
        // It changes the top only.
        feed_bytes(&mut parser, b"\x1b[>1u\x1b[=0;1u\x1b[<u");
        assert_eq!(flags(&parser), 9);
    }

    #[test]
    fn osc_22_pointer_shapes_set_push_pop_per_screen() {
        let (mut parser, _) = title_parser("t");
        let shape = |p: &vt100::Parser<TitleCallback>| p.callbacks().pointer.current(p.screen().alternate_screen());
        assert_eq!(shape(&parser), None, "none until the program asks");
        feed_bytes(&mut parser, b"\x1b]22;pointer\x07");
        assert_eq!(shape(&parser), Some("pointer"));
        // Set replaces the top; a push and a pop; fallbacks pick the first known name.
        feed_bytes(&mut parser, b"\x1b]22;=crosshair\x1b\\");
        feed_bytes(&mut parser, b"\x1b]22;>bogus,hand2\x07");
        assert_eq!(shape(&parser), Some("pointer"));
        feed_bytes(&mut parser, b"\x1b]22;<\x07");
        assert_eq!(shape(&parser), Some("crosshair"));
        // An unknown name asks for nothing, and a pop of it is balanced.
        feed_bytes(&mut parser, b"\x1b]22;>\x1b[2J\x07");
        assert_eq!(shape(&parser), None);
        feed_bytes(&mut parser, b"\x1b]22;<\x07");
        assert_eq!(shape(&parser), Some("crosshair"));
        // The alternate screen has its own stack; a query is never answered.
        feed_bytes(&mut parser, b"\x1b[?1049h\x1b]22;?text\x07");
        assert_eq!(shape(&parser), None);
        assert!(parser.callbacks_mut().take_replies().is_empty());
        feed_bytes(&mut parser, b"\x1b]22;wait\x07\x1b[?1049l");
        assert_eq!(shape(&parser), Some("crosshair"));
        // An empty name resets; RIS clears both.
        feed_bytes(&mut parser, b"\x1b]22;\x07");
        assert_eq!(shape(&parser), None);
        feed_bytes(&mut parser, b"\x1b]22;text\x07\x1bc");
        assert_eq!(shape(&parser), None);
    }

    #[test]
    fn alternate_scroll_is_on_until_1007_is_reset() {
        let (mut parser, _) = title_parser("t");
        assert!(parser.callbacks().alternate_scroll);
        feed_bytes(&mut parser, b"\x1b[?1007l");
        assert!(!parser.callbacks().alternate_scroll);
        feed_bytes(&mut parser, b"\x1b[?2004;1007h");
        assert!(parser.callbacks().alternate_scroll);
        feed_bytes(&mut parser, b"\x1b[?1007l\x1bc");
        assert!(parser.callbacks().alternate_scroll, "a reset turns it back on");
    }

    #[test]
    fn focus_reporting_follows_1004() {
        let (mut parser, _) = title_parser("t");
        assert!(!parser.callbacks().focus_reporting);
        feed_bytes(&mut parser, b"\x1b[?2004;1004h");
        assert!(parser.callbacks().focus_reporting);
        feed_bytes(&mut parser, b"\x1b[?1004l");
        assert!(!parser.callbacks().focus_reporting);
        feed_bytes(&mut parser, b"\x1b[?1004h\x1bc");
        assert!(!parser.callbacks().focus_reporting, "a reset turns it off");
    }

    #[test]
    fn decrqm_reports_synchronized_output() {
        let (mut parser, _) = title_parser("t");
        let query = |parser: &mut vt100::Parser<TitleCallback>| {
            feed_bytes(parser, b"\x1b[?2026$p");
            String::from_utf8(parser.callbacks_mut().take_replies()).unwrap()
        };
        assert_eq!(query(&mut parser), "\x1b[?2026;2$y", "supported, reset");
        feed_bytes(&mut parser, b"\x1b[?2026h");
        assert_eq!(query(&mut parser), "\x1b[?2026;1$y");
        feed_bytes(&mut parser, b"\x1b[?2026l");
        assert_eq!(query(&mut parser), "\x1b[?2026;2$y");
        feed_bytes(&mut parser, b"\x1b[?2026h\x1bc");
        assert_eq!(query(&mut parser), "\x1b[?2026;2$y", "a reset turns it off");
        feed_bytes(&mut parser, b"\x1b[?1004$p");
        assert!(
            parser.callbacks_mut().take_replies().is_empty(),
            "other modes aren't answered"
        );
    }

    #[test]
    fn kitty_stacks_are_per_screen() {
        let (mut parser, _) = title_parser("t");
        feed_bytes(&mut parser, b"\x1b[>1u");
        feed_bytes(&mut parser, b"\x1b[?1049h");
        assert!(parser.screen().alternate_screen());
        assert_eq!(
            flags(&parser),
            0,
            "the alternate screen starts with its own, empty stack"
        );
        feed_bytes(&mut parser, b"\x1b[>8u");
        assert_eq!(flags(&parser), 8);
        feed_bytes(&mut parser, b"\x1b[?1049l");
        assert_eq!(flags(&parser), 1, "back on the main screen its flags are back");
        feed_bytes(&mut parser, b"\x1b[<5u");
        feed_bytes(&mut parser, b"\x1b[?1049h");
        assert_eq!(flags(&parser), 8, "popping on the main screen left the other alone");
    }

    #[test]
    fn kitty_stack_is_capped_dropping_the_oldest() {
        let (mut parser, _) = title_parser("t");
        // Pushes 0..=10 are 4, then 1 / 2 alternating, then a last 31: the eleven 4s are the
        // oldest and must be the ones dropped.
        for i in 0..(KITTY_STACK_LIMIT + 10) {
            let f = if i <= 10 { 4 } else { 1 + i % 2 };
            feed_bytes(&mut parser, format!("\x1b[>{f}u").as_bytes());
        }
        feed_bytes(&mut parser, b"\x1b[>31u");
        assert_eq!(parser.callbacks().kitty.main.len(), KITTY_STACK_LIMIT);
        assert_eq!(flags(&parser), 31, "the newest push is the top");
        // The bottom entries went: what's left at the bottom is no 4, and a 256 pop empties it.
        feed_bytes(&mut parser, format!("\x1b[<{}u", KITTY_STACK_LIMIT - 1).as_bytes());
        assert_eq!(flags(&parser), 2, "the oldest kept push (i = 11) is the bottom");
        feed_bytes(&mut parser, b"\x1b[<1u");
        assert_eq!(flags(&parser), 0);
    }

    #[test]
    fn kitty_stacks_clear_on_ris_even_across_chunks() {
        let (mut parser, _) = title_parser("t");
        feed_bytes(&mut parser, b"\x1b[>1u\x1bc");
        assert_eq!(flags(&parser), 0);
        // Same chunk, after the RIS: kept.
        feed_bytes(&mut parser, b"\x1b[>1u\x1bc\x1b[>4u");
        assert_eq!(flags(&parser), 4);
        feed_bytes(&mut parser, b"\x1b[>4u\x1b");
        feed_bytes(&mut parser, b"c");
        assert_eq!(
            flags(&parser),
            0,
            "an ESC at the end of a chunk and `c` at the start of the next"
        );
        // `ESC [ c` (DA1) isn't a RIS.
        feed_bytes(&mut parser, b"\x1b[>2u\x1b[c");
        assert_eq!(flags(&parser), 2);
        // A plain `c` after an ESC-less chunk isn't either.
        feed_bytes(&mut parser, b"ab");
        feed_bytes(&mut parser, b"c");
        assert_eq!(flags(&parser), 2);
    }

    #[test]
    fn queries_are_answered_in_order_and_taken_once() {
        let (mut parser, _) = title_parser("t");
        feed_bytes(&mut parser, b"\x1b[?u\x1b[c");
        assert_eq!(parser.callbacks_mut().take_replies(), b"\x1b[?0u\x1b[?62;22c");
        assert!(parser.callbacks_mut().take_replies().is_empty());
        feed_bytes(&mut parser, b"\x1b[>5u\x1b[?u\x1b[0c");
        assert_eq!(parser.callbacks_mut().take_replies(), b"\x1b[?5u\x1b[?62;22c");
        // The answer is the active screen's flags.
        feed_bytes(&mut parser, b"\x1b[?1049h\x1b[?u\x1b[>2u\x1b[?u");
        assert_eq!(parser.callbacks_mut().take_replies(), b"\x1b[?0u\x1b[?2u");
        feed_bytes(&mut parser, b"\x1b[?1049l");
        // DSR: status, then the cursor position (1-based), in order with the others.
        feed_bytes(&mut parser, b"\x1b[H\x1b[5n\x1b[3;7H\x1b[6n\x1b[c");
        assert_eq!(parser.callbacks_mut().take_replies(), b"\x1b[0n\x1b[3;7R\x1b[?62;22c");
        // In origin mode the row counts from the scroll region's top (and is clamped to it).
        feed_bytes(&mut parser, b"\x1b[5;10r\x1b[?6h\x1b[2;4H\x1b[6n\x1b[20;1H\x1b[6n");
        assert_eq!(parser.callbacks_mut().take_replies(), b"\x1b[2;4R\x1b[6;1R");
        feed_bytes(&mut parser, b"\x1b[?6l\x1b[2;4H\x1b[6n\x1b[r");
        assert_eq!(parser.callbacks_mut().take_replies(), b"\x1b[2;4R");
        // After a line filled exactly (the wrap pending), the column is the last one.
        feed_bytes(&mut parser, b"\x1b[3;1H");
        feed_bytes(&mut parser, &[b'x'; 80]);
        feed_bytes(&mut parser, b"\x1b[6n");
        assert_eq!(parser.callbacks_mut().take_replies(), b"\x1b[3;80R");
        // Nothing else is answered: DA2, DECXCPR, other DSRs, a DA1 with a parameter, other `u`
        // forms.
        feed_bytes(&mut parser, b"\x1b[>c\x1b[?6n\x1b[n\x1b[15n\x1b[1c\x1b[>0q\x1b[u\x1b[s");
        assert!(parser.callbacks_mut().take_replies().is_empty());
    }

    /// A reply goes to the writer thread's channel and out through `merge`, in order with keys,
    /// never dropped; while the process starts it joins the queued input; after the end it's
    /// dropped.
    #[test]
    fn replies_reach_the_writer() {
        let (mut parser, _) = title_parser("t");
        feed_bytes(&mut parser, b"\x1b[?u");
        let reply = parser.callbacks_mut().take_replies();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut state = State {
            status: Status::Running,
            pid: None,
            master: None,
            input: Some(tx),
            queued: Vec::new(),
            group: None,
            kill_when_started: None,
            killed: false,
        };
        deliver_reply(&mut state, reply);
        let batch: Vec<Input> = std::iter::once(Input::Bytes(b"k".to_vec()))
            .chain(rx.try_iter())
            .collect();
        assert_eq!(merge(batch, || false), b"k\x1b[?0u");
        state.status = Status::Starting;
        deliver_reply(&mut state, b"R".to_vec());
        assert_eq!(state.queued, b"R");
        assert!(rx.try_recv().is_err());
        state.status = Status::Failed("gone".into());
        deliver_reply(&mut state, b"X".to_vec());
        assert_eq!(state.queued, b"R");
    }

    #[test]
    fn a_reply_is_never_merged_away() {
        let batch = vec![mouse("a", true), Input::Reply(b"r".to_vec()), mouse("b", true)];
        assert_eq!(merge(batch, || true), b"arb");
    }
}
