//! Talking to a running jed over a Unix socket (PLAN.md, Git editor, "From a task terminal").
//!
//! Protocol: one JSON line each way, any number of requests per connection, answered in order.
//! The client sends a [`Request`] (`{"open": "/abs/path", "line": 3, "col": 1, "wait": true}`);
//! the server answers with one [`Reply`] line: `{"closed": true}` once the file's last tab is
//! closed (with `wait`), or `{"opened": true}` at once (without). A connection closed with no
//! reply means jed quit first. A request may carry a [`Query`] instead of `open` (the answer is
//! in the reply's `data`, or its `error`), or a [`LogLine`] (a log-only line, acked with `{}`).
//! Old requests (`open` alone) decode and behave as before.
//!
//! The server side (`Server`, tokio) hands each request to a callback together with a
//! [`Responder`]; the app answers it when it is time, or drops it to close the connection. The
//! client side ([`client::open`], [`client::Connection`]) is blocking std I/O for `main`, before
//! logging, the runtime and raw mode.
//!
//! The socket is `<socket_dir>/<pid>.sock` (`<pid>-<n>.sock` for a process's further `App`s,
//! [`SocketClaim`]) in a `0700` directory ([`prepare_dir`]); [`Server`] removes it on drop and
//! [`remove_socket`] does the same from the panic hook.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::oneshot;

/// Longest request line the server reads.
const MAX_LINE: u64 = 64 * 1024;
/// Largest reply line the server sends: a bigger answer is replaced by an error (the builders in
/// `app/claude.rs` cap their data well below it).
pub const MAX_REPLY: usize = 256 * 1024;
/// Longest reply line the client reads.
const MAX_REPLY_LINE: u64 = 1024 * 1024;

/// Name of the environment variable task processes find the socket path in.
pub const ENV: &str = "JED_IPC";
/// The number of the terminal (`tasks::RunId`) a process runs in, set next to `JED_IPC`.
pub const TERMINAL_ENV: &str = "JED_TERMINAL";

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Request {
    /// Absolute path of the file to open (empty in a query or a log line).
    #[serde(default, skip_serializing_if = "is_empty_path")]
    pub open: PathBuf,
    /// jed-gui's single instance: the absolute folder or file a second launch was given, to open
    /// in a window (`line` / `col` apply to a file). Sent to `gui.sock` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<PathBuf>,
    /// 1-based position, if given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub col: Option<usize>,
    /// Answer only when the buffer's last tab closes.
    #[serde(default)]
    pub wait: bool,
    /// Ask jed about its state instead of opening a file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<Query>,
    /// A line for jed's logs; nothing is answered but an ack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<LogLine>,
    /// The caller's `JED_TERMINAL` (the number of the terminal it runs in), so the terminals
    /// list can flag it as `self`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal: Option<u64>,
    /// The caller's process id (a log line's `[mcp <pid>]` in the Tools view).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// Which connection it came from, set by the server (never on the wire; 0 for a request
    /// that didn't come through [`Server`]).
    #[serde(skip)]
    pub conn: u64,
}

impl Request {
    /// A query from the terminal numbered `terminal`.
    pub fn query(query: Query, terminal: Option<u64>) -> Request {
        Request {
            query: Some(query),
            terminal,
            ..Request::default()
        }
    }

    /// Asks for something: a file to open, a query or a log line.
    pub(crate) fn is_valid(&self) -> bool {
        !self.open.as_os_str().is_empty() || self.query.is_some() || self.log.is_some() || self.window.is_some()
    }
}

fn default_true() -> bool {
    true
}

fn is_empty_path(p: &Path) -> bool {
    p.as_os_str().is_empty()
}

/// What a language server is asked for Claude (`Query::Lsp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LspAsk {
    Definition,
    TypeDefinition,
    Implementation,
    Declaration,
    References,
    Hover,
    /// Not a place: `Query::Symbols` (the file's `textDocument/documentSymbol`).
    DocumentSymbols,
    /// Not a file: `Query::WorkspaceSymbols` (`workspace/symbol`).
    WorkspaceSymbols,
}

/// What a client can ask jed. Terminals and commands are named by their numbers
/// (`tasks::RunId`, `CommandRecord::id`), as the `terminals` / `commands` answers list them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Query {
    /// The active editor: file, language, cursor, the primary selection and its text.
    Context,
    /// Every group's tabs.
    Editors,
    /// Diagnostics of one open file (`path`), else of every open file, errors first.
    Diagnostics {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<PathBuf>,
    },
    /// Shell tabs and task runs.
    Terminals,
    /// The last `n` commands (default 10) of one terminal, else of every shell but the caller's.
    Commands {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        terminal: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        n: Option<usize>,
    },
    /// One command's output, at most `max_lines` (default 200) of its last lines.
    Output {
        terminal: u64,
        command: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_lines: Option<usize>,
    },
    /// A terminal's visible screen.
    Screen { terminal: u64 },
    /// Version, workspace, git, open files, servers, tasks, shells.
    Environment,
    /// A language server's answer about a place in `path` (`line` 1-based; `symbol` the name on
    /// that line, else `col`, a 1-based display column, else the line's first non-blank). Answered
    /// later, when the server has (`app/claude_lsp.rs`).
    Lsp {
        ask: LspAsk,
        path: PathBuf,
        line: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        symbol: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        col: Option<usize>,
        /// References only: include the declaration itself.
        #[serde(default = "default_true")]
        include_declaration: bool,
    },
    /// The symbols of `path` (a file's `documentSymbol` tree), answered later like `Lsp`.
    Symbols { path: PathBuf },
    /// Symbols across the workspace named like `query` (`workspace/symbol`, at most `max`,
    /// default 50), answered later like `Lsp`.
    WorkspaceSymbols {
        query: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<usize>,
    },
    /// The loaded code review: the merge request, files, pending drafts (no forge call).
    Review,
    /// The review's threads (`path`: one file's; unresolved ones unless `resolved`).
    ReviewThreads {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        #[serde(default)]
        resolved: bool,
    },
    /// Looks the merge request up again (answered at once).
    ReviewRefresh,
    /// Applies a thread's first suggestion and saves the file; answered when that is done.
    ReviewApply { thread: String },
    /// Adds (or replaces) the reply draft of a thread; posts nothing.
    ReviewReply {
        thread: String,
        body: String,
        #[serde(default)]
        resolve: bool,
    },
    /// A line comment as a draft of the pending review (nothing is published); with `draft`,
    /// replaces the body of one of Claude's own drafts. `right`: the new side.
    ReviewComment {
        /// Where the comment goes: all four are given for a new draft, none needed with `draft`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        right: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end: Option<u32>,
        body: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        draft: Option<String>,
    },
    /// Deletes one of Claude's own drafts (and its copy in the forge's pending review).
    ReviewDeleteDraft { draft: String },
    /// Open a file in the active group, as quick open does.
    Open {
        path: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        col: Option<usize>,
    },
}

/// A line for the logs: `dir` is "in" or "out" for a protocol message, `msg` the message
/// (`ms`: how long the client took to answer, on "out"), or "hook" for what a hook returned
/// (`msg` a string). The server itself sends [`CLOSED`] for a connection that sent log lines
/// and is gone (never on the wire).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    pub dir: String,
    pub msg: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
}

/// `LogLine::dir` of the server's note that a logging connection closed.
pub const CLOSED: &str = "closed";

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Reply {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub opened: bool,
    /// A query's answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
    /// Why a query got no answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Reply {
    /// The wait is over: the file's last tab closed.
    pub fn closed() -> Reply {
        Reply {
            closed: true,
            ..Reply::default()
        }
    }

    /// Opened, not waiting.
    pub fn opened() -> Reply {
        Reply {
            opened: true,
            ..Reply::default()
        }
    }

    /// A query's answer.
    pub fn data(value: serde_json::Value) -> Reply {
        Reply {
            data: Some(value),
            ..Reply::default()
        }
    }

    /// A query that can't be answered.
    pub fn error(why: impl Into<String>) -> Reply {
        Reply {
            error: Some(why.into()),
            ..Reply::default()
        }
    }
}

/// `value` as one line of JSON, with the trailing newline.
pub fn encode<T: Serialize>(value: &T) -> String {
    let mut line = serde_json::to_string(value).unwrap_or_default();
    line.push('\n');
    line
}

/// One line of JSON; unknown fields are ignored.
pub fn decode<T: for<'de> Deserialize<'de>>(line: &str) -> Result<T, String> {
    serde_json::from_str(line.trim()).map_err(|e| e.to_string())
}

/// [`jtui::socket::default_socket_dir`] for jed.
pub fn default_socket_dir() -> PathBuf {
    jtui::socket::default_socket_dir(crate::APP)
}

/// jed-gui's single-instance socket in `dir`: a second `jed-gui` hands its arguments to whoever
/// listens here (a `window` request).
pub fn gui_socket_path(dir: &Path) -> PathBuf {
    dir.join("gui.sock")
}

pub use jtui::socket::{prepare_dir, remove_socket, socket_path};

/// Sockets of this process's live `App`s: with several in one process (jed-gui's windows) each
/// needs its own file.
static CLAIMED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// One `App`'s socket path in `dir`, held until dropped: `<pid>.sock` if no other live claim has
/// it, else `<pid>-<n>.sock` for the first free `n`.
#[derive(Debug)]
pub struct SocketClaim(PathBuf);

impl SocketClaim {
    pub fn new(dir: &Path) -> SocketClaim {
        let pid = std::process::id();
        let mut claimed = CLAIMED.lock().unwrap_or_else(|p| p.into_inner());
        let path = std::iter::once(socket_path(dir, pid))
            .chain((1..).map(|n| dir.join(format!("{pid}-{n}.sock"))))
            .find(|p| !claimed.contains(p))
            .expect("an unclaimed socket path");
        claimed.push(path.clone());
        SocketClaim(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for SocketClaim {
    fn drop(&mut self) {
        let mut claimed = CLAIMED.lock().unwrap_or_else(|p| p.into_inner());
        claimed.retain(|p| p != &self.0);
    }
}

/// Answers one request: send a [`Reply`], or drop it to close the connection unanswered.
#[derive(Debug)]
pub struct Responder(oneshot::Sender<Reply>);

impl Responder {
    /// A responder and the receiver of its answer, for tests driving `App::ipc_request`.
    #[cfg(test)]
    pub fn pair() -> (Responder, oneshot::Receiver<Reply>) {
        let (tx, rx) = oneshot::channel();
        (Responder(tx), rx)
    }

    pub fn answer(self, reply: Reply) {
        let _ = self.0.send(reply);
    }

    /// Nobody waits for the answer any more (the client timed out or went away).
    pub fn is_closed(&self) -> bool {
        self.0.is_closed()
    }
}

/// The listening socket; the file is removed and the accept loop stopped on drop.
pub struct Server {
    path: PathBuf,
    accept: tokio::task::JoinHandle<()>,
}

impl Server {
    /// Listen on `path` (a stale file there is replaced) and call `on_request` for every
    /// valid request, from the connection's task. Needs a tokio runtime; the directory must
    /// exist (see [`prepare_dir`]).
    pub fn start(path: &Path, on_request: impl Fn(Request, Responder) + Send + Sync + 'static) -> io::Result<Server> {
        remove_socket(path);
        let listener = UnixListener::bind(path)?;
        let on_request = std::sync::Arc::new(on_request);
        let accept = tokio::spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => {
                        let on_request = on_request.clone();
                        tokio::spawn(async move { serve_connection(stream, &*on_request).await });
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "ipc accept failed");
                        break;
                    }
                }
            }
        });
        Ok(Server {
            path: path.to_path_buf(),
            accept,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.accept.abort();
        remove_socket(&self.path);
    }
}

async fn serve_connection(stream: UnixStream, on_request: &(dyn Fn(Request, Responder) + Send + Sync)) {
    static NEXT_CONN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let conn = NEXT_CONN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (mut pid, mut logged) = (None, false);
    let (read, mut write) = stream.into_split();
    let mut reader = BufReader::new(read);
    let mut line = String::new();
    loop {
        line.clear();
        // `take` caps each line; an overlong one has no newline and ends the connection.
        match tokio::io::AsyncReadExt::take(&mut reader, MAX_LINE)
            .read_line(&mut line)
            .await
        {
            Ok(n) if n > 0 && line.ends_with('\n') => {}
            // The client is done (or never sent a whole line).
            other => {
                tracing::debug!(?other, "ipc: no complete request line");
                break;
            }
        }
        let request: Request = match decode(&line) {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(error = %e, "ipc: bad request");
                break;
            }
        };
        if !request.is_valid() {
            tracing::warn!("ipc: request asks for nothing");
            break;
        }
        let mut request = request;
        request.conn = conn;
        if request.log.is_some() {
            (logged, pid) = (true, request.pid.or(pid));
        }
        let (tx, rx) = oneshot::channel();
        on_request(request, Responder(tx));
        // A dropped responder closes the connection.
        let Ok(reply) = rx.await else { break };
        let mut out = encode(&reply);
        if out.len() > MAX_REPLY {
            tracing::warn!(bytes = out.len(), "ipc: reply too large");
            out = encode(&Reply::error("reply too large"));
        }
        if write.write_all(out.as_bytes()).await.is_err() {
            break;
        }
    }
    let _ = write.shutdown().await;
    if logged {
        // Tell the app the logging client is gone (nobody reads this answer).
        let log = LogLine {
            dir: CLOSED.into(),
            msg: serde_json::Value::Null,
            ms: None,
        };
        let (tx, _rx) = oneshot::channel();
        let gone = Request {
            log: Some(log),
            pid,
            conn,
            ..Request::default()
        };
        on_request(gone, Responder(tx));
    }
}

pub mod client {
    //! The blocking client, for `main` before logging, the runtime and raw mode.

    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::time::Duration;

    #[derive(Debug, PartialEq, Eq)]
    pub enum Outcome {
        /// The running jed answered (0) or went away first (1): exit with this code.
        Done(u8),
        /// Could not connect (jed gone, not a socket, not ours): start jed normally.
        Fallback(String),
    }

    /// How long a request without `wait` waits for its (immediate) answer before giving up
    /// with exit status 1: jed has it, so starting another would open the file twice.
    pub const NO_WAIT_TIMEOUT: Duration = Duration::from_secs(10);

    /// Send `request` to the jed listening on `socket` and wait for its answer.
    ///
    /// Blocking: a `wait` request waits as long as the server does (it answers when the tab
    /// closes); one without gives up after [`NO_WAIT_TIMEOUT`].
    pub fn open(socket: &Path, request: &Request) -> Outcome {
        open_with(socket, request, NO_WAIT_TIMEOUT)
    }

    /// One connection for many requests: connect once, then [`Connection::request`] per query.
    pub struct Connection {
        stream: std::os::unix::net::UnixStream,
        reader: BufReader<std::os::unix::net::UnixStream>,
    }

    impl Connection {
        /// Blocking: connects to the jed listening on `socket`; `timeout` bounds each request's
        /// wait for its answer (`None`: as long as jed takes).
        pub fn connect(socket: &Path, timeout: Option<Duration>) -> io::Result<Connection> {
            let stream = std::os::unix::net::UnixStream::connect(socket)?;
            stream.set_read_timeout(timeout)?;
            let reader = BufReader::new(stream.try_clone()?);
            Ok(Connection { stream, reader })
        }

        /// Blocking: sends `request` and reads its answer. An error (closed, timed out, a reply
        /// that isn't one) leaves the connection unusable.
        pub fn request(&mut self, request: &Request) -> io::Result<Reply> {
            self.stream.write_all(encode(request).as_bytes())?;
            let mut line = String::new();
            let n = (&mut self.reader).take(MAX_REPLY_LINE).read_line(&mut line)?;
            if n == 0 || !line.ends_with('\n') {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "jed closed the connection",
                ));
            }
            decode(&line).map_err(io::Error::other)
        }
    }

    pub(super) fn open_with(socket: &Path, request: &Request, no_wait_timeout: Duration) -> Outcome {
        let mut stream = match std::os::unix::net::UnixStream::connect(socket) {
            Ok(s) => s,
            Err(e) => return Outcome::Fallback(format!("{}: {e}", socket.display())),
        };
        if !request.wait && stream.set_read_timeout(Some(no_wait_timeout)).is_err() {
            return Outcome::Done(1);
        }
        if stream.write_all(encode(request).as_bytes()).is_err() {
            return Outcome::Done(1);
        }
        let mut line = String::new();
        match BufReader::new(&stream).read_line(&mut line) {
            Ok(n) if n > 0 && decode::<Reply>(&line).is_ok() => Outcome::Done(0),
            _ => Outcome::Done(1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::client::{Outcome, open};
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    fn request(wait: bool) -> Request {
        Request {
            open: "/tmp/a.rs".into(),
            line: Some(3),
            col: Some(2),
            wait,
            ..Request::default()
        }
    }

    #[test]
    fn encode_decode_round_trip() {
        let r = request(true);
        let line = encode(&r);
        assert!(line.ends_with('\n') && line.matches('\n').count() == 1);
        assert_eq!(decode::<Request>(&line).unwrap(), r);
        let bare = Request {
            open: "/x".into(),
            line: None,
            col: None,
            wait: false,
            ..Request::default()
        };
        assert_eq!(encode(&bare), "{\"open\":\"/x\",\"wait\":false}\n");
        assert_eq!(decode::<Request>("{\"open\":\"/x\"}").unwrap(), bare);
        assert_eq!(encode(&Reply::closed()), "{\"closed\":true}\n");
        assert_eq!(encode(&Reply::opened()), "{\"opened\":true}\n");
    }

    #[test]
    fn queries_and_log_lines_round_trip_and_old_replies_still_decode() {
        let q = Request::query(
            Query::Output {
                terminal: 2,
                command: 14,
                max_lines: None,
            },
            Some(2),
        );
        assert_eq!(
            encode(&q),
            "{\"wait\":false,\"query\":{\"type\":\"output\",\"terminal\":2,\"command\":14},\"terminal\":2}\n"
        );
        assert_eq!(decode::<Request>(&encode(&q)).unwrap(), q);
        assert!(q.is_valid());
        let q: Request = decode("{\"query\":{\"type\":\"commands\"}}").unwrap();
        assert_eq!(
            q.query,
            Some(Query::Commands {
                terminal: None,
                n: None
            })
        );
        let log: Request = decode("{\"log\":{\"dir\":\"in\",\"msg\":{\"a\":1}}}").unwrap();
        assert!(log.is_valid() && log.open.as_os_str().is_empty());
        // An old client's reply line has no data / error; a query's has no `opened`.
        assert_eq!(decode::<Reply>("{\"opened\":true}").unwrap(), Reply::opened());
        assert_eq!(
            encode(&Reply::data(serde_json::json!({"a": 1}))),
            "{\"data\":{\"a\":1}}\n"
        );
        assert_eq!(encode(&Reply::default()), "{}\n");
    }

    #[test]
    fn decode_ignores_unknown_fields_and_rejects_bad_lines() {
        let r: Request = decode("{\"open\":\"/x\",\"future\":[1],\"wait\":true}\n").unwrap();
        assert!(r.wait);
        assert!(decode::<Request>("not json").is_err());
        // Decodes, but asks for nothing: the server refuses it.
        assert!(!decode::<Request>("{\"wait\":true}").unwrap().is_valid());
        assert!(decode::<Request>("").is_err());
    }

    type Seen = Arc<Mutex<Vec<Request>>>;

    /// A server whose responder answers per `behaviour`: None drops it, Some replies.
    fn serve(path: &Path, behaviour: Option<Reply>) -> (Server, Seen) {
        let seen: Seen = Arc::default();
        let sink = seen.clone();
        let server = Server::start(path, move |req, responder| {
            sink.lock().unwrap().push(req);
            if let Some(reply) = behaviour.clone() {
                responder.answer(reply);
            }
        })
        .unwrap();
        (server, seen)
    }

    async fn client(path: &Path, req: Request) -> Outcome {
        let path = path.to_path_buf();
        let task = tokio::task::spawn_blocking(move || open(&path, &req));
        tokio::time::timeout(Duration::from_secs(10), task)
            .await
            .expect("client hung")
            .unwrap()
    }

    #[tokio::test]
    async fn request_is_delivered_and_answered() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("s.sock");
        let (_server, seen) = serve(&path, Some(Reply::closed()));
        assert_eq!(client(&path, request(true)).await, Outcome::Done(0));
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert!(seen[0].conn > 0, "the server numbers connections");
        assert_eq!(
            Request {
                conn: 0,
                ..seen[0].clone()
            },
            request(true)
        );
    }

    #[tokio::test]
    async fn without_wait_answers_at_once() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("s.sock");
        let (_server, seen) = serve(&path, Some(Reply::opened()));
        assert_eq!(client(&path, request(false)).await, Outcome::Done(0));
        assert!(!seen.lock().unwrap()[0].wait);
    }

    #[tokio::test]
    async fn dropped_responder_exits_1() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("s.sock");
        let (_server, seen) = serve(&path, None);
        assert_eq!(client(&path, request(true)).await, Outcome::Done(1));
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    /// A server that hands each request's responder to the test, unanswered.
    fn holding(path: &Path) -> (Server, tokio::sync::mpsc::UnboundedReceiver<(Request, Responder)>) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let server = Server::start(path, move |req, r| {
            let _ = tx.send((req, r));
        })
        .unwrap();
        (server, rx)
    }

    async fn next(rx: &mut tokio::sync::mpsc::UnboundedReceiver<(Request, Responder)>) -> (Request, Responder) {
        tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .expect("no request reached the server")
            .unwrap()
    }

    #[tokio::test]
    async fn answer_can_come_later_and_connections_are_concurrent() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("s.sock");
        let (_server, mut rx) = holding(&path);
        let mut a_req = request(true);
        a_req.open = "/tmp/a".into();
        let mut b_req = request(true);
        b_req.open = "/tmp/b".into();
        let a = tokio::spawn({
            let path = path.clone();
            async move { client(&path, a_req).await }
        });
        let b = tokio::spawn({
            let path = path.clone();
            async move { client(&path, b_req).await }
        });
        let (first, r1) = next(&mut rx).await;
        let (second, r2) = next(&mut rx).await;
        assert!(
            !a.is_finished() && !b.is_finished(),
            "both clients wait for their answers"
        );
        // Answer one, drop the other: each connection gets its own outcome.
        let (answered, dropped) = if first.open == Path::new("/tmp/a") {
            (r1, r2)
        } else {
            assert_eq!(second.open, Path::new("/tmp/a"));
            (r2, r1)
        };
        answered.answer(Reply::closed());
        assert_eq!(a.await.unwrap(), Outcome::Done(0));
        assert!(!b.is_finished(), "b is still waiting after a's answer");
        drop(dropped);
        assert_eq!(b.await.unwrap(), Outcome::Done(1));
    }

    #[tokio::test]
    async fn only_requests_without_wait_time_out() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("s.sock");
        let (_server, mut rx) = holding(&path);
        let timeout = Duration::from_millis(100);
        let waiting = tokio::task::spawn_blocking({
            let path = path.clone();
            move || client::open_with(&path, &request(true), timeout)
        });
        let (_, held_wait) = next(&mut rx).await;
        // No wait, never answered: gives up with 1 (the server keeps the responder).
        let quick = tokio::task::spawn_blocking({
            let path = path.clone();
            move || client::open_with(&path, &request(false), timeout)
        });
        let (req, _held_quick) = next(&mut rx).await;
        assert!(!req.wait);
        let quick = tokio::time::timeout(Duration::from_secs(10), quick)
            .await
            .expect("no-wait client hung");
        assert_eq!(quick.unwrap(), Outcome::Done(1));
        // The waiting client has been waiting longer than the timeout by now and still gets its answer.
        assert!(!waiting.is_finished());
        held_wait.answer(Reply::closed());
        let waiting = tokio::time::timeout(Duration::from_secs(10), waiting)
            .await
            .expect("client hung");
        assert_eq!(waiting.unwrap(), Outcome::Done(0));
    }

    #[tokio::test]
    async fn bad_request_closes_the_connection() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("s.sock");
        let (_server, seen) = serve(&path, Some(Reply::closed()));
        let p = path.clone();
        let out = tokio::task::spawn_blocking(move || {
            use std::io::{Read, Write};
            let mut s = std::os::unix::net::UnixStream::connect(p).unwrap();
            s.write_all(b"garbage\n").unwrap();
            let mut buf = String::new();
            s.read_to_string(&mut buf).unwrap();
            buf
        })
        .await
        .unwrap();
        assert_eq!(out, "");
        assert!(seen.lock().unwrap().is_empty());
    }

    /// A stream socket bound to `path` without `listen`: every connect to it is refused.
    fn bind_unlistened(path: &Path) -> std::os::fd::OwnedFd {
        use std::os::fd::FromRawFd;
        use std::os::unix::ffi::OsStrExt;
        let bytes = path.as_os_str().as_bytes();
        // SAFETY: a zeroed sockaddr_un is valid; the path fits (asserted) and stays
        // NUL-terminated; the fd is checked before it's owned.
        unsafe {
            let fd = libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0);
            assert!(fd >= 0, "socket: {}", io::Error::last_os_error());
            let fd = std::os::fd::OwnedFd::from_raw_fd(fd);
            let mut addr: libc::sockaddr_un = std::mem::zeroed();
            addr.sun_family = libc::AF_UNIX as libc::sa_family_t;
            assert!(bytes.len() < addr.sun_path.len(), "socket path too long");
            for (dst, &src) in addr.sun_path.iter_mut().zip(bytes) {
                *dst = src as libc::c_char;
            }
            let len = std::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t;
            let rc = libc::bind(std::os::fd::AsRawFd::as_raw_fd(&fd), (&raw const addr).cast(), len);
            assert!(rc == 0, "bind: {}", io::Error::last_os_error());
            fd
        }
    }

    #[test]
    fn dead_sockets_fall_back() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("missing.sock");
        assert!(matches!(open(&missing, &request(true)), Outcome::Fallback(_)));
        // A socket file nobody listens on. Not a `UnixListener` bound and dropped: a test running
        // alongside that forks (a PTY's shell) can hold a copy of its fd until the child execs,
        // and until then a connect is accepted.
        let dead = tmp.path().join("dead.sock");
        let _unlistened = bind_unlistened(&dead);
        assert!(dead.exists());
        assert!(matches!(open(&dead, &request(true)), Outcome::Fallback(_)));
        let file = tmp.path().join("file");
        std::fs::write(&file, "x").unwrap();
        assert!(matches!(open(&file, &request(true)), Outcome::Fallback(_)));
    }

    #[tokio::test]
    async fn socket_removed_on_drop_and_stale_file_replaced() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("s.sock");
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
        let (server, _) = serve(&path, Some(Reply::closed()));
        assert_eq!(client(&path, request(true)).await, Outcome::Done(0));
        assert_eq!(server.path(), path);
        drop(server);
        assert!(!path.exists());
        remove_socket(&path);
    }
}
