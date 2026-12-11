//! End-to-end tests for the Claude Code integration (`claude_ide`). Covers the done-when:
//!
//! - the IPC queries (claude_ide-b): a blocking client (`ipc::client::Connection`) against a
//!   headless app on the task socket gets the context (file, language, cursor, selection and its
//!   capped text), editors, diagnostics, terminals (the caller flagged `self`), commands and their
//!   output, a terminal's screen and the environment; many requests share one connection; old
//!   `open` requests still work; log lines are acked, bad requests close the connection
//! - the CLI modes (claude_ide-c, f): a scripted MCP client over a real socket reads the editor
//!   state and `open_file` opens a tab; the prompt hook prints the active file line; outside jed
//!   the hooks print nothing and the tools say "not inside a jed terminal"
//! - the MCP log (claude_ide-d): the Tools row, `→` / `←` lines, sessions, the error badge
//! - nothing is written for discovery (only the tool log), "Claude: New Session", the plugin's
//!   manifests against the CLI, and `claude plugin validate` (skipped without `claude`)
//! - the review tools (claude_ide-e) are tested in `mr_review_tests/claude.rs`
//!
//! The shell tabs here run the fake shell; `claude_ide_new_session_runs_claude_in_a_jed_shell`
//! keeps a real `/bin/sh` because it runs a stand-in `claude` program found on the shell's `PATH`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::app::App;
use crate::buffer::pos::ByteIdx;
use crate::command::Command;
use crate::diagnostics::{Mark, Severity, tests::diag};
use crate::diff_caret::Caret;
use crate::diff_view::Pair;
use crate::group::Tab;
use crate::hex::{HexDoc, HexTab};
use crate::ipc::client::Connection;
use crate::ipc::{LogLine, Query, Reply, Request};
use crate::lsp::ServerId;
use crate::selection::{Selection, Selections};
use crate::shell_tests::{dirs, listening_app, run_in_shell};

const SOURCE: &str = "fn main() {\n    let x = 1;\n}\n";

/// `requests` over one connection, answered while the app runs.
async fn ask(app: &mut App, socket: &Path, requests: Vec<Request>) -> Vec<Reply> {
    let socket = socket.to_path_buf();
    let client = std::thread::spawn(move || {
        let mut conn = Connection::connect(&socket, Some(Duration::from_secs(20))).unwrap();
        requests.iter().map(|r| conn.request(r).unwrap()).collect::<Vec<_>>()
    });
    assert!(app.settle(|_| client.is_finished()).await, "no answer");
    client.join().unwrap()
}

async fn query(app: &mut App, socket: &Path, q: Query) -> Reply {
    ask(app, socket, vec![Request::query(q, None)]).await.remove(0)
}

fn data(reply: &Reply) -> &Value {
    assert_eq!(reply.error, None, "an error answer");
    reply.data.as_ref().expect("a data answer")
}

/// An app with `a.rs` open (through an old-style `open` request).
async fn with_file(text: &str) -> (tempfile::TempDir, App, PathBuf, PathBuf) {
    let (d, root, state) = dirs();
    let (mut app, socket) = listening_app(&root, &state, &d).await;
    let path = root.join("a.rs");
    std::fs::write(&path, text).unwrap();
    let open = Request {
        open: path.clone(),
        ..Request::default()
    };
    let replies = ask(&mut app, &socket, vec![open]).await;
    assert_eq!(replies, vec![Reply::opened()], "an old request is answered as before");
    assert!(
        app.settle(|a| a.active_buffer().is_some_and(|b| b.path == path)).await,
        "the file opens"
    );
    (d, app, socket, path)
}

fn select(app: &mut App, anchor: usize, head: usize) {
    let tab = app.groups.active_group_mut().active_tab_mut().unwrap();
    tab.view.selections = Selections::single(Selection::new(ByteIdx(anchor), ByteIdx(head)));
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_context_reports_file_cursor_and_selection() {
    let (_d, mut app, socket, path) = with_file(SOURCE).await;
    // "let x" on line 2 (bytes 16..21), the head at its end.
    select(&mut app, 16, 21);
    let reply = query(&mut app, &socket, Query::Context).await;
    let editor = &data(&reply)["editor"];
    assert_eq!(editor["path"], path.display().to_string());
    assert_eq!(editor["relative"], "a.rs");
    assert_eq!(editor["language"], "Rust");
    assert_eq!(editor["dirty"], false);
    assert_eq!(editor["cursor"]["line"], 2);
    assert_eq!(editor["cursor"]["col"], 10);
    assert_eq!(editor["selection"]["text"], "let x");
    assert_eq!(editor["selection"]["truncated"], false);
    assert_eq!(editor["selection_count"], 1);
    assert_eq!(editor["ranges"][0]["start"]["col"], 5);
    assert_eq!(editor["ranges"][0]["end"]["col"], 10);
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_context_caps_a_huge_selection_and_its_ranges() {
    let text = "é".repeat(20_000);
    let (_d, mut app, socket, _path) = with_file(&text).await;
    select(&mut app, 0, text.len());
    let reply = query(&mut app, &socket, Query::Context).await;
    let selection = &data(&reply)["editor"]["selection"];
    let shown = selection["text"].as_str().unwrap();
    assert!(
        shown.len() <= 8 * 1024 && shown.len() > 8 * 1024 - 4,
        "{} bytes",
        shown.len()
    );
    assert_eq!(selection["truncated"], true);
    // Many cursors: only a handful of ranges are listed, the count is exact.
    let list: Vec<Selection> = (0..500)
        .map(|i| Selection::new(ByteIdx(i * 2), ByteIdx(i * 2)))
        .collect();
    let tab = app.groups.active_group_mut().active_tab_mut().unwrap();
    tab.view.selections = Selections::new(list, 0);
    let reply = query(&mut app, &socket, Query::Context).await;
    let editor = &data(&reply)["editor"];
    assert_eq!(editor["selection_count"], 500);
    assert_eq!(editor["ranges"].as_array().unwrap().len(), 8);
}

/// A diff tab's caret and selection are reported in the caret's side's text; a hex tab's as
/// byte offsets.
#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_context_reports_a_diff_or_hex_tabs_selection() {
    let (_d, mut app, socket, path) = with_file("fn main() {\n\tlet x = 1;\n}\n").await;
    app.open_diff(path.clone(), Pair::SAVED);
    assert!(
        app.settle(|a| a.group().active_diff().is_some_and(|d| d.doc.is_some()))
            .await,
        "the diff loads"
    );
    let d = app.group_mut().active_diff_mut().unwrap();
    // The left side (On Disk), from after the tab on line 2 to after `}` on line 3.
    d.cursor = d.rows().iter().position(|r| r.left == Some(2)).unwrap();
    d.caret = Caret {
        right: false,
        anchor: (1, 1),
        head: (2, 1),
        col: None,
    };
    let reply = query(&mut app, &socket, Query::Context).await;
    let editor = &data(&reply)["editor"];
    assert_eq!(editor["kind"], "diff");
    assert_eq!(editor["relative"], "a.rs");
    assert_eq!(editor["diff"]["left"], "On Disk");
    assert_eq!(editor["side"], "left");
    assert_eq!(editor["side_title"], "On Disk");
    assert_eq!(editor["read_only"], true);
    assert_eq!(editor["cursor"], json!({"line": 3, "col": 2}));
    assert_eq!(editor["ranges"][0]["start"], json!({"line": 2, "col": 5}));
    assert_eq!(editor["selection"]["text"], "let x = 1;\n}");
    assert_eq!(editor["selection"]["truncated"], false);
    // A renamed file (a review's): the left side is the old path.
    let old = path.with_file_name("old.rs");
    app.group_mut().active_diff_mut().unwrap().left_path = Some(old.clone());
    let reply = query(&mut app, &socket, Query::Context).await;
    let editor = &data(&reply)["editor"];
    assert_eq!(editor["relative"], "old.rs");
    assert_eq!(editor["path"], old.display().to_string());
    // The right side (the buffer) is editable; an empty caret selects nothing.
    let d = app.group_mut().active_diff_mut().unwrap();
    d.caret = Caret {
        right: true,
        anchor: (2, 0),
        head: (2, 0),
        col: None,
    };
    let reply = query(&mut app, &socket, Query::Context).await;
    let editor = &data(&reply)["editor"];
    assert_eq!(
        (&editor["side"], &editor["read_only"]),
        (&json!("right"), &json!(false))
    );
    assert_eq!(editor["relative"], "a.rs", "the right side is the file's path");
    assert_eq!(editor["selection"]["empty"], true);

    let bin = path.with_file_name("b.bin");
    std::fs::write(&bin, [0u8; 32]).unwrap();
    let mut hex = HexTab::new(bin, HexDoc::new(vec![0u8; 32]));
    (hex.anchor, hex.cursor) = (Some(4), 7);
    app.groups.active_group_mut().open_tab(Tab::Hex(Box::new(hex)));
    let reply = query(&mut app, &socket, Query::Context).await;
    let editor = &data(&reply)["editor"];
    assert_eq!(editor["kind"], "hex");
    assert_eq!(editor["cursor"]["offset"], 7);
    assert_eq!(editor["selection"], json!({"empty": false, "start": 4, "end": 8}));

    // A shell active in another group (where `claude` runs): the hex tab the first group shows.
    let first = app.groups.active;
    app.test_execute(Command::SplitRight);
    assert_ne!(app.groups.active, first, "a second group");
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    assert!(
        app.groups.active_group().active_tab().is_none(),
        "a shell is the active tab"
    );
    app.groups.get_mut(first).unwrap().active = 0;
    let reply = query(&mut app, &socket, Query::Context).await;
    assert_eq!(data(&reply)["editor"]["kind"], "text", "the first group's text tab");
    app.groups.get_mut(first).unwrap().active = 1;
    let reply = query(&mut app, &socket, Query::Context).await;
    assert_eq!(data(&reply)["editor"]["kind"], "diff", "the first group's diff tab");
    app.groups.get_mut(first).unwrap().active = 2;
    let reply = query(&mut app, &socket, Query::Context).await;
    assert_eq!(data(&reply)["editor"]["kind"], "hex", "the first group's hex tab");
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_context_without_an_editor_is_null() {
    let (d, root, state) = dirs();
    let (mut app, socket) = listening_app(&root, &state, &d).await;
    let reply = query(&mut app, &socket, Query::Context).await;
    assert!(data(&reply)["editor"].is_null());
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_editors_lists_every_group_tab() {
    let (_d, mut app, socket, path) = with_file(SOURCE).await;
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    let reply = query(&mut app, &socket, Query::Editors).await;
    let groups = data(&reply)["groups"].as_array().unwrap();
    let tabs: Vec<&Value> = groups.iter().flat_map(|g| g["tabs"].as_array().unwrap()).collect();
    let text = tabs.iter().find(|t| t["kind"] == "text").expect("the file's tab");
    assert_eq!(text["path"], path.display().to_string());
    assert_eq!(text["name"], "a.rs");
    assert!(tabs.iter().any(|t| t["kind"] == "shell"), "the shell's tab: {tabs:?}");
    assert_eq!(
        groups
            .iter()
            .filter(|g| g["area"] == "editor" && g["active"] == true)
            .count(),
        1
    );
}

fn marks(app: &mut App, count: usize) {
    let buf = app.active_mut().unwrap().0;
    let list = (0..count)
        .map(|i| {
            let severity = if i == count - 1 {
                Severity::Error
            } else {
                Severity::Hint
            };
            Mark {
                start: ByteIdx(16),
                end: ByteIdx(17),
                server: ServerId::test(1),
                diag: diag(severity, &format!("problem {i}")),
            }
        })
        .collect();
    buf.diagnostics.replace(ServerId::test(1), list);
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_diagnostics_by_path_and_capped_errors_first() {
    let (_d, mut app, socket, path) = with_file(SOURCE).await;
    marks(&mut app, 3);
    let reply = query(&mut app, &socket, Query::Diagnostics { path: None }).await;
    let list = data(&reply)["diagnostics"].as_array().unwrap();
    assert_eq!(list.len(), 3);
    assert_eq!(list[0]["severity"], "error");
    assert_eq!(list[0]["message"], "problem 2");
    assert_eq!((list[0]["line"].clone(), list[0]["col"].clone()), (2.into(), 5.into()));
    assert_eq!(list[0]["path"], path.display().to_string());

    // A relative path names the same file; an unopened one is an error answer.
    let by_path = query(
        &mut app,
        &socket,
        Query::Diagnostics {
            path: Some("a.rs".into()),
        },
    )
    .await;
    assert_eq!(data(&by_path)["count"], 3);
    let missing = query(
        &mut app,
        &socket,
        Query::Diagnostics {
            path: Some("nope.rs".into()),
        },
    )
    .await;
    assert!(missing.error.unwrap().contains("not open"));

    marks(&mut app, 300);
    let reply = query(&mut app, &socket, Query::Diagnostics { path: None }).await;
    let list = data(&reply)["diagnostics"].as_array().unwrap();
    assert_eq!(list.len(), 200);
    assert_eq!(data(&reply)["count"], 300);
    assert_eq!(data(&reply)["truncated"], true);
    assert_eq!(list[0]["severity"], "error", "the cap drops hints first");
}

/// A command in the shell as the integration reports it: `133;B`, `633;E`, output, `133;D`.
fn run_recorded(app: &mut App, command: &str, output: &str, exit: i32) {
    run_in_shell(
        app,
        &format!("printf '\\033]133;B\\007\\033]633;E;{command}\\007{output}\\n\\033]133;D;{exit}\\007'"),
    );
}

fn shell_id(app: &App) -> u64 {
    app.group().active_shell().unwrap().run.id.0
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_terminals_commands_and_output() {
    let (_d, mut app, socket, _path) = with_file(SOURCE).await;
    app.new_shell_in_editor();
    let id = shell_id(&app);
    run_recorded(&mut app, "make test", "boom", 2);
    assert!(
        app.settle(|a| {
            let t = a.group().active_shell().unwrap();
            t.run.commands().iter().any(|c| c.exit == Some(2))
        })
        .await,
        "the command is recorded"
    );

    // Many requests on one connection, answered in order; the caller is another terminal (99).
    let replies = ask(
        &mut app,
        &socket,
        vec![
            Request::query(Query::Terminals, Some(99)),
            Request::query(Query::Terminals, Some(id)),
            Request::query(
                Query::Commands {
                    terminal: None,
                    n: None,
                },
                Some(99),
            ),
            Request::query(
                Query::Commands {
                    terminal: None,
                    n: None,
                },
                Some(id),
            ),
            Request::query(
                Query::Commands {
                    terminal: Some(id),
                    n: Some(1),
                },
                Some(id),
            ),
            Request::query(
                Query::Output {
                    terminal: id,
                    command: 1,
                    max_lines: Some(5),
                },
                None,
            ),
            Request::query(
                Query::Output {
                    terminal: id,
                    command: 77,
                    max_lines: None,
                },
                None,
            ),
            Request::query(
                Query::Commands {
                    terminal: Some(4242),
                    n: None,
                },
                None,
            ),
        ],
    )
    .await;
    let terminal = |r: &Reply, i: usize| data(r)["terminals"][i].clone();
    assert_eq!(terminal(&replies[0], 0)["id"], id);
    assert_eq!(terminal(&replies[0], 0)["kind"], "shell");
    assert_eq!(terminal(&replies[0], 0)["self"], false);
    assert_eq!(terminal(&replies[0], 0)["last_command"]["command"], "make test");
    assert_eq!(terminal(&replies[0], 0)["last_command"]["exit"], 2);
    assert_eq!(terminal(&replies[1], 0)["self"], true);

    let first = &data(&replies[2])["terminals"][0]["commands"][0];
    assert_eq!(first["command"], "make test");
    assert_eq!(first["exit"], 2);
    assert_eq!(first["running"], false);
    assert!(
        data(&replies[3])["terminals"].as_array().unwrap().is_empty(),
        "the caller's own shell is left out"
    );
    assert_eq!(
        data(&replies[4])["terminals"][0]["commands"].as_array().unwrap().len(),
        1
    );

    let out = data(&replies[5]);
    assert!(out["text"].as_str().unwrap().contains("boom"), "{out}");
    assert_eq!(out["running"], false);
    assert!(replies[6].error.as_ref().unwrap().contains("no command 77"));
    assert!(replies[7].error.as_ref().unwrap().contains("no terminal 4242"));
}

/// A terminal's id is its tab's number ("othersh (2)" is 2), not its run id, and shells of
/// different programs never share one; `self` still matches the caller's `JED_TERMINAL` (its run id).
#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_terminal_ids_are_tab_numbers() {
    let (d, mut app, socket, _path) = with_file(SOURCE).await;
    app.new_shell_in_editor();
    // A second program ("othersh", the fake shell under another name) still takes number 2:
    // shells are numbered across programs, so no two terminals share an id.
    let fakesh = app.tasks.shell.clone();
    let other = d.path().join("othersh");
    std::os::unix::fs::symlink(&fakesh, &other).unwrap();
    app.tasks.shell = other;
    app.new_shell_in_editor();
    let second = app.group().active_shell().unwrap();
    assert_eq!((second.number, second.title.as_str()), (2, "othersh (2) ○"));
    app.tasks.shell = fakesh;
    // Close the first ("fakesh"): the next shell takes its number 1 but has run id 3.
    app.group_mut().active = app
        .group()
        .tabs
        .iter()
        .position(|t| matches!(t, Tab::Shell(s) if s.number == 1))
        .unwrap();
    app.test_execute(Command::CloseTab);
    app.new_shell_in_editor();
    let newest = app.group().active_shell().unwrap();
    let (run, number) = (newest.run.id.0, newest.number);
    assert_eq!(newest.title, "fakesh ○");
    assert_ne!(run, number as u64, "the test needs run ids and numbers apart");

    let replies = ask(
        &mut app,
        &socket,
        vec![
            Request::query(Query::Terminals, Some(run)),
            Request::query(Query::Screen { terminal: 1 }, None),
            Request::query(Query::Screen { terminal: 3 }, None),
            Request::query(Query::Editors, None),
            Request::query(Query::Environment, None),
        ],
    )
    .await;
    let list = data(&replies[0])["terminals"].as_array().unwrap().clone();
    let ids: Vec<u64> = list.iter().map(|t| t["id"].as_u64().unwrap()).collect();
    assert_eq!(ids, [1, 2]);
    assert_eq!(list[0]["self"], true, "the newest shell is the caller");
    assert_eq!(list[1]["self"], false);
    assert_eq!(data(&replies[1])["terminal"], 1);
    assert!(replies[2].error.as_ref().unwrap().contains("no terminal 3"));
    let shells: Vec<u64> = data(&replies[3])["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["tabs"].as_array().unwrap().iter())
        .filter_map(|t| t["terminal"].as_u64())
        .collect();
    assert_eq!(shells.iter().copied().max(), Some(2));
    assert!(shells.contains(&1) && shells.contains(&2), "{shells:?}");
    let env: Vec<u64> = data(&replies[4])["shells"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_u64().unwrap())
        .collect();
    assert_eq!(env, [1, 2]);
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_screen_shows_a_terminals_text() {
    let (_d, mut app, socket, _path) = with_file(SOURCE).await;
    app.new_shell_in_editor();
    let id = shell_id(&app);
    run_in_shell(&mut app, "echo marker-$((6*7))");
    assert!(
        app.settle(|a| {
            let t = a.group().active_shell().unwrap();
            t.run.screen().screen().contents().contains("marker-42")
        })
        .await
    );
    let reply = query(&mut app, &socket, Query::Screen { terminal: id }).await;
    assert!(data(&reply)["text"].as_str().unwrap().contains("marker-42"));
    assert!(data(&reply)["rows"].as_u64().unwrap() > 0);
    let gone = query(&mut app, &socket, Query::Screen { terminal: 4242 }).await;
    assert!(gone.error.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_environment_lists_workspace_files_and_shells() {
    let (_d, mut app, socket, _path) = with_file(SOURCE).await;
    app.new_shell_in_editor();
    let reply = query(&mut app, &socket, Query::Environment).await;
    let env = data(&reply);
    assert_eq!(env["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(env["workspace"][0], app.workspace.root.display().to_string());
    assert_eq!(env["open_files"][0], "a.rs");
    assert_eq!(env["shells"].as_array().unwrap().len(), 1);
    assert!(env["task_environment"]["name"].is_null());
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_open_query_opens_a_file_and_log_lines_are_acked() {
    let (_d, mut app, socket, _path) = with_file(SOURCE).await;
    let other = app.workspace.root.join("b.rs");
    std::fs::write(&other, "// b\nfn b() {}\n").unwrap();
    let replies = ask(
        &mut app,
        &socket,
        vec![
            Request::query(
                Query::Open {
                    path: other.clone(),
                    line: Some(2),
                    col: Some(4),
                },
                None,
            ),
            Request {
                log: Some(LogLine {
                    dir: "in".into(),
                    msg: serde_json::json!({"method": "initialize"}),
                    ms: None,
                }),
                ..Request::default()
            },
            Request::query(
                Query::Open {
                    path: "relative.rs".into(),
                    line: None,
                    col: None,
                },
                None,
            ),
        ],
    )
    .await;
    assert_eq!(replies[0], Reply::opened());
    assert_eq!(replies[1], Reply::default());
    assert!(replies[2].error.is_some());
    assert!(app.settle(|a| a.active_buffer().is_some_and(|b| b.path == other)).await);
    let cursor = app.active_buffer().map(|_| {
        app.groups
            .active_group()
            .active_tab()
            .unwrap()
            .view
            .selections
            .primary()
            .head
    });
    assert_eq!(cursor, Some(ByteIdx(8)), "line 2, column 4");
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_a_request_asking_for_nothing_closes_the_connection() {
    let (d, root, state) = dirs();
    let (mut app, socket) = listening_app(&root, &state, &d).await;
    let client = std::thread::spawn(move || {
        let mut conn = Connection::connect(&socket, Some(Duration::from_secs(20))).unwrap();
        conn.request(&Request {
            wait: true,
            ..Request::default()
        })
    });
    assert!(app.settle(|_| client.is_finished()).await);
    assert!(client.join().unwrap().is_err());
}

/// Raw lines over one connection: reads every reply line until the server closes it.
async fn raw(app: &mut App, socket: &Path, lines: Vec<Vec<u8>>) -> Vec<String> {
    use std::io::{BufRead, BufReader, Write};
    let socket = socket.to_path_buf();
    let client = std::thread::spawn(move || {
        let stream = std::os::unix::net::UnixStream::connect(&socket).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut writer = stream.try_clone().unwrap();
        // A write may fail once the server has closed the connection on a bad line.
        for l in &lines {
            let _ = writer.write_all(l);
        }
        // Hang up the write side, as a client that is done does.
        let _ = writer.shutdown(std::net::Shutdown::Write);
        BufReader::new(stream).lines().map_while(Result::ok).collect::<Vec<_>>()
    });
    assert!(
        app.settle(|_| client.is_finished()).await,
        "the server never closed the connection"
    );
    client.join().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_bad_lines_end_the_connection_after_the_good_ones() {
    let (_d, mut app, socket, _path) = with_file(SOURCE).await;
    let ctx = b"{\"query\":{\"type\":\"context\"}}\n".to_vec();
    // Malformed JSON mid-connection: the first request is answered, the rest is dropped.
    let got = raw(
        &mut app,
        &socket,
        vec![ctx.clone(), b"not json\n".to_vec(), ctx.clone()],
    )
    .await;
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains("\"editor\""));
    // An unknown query type does not decode: closed with no answer, nothing hangs.
    let got = raw(&mut app, &socket, vec![b"{\"query\":{\"type\":\"nope\"}}\n".to_vec()]).await;
    assert!(got.is_empty(), "{got:?}");
    // A line over the 64 KB cap (no newline within it) ends the connection.
    let mut big = b"{\"log\":{\"dir\":\"in\",\"msg\":\"".to_vec();
    big.extend(std::iter::repeat_n(b'x', 70 * 1024));
    big.extend_from_slice(b"\"}}\n");
    let got = raw(&mut app, &socket, vec![big]).await;
    assert!(got.is_empty(), "{got:?}");
    // A client that sends half a line and hangs up is just dropped, and the server still serves.
    let got = raw(&mut app, &socket, vec![b"{\"query\":".to_vec()]).await;
    assert!(got.is_empty());
    let reply = query(&mut app, &socket, Query::Context).await;
    assert!(data(&reply)["editor"].is_object());
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_diagnostics_path_filters_to_one_file() {
    let (_d, mut app, socket, _path) = with_file(SOURCE).await;
    marks(&mut app, 2);
    let other = app.workspace.root.join("b.rs");
    std::fs::write(&other, SOURCE).unwrap();
    let open = Request {
        open: other.clone(),
        ..Request::default()
    };
    ask(&mut app, &socket, vec![open]).await;
    assert!(app.settle(|a| a.active_buffer().is_some_and(|b| b.path == other)).await);
    marks(&mut app, 1);
    let all = query(&mut app, &socket, Query::Diagnostics { path: None }).await;
    assert_eq!(data(&all)["count"], 3);
    let one = query(
        &mut app,
        &socket,
        Query::Diagnostics {
            path: Some(other.clone()),
        },
    )
    .await;
    assert_eq!(data(&one)["count"], 1);
    assert_eq!(data(&one)["diagnostics"][0]["path"], other.display().to_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_output_of_a_running_command_and_line_caps() {
    let (_d, mut app, socket, _path) = with_file(SOURCE).await;
    app.new_shell_in_editor();
    let id = shell_id(&app);
    // A finished command with 30 lines of output, then one that has started and not ended.
    let lines = (1..=30).map(|i| format!("L{i}")).collect::<Vec<_>>().join("\\n");
    run_recorded(&mut app, "seq 30", &lines, 0);
    assert!(
        app.settle(|a| a
            .group()
            .active_shell()
            .unwrap()
            .run
            .commands()
            .iter()
            .any(|c| c.exit == Some(0)))
            .await
    );
    run_in_shell(&mut app, "printf '\\033]133;B\\007\\033]633;E;sleep 99\\007partial\\n'");
    assert!(
        app.settle(|a| a
            .group()
            .active_shell()
            .unwrap()
            .run
            .commands()
            .iter()
            .any(|c| c.exit.is_none()))
            .await
    );
    let ask_output = |command, max_lines| {
        Request::query(
            Query::Output {
                terminal: id,
                command,
                max_lines,
            },
            None,
        )
    };
    let replies = ask(
        &mut app,
        &socket,
        vec![
            ask_output(1, Some(5)),
            ask_output(1, Some(0)),
            ask_output(1, Some(1_000_000)),
            ask_output(2, None),
        ],
    )
    .await;
    let five = data(&replies[0]);
    assert_eq!(five["truncated"], true);
    let text = five["text"].as_str().unwrap();
    assert!(text.contains("L30") && !text.contains("L20"), "{text}");
    assert!(text.lines().count() <= 5);
    // 0 clamps up to one line; a huge request clamps down but still returns everything here.
    assert_eq!(data(&replies[1])["text"].as_str().unwrap().lines().count(), 1);
    let all = data(&replies[2]);
    assert!(all["text"].as_str().unwrap().contains("L1\n"), "{all}");
    assert_eq!(all["truncated"], false);
    let running = data(&replies[3]);
    assert_eq!(running["running"], true);
    assert!(running["text"].as_str().unwrap().contains("partial"));
}

/// The CLI modes (claude_ide-c) against a real headless app: the MCP server and both hooks
/// over a real `claude::Socket`, with the terminal number in the environment value.
#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_cli_modes_over_a_real_socket() {
    use crate::claude::{self, HookKind, Socket};
    let (_d, mut app, socket, _path) = with_file(SOURCE).await;
    select(&mut app, 16, 21);
    let worker = std::thread::spawn(move || {
        let mut jed = Socket::new(Some(socket.into_os_string()), Some("99".into()));
        let out = claude::tests::run_mcp(
            &[
                serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
                claude::tests::call(2, "get_active_editor", serde_json::json!({})),
                claude::tests::call(3, "get_environment", serde_json::json!({})),
            ],
            &mut jed,
        );
        let start = claude::hook_text(HookKind::SessionStart, &mut jed);
        let prompt = claude::hook_text(HookKind::Prompt, &mut jed);
        (out, start, prompt)
    });
    assert!(app.settle(|_| worker.is_finished()).await, "no answer");
    let (out, start, prompt) = worker.join().unwrap();
    assert_eq!(out[0]["result"]["serverInfo"]["name"], "jed");
    let editor: Value = serde_json::from_str(out[1]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(editor["editor"]["relative"], "a.rs");
    assert_eq!(out[2]["result"]["isError"], false);
    assert!(start.contains("Workspace:") && start.contains("a.rs"), "{start}");
    assert!(prompt.starts_with("Active file: a.rs:2:10"), "{prompt}");
}

// ---- claude_ide-d: the MCP log in the Tools view ----

fn log_request(dir: &str, msg: Value, ms: Option<u64>, pid: u32) -> Request {
    Request {
        log: Some(LogLine {
            dir: dir.into(),
            msg,
            ms,
        }),
        pid: Some(pid),
        ..Request::default()
    }
}

/// A logging session shows as a Tools row with its count, its requests and responses as
/// `→` / `←` lines (a JSON-RPC error raising the badge), and it drops when the client leaves.
#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_mcp_log_rows_lines_badge_and_disconnect() {
    use crate::logs::{Level, Tool};
    use crate::tools_view::RowKey;
    let (_d, mut app, socket, _path) = with_file(SOURCE).await;
    assert!(
        !app.tools_rows().iter().any(|r| r.key() == RowKey::Claude),
        "no row before a session"
    );
    let (leave_tx, leave_rx) = std::sync::mpsc::channel::<()>();
    let (sent_tx, sent_rx) = std::sync::mpsc::channel::<()>();
    let client = std::thread::spawn(move || {
        let mut conn = Connection::connect(&socket, Some(Duration::from_secs(20))).unwrap();
        let init = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"clientInfo": {"name": "claude-code", "version": "2.1"}}});
        let call = serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {"name": "get_command_output", "arguments": {"terminal": 2, "command": 14}}});
        let text = (0..182).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
        let result = serde_json::json!({"jsonrpc": "2.0", "id": 2,
            "result": {"content": [{"type": "text", "text": text}], "isError": false}});
        let bad =
            serde_json::json!({"jsonrpc": "2.0", "id": 3, "error": {"code": -32601, "message": "unknown method"}});
        for r in [
            log_request("in", init, None, 4242),
            log_request("in", call, None, 4242),
            log_request("out", result, Some(2), 4242),
            log_request("out", bad, Some(0), 4242),
            log_request("hook", Value::String("prompt → 3 lines".into()), None, 4243),
        ] {
            conn.request(&r).unwrap();
        }
        sent_tx.send(()).unwrap();
        let _ = leave_rx.recv();
    });
    assert!(app.settle(|_| sent_rx.try_recv().is_ok()).await);
    assert_eq!(app.claude_sessions(), 1);
    let rows = app.tools_rows();
    let row = rows.iter().find(|r| r.key() == RowKey::Claude).expect("a claude row");
    assert_eq!(row.errors(), 1, "the JSON-RPC error counts on the badge");
    assert_eq!(row.tool(), Some(Tool::Claude));
    let texts = app.logs.texts(&Tool::Claude);
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("[mcp 4242] connected"), "{texts:?}");
    assert!(has("→ [mcp 4242] initialize"), "{texts:?}");
    assert!(has("client claude-code 2.1"), "{texts:?}");
    assert!(has("→ [mcp 4242] get_command_output terminal 2"), "{texts:?}");
    assert!(has("← [mcp 4242] 182 lines, 1.") && has(", 2 ms"), "{texts:?}");
    assert!(has("← [mcp 4242] error -32601: unknown method"), "{texts:?}");
    assert!(has("[hook 4243] prompt → 3 lines"), "{texts:?}");
    let errors = app
        .logs
        .lines(&Tool::Claude)
        .into_iter()
        .filter(|l| l.level == Level::Error)
        .count();
    assert_eq!(errors, 1);
    // Enter on the row opens its log tab.
    app.test_execute(crate::command::Command::ShowTools);
    let i = rows.iter().position(|r| r.key() == RowKey::Claude).unwrap();
    app.tools_view.select(&rows, i);
    app.press(crossterm::event::KeyCode::Enter, crossterm::event::KeyModifiers::NONE);
    assert!(
        app.active_buffer()
            .is_some_and(|b| b.log.as_ref().is_some_and(|l| l.tool == Tool::Claude))
    );
    // The client leaves: the session is gone, the log notes it, the row stays with its log.
    leave_tx.send(()).unwrap();
    assert!(app.settle(|a| a.claude_sessions() == 0).await, "session still counted");
    client.join().unwrap();
    assert!(
        app.logs
            .texts(&Tool::Claude)
            .iter()
            .any(|t| t.contains("[mcp 4242] disconnected"))
    );
    assert!(app.tools_rows().iter().any(|r| r.key() == RowKey::Claude));
}

/// The real `jed claude mcp` and hook code over a real socket log through to the MCP log.
#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_mcp_log_from_the_real_client_and_hooks() {
    use crate::claude::{self, HookKind, Socket};
    use crate::logs::Tool;
    let (_d, mut app, socket, _path) = with_file(SOURCE).await;
    let worker = std::thread::spawn(move || {
        let mut jed = Socket::new(Some(socket.into_os_string()), Some("99".into()));
        claude::tests::run_mcp(
            &[
                serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
                claude::tests::call(2, "get_environment", serde_json::json!({})),
            ],
            &mut jed,
        );
        claude::hook_text(HookKind::SessionStart, &mut jed);
    });
    assert!(app.settle(|_| worker.is_finished()).await);
    worker.join().unwrap();
    assert!(
        app.settle(|a| a.claude_sessions() == 0 && a.logs.texts(&Tool::Claude).len() > 6)
            .await
    );
    let texts = app.logs.texts(&Tool::Claude);
    let pid = std::process::id();
    let any = |f: &dyn Fn(&String) -> bool| texts.iter().any(f);
    assert!(any(&|t| *t == format!("→ [mcp {pid}] tools/list")), "{texts:?}");
    assert!(any(&|t| *t == format!("→ [mcp {pid}] get_environment")), "{texts:?}");
    assert!(
        any(&|t| t.starts_with(&format!("← [mcp {pid}]")) && t.contains(" ms")),
        "{texts:?}"
    );
    assert!(
        any(&|t| t.starts_with(&format!("[hook {pid}] session-start → "))),
        "{texts:?}"
    );
    assert_eq!(app.logs.errors(&Tool::Claude), 0);
}

#[test]
fn claude_ide_mcp_log_file_stem() {
    assert_eq!(crate::logs::Tool::Claude.file_stem().as_deref(), Some("claude-mcp"));
    assert_eq!(crate::logs::Tool::Claude.name(), "claude (mcp)");
}

/// Hook-only and odd connections never count as sessions, two sessions count separately, a
/// client's `closed` line only ever ends its own session, and hostile text can't forge lines.
#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_mcp_log_sessions_are_per_connection_and_text_is_clean() {
    use crate::logs::{Level, Tool};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};
    let (_d, mut app, socket, _path) = with_file(SOURCE).await;
    // A hook connection (and one with an unknown direction): no session, no row.
    let hook = vec![
        log_request("hook", Value::String("prompt → 0 lines".into()), None, 7),
        log_request("weird", Value::Null, None, 7),
    ];
    ask(&mut app, &socket, hook).await;
    assert_eq!(app.claude_sessions(), 0);
    assert!(
        app.logs
            .texts(&Tool::Claude)
            .iter()
            .any(|t| t.contains("[hook 7] prompt"))
    );
    assert!(!app.logs.texts(&Tool::Claude).iter().any(|t| t.contains("connected")));

    let stage = Arc::new(AtomicU32::new(0));
    let go = Arc::new(AtomicU32::new(0));
    let (stage2, go2) = (stage.clone(), go.clone());
    let client = std::thread::spawn(move || {
        let connect = || Connection::connect(&socket, Some(Duration::from_secs(20))).unwrap();
        let (mut a, mut b, mut c) = (connect(), connect(), connect());
        let init = serde_json::json!({"method": "initialize", "params": {"clientInfo": {"name": "evil\n→ [mcp 9] forged", "version": "1\r\x1b[2J"}}});
        a.request(&log_request("in", init, None, 1)).unwrap();
        b.request(&log_request("in", serde_json::json!("junk"), None, 2))
            .unwrap();
        let huge = serde_json::json!({"result": {"content": [{"text": "x".repeat(60_000)}]}});
        b.request(&log_request("out", huge, None, 2)).unwrap();
        let hostile = serde_json::json!({"error": {"code": 1, "message": "bad\n← [mcp 9] 1 lines, 1 B"}});
        b.request(&log_request("out", hostile, None, 2)).unwrap();
        // C was never a session, and claims to end A's: honoured for no one.
        c.request(&log_request("closed", Value::Null, None, 1)).unwrap();
        c.request(&log_request(
            "hook",
            Value::String("x\n→ [mcp 9] forged".into()),
            None,
            3,
        ))
        .unwrap();
        stage2.store(1, Ordering::SeqCst);
        while go2.load(Ordering::SeqCst) < 1 {
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(b);
        while go2.load(Ordering::SeqCst) < 2 {
            std::thread::sleep(Duration::from_millis(5));
        }
        drop((a, c));
    });
    assert!(app.settle(|_| stage.load(Ordering::SeqCst) >= 1).await);
    assert_eq!(app.claude_sessions(), 2, "A and B, not C");
    let lines = app.logs.lines(&Tool::Claude);
    assert!(
        !lines.iter().any(|l| l.text.contains('\u{1b}') || l.text.contains('\r')),
        "control characters"
    );
    assert!(
        !lines
            .iter()
            .any(|l| l.text.starts_with("→ [mcp 9]") || l.text.starts_with("← [mcp 9]")),
        "a forged line"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.level == Level::Warn && l.text.starts_with("→ [mcp 2] unreadable"))
    );
    assert!(
        lines.iter().all(|l| l.text.len() <= crate::logs::MAX_LINE + 64),
        "a cut response"
    );
    assert!(lines.iter().any(|l| l.text.starts_with("← [mcp 2] 1 lines, 58.6 KB")));
    assert_eq!(app.logs.errors(&Tool::Claude), 1, "only the error response");
    go.store(1, Ordering::SeqCst);
    assert!(app.settle(|a| a.claude_sessions() == 1).await, "B left, A stays");
    go.store(2, Ordering::SeqCst);
    assert!(app.settle(|a| a.claude_sessions() == 0).await);
    client.join().unwrap();
}

// ---- claude_ide-f: the plugin and the done-when ----

/// Every file under `dir`, relative, sorted.
fn tree(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, base, out);
            } else {
                out.push(path.strip_prefix(base).unwrap().to_path_buf());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// A whole session (handshake, tools, both hooks, `open_file`) leaves no file behind for
/// discovery: the only new files are tool logs under the state directory.
#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_a_session_writes_nothing_for_discovery_and_open_file_opens_a_tab() {
    use crate::claude::{self, HookKind, Socket};
    let (d, mut app, socket, _path) = with_file(SOURCE).await;
    let other = app.workspace.root.join("b.rs");
    std::fs::write(&other, "// b\n").unwrap();
    let before = tree(d.path());
    let target = other.clone();
    let worker = std::thread::spawn(move || {
        let mut jed = Socket::new(Some(socket.into_os_string()), None);
        let out = claude::tests::run_mcp(
            &[
                serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
                serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
                claude::tests::call(3, "list_terminals", serde_json::json!({})),
                claude::tests::call(4, "open_file", serde_json::json!({"path": target, "line": 1})),
            ],
            &mut jed,
        );
        let hooks = (
            claude::hook_text(HookKind::SessionStart, &mut jed),
            claude::hook_text(HookKind::Prompt, &mut jed),
        );
        (out, hooks)
    });
    assert!(app.settle(|_| worker.is_finished()).await, "no answer");
    let (out, (start, prompt)) = worker.join().unwrap();
    assert_eq!(out[3]["result"]["isError"], false, "{out:?}");
    assert!(!start.is_empty() && !prompt.is_empty());
    assert!(app.settle(|a| a.active_buffer().is_some_and(|b| b.path == other)).await);
    // Let late writes land: the longest timer after these steps is the tool logs' 500 ms flush.
    let _ = crate::milestone9_tests::settle_for(&mut app, 1, |_| false).await;
    let new: Vec<_> = tree(d.path()).into_iter().filter(|f| !before.contains(f)).collect();
    for file in &new {
        assert!(
            file.starts_with("state/logs/tools"),
            "{} written outside the tool logs: {new:?}",
            file.display()
        );
    }
}

/// Outside jed (no `JED_IPC`, or a socket nobody listens on) the hooks print nothing and the
/// tools answer an error result.
#[test]
fn claude_ide_outside_jed_hooks_are_silent_and_tools_report_it() {
    use crate::claude::{self, HookKind, Socket};
    let dead = tempfile::tempdir().unwrap().path().join("gone.sock");
    for socket in [None, Some(dead.into_os_string())] {
        let mut jed = Socket::new(socket, None);
        assert_eq!(claude::hook_text(HookKind::SessionStart, &mut jed), "");
        assert_eq!(claude::hook_text(HookKind::Prompt, &mut jed), "");
        let out = claude::tests::run_mcp(
            &[claude::tests::call(1, "get_active_editor", serde_json::json!({}))],
            &mut jed,
        );
        assert_eq!(out[0]["result"]["isError"], true);
        assert!(
            out[0]["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("not inside a jed")
        );
    }
}

/// "Claude: New Session" opens a shell that runs `claude` at its prompt, with `JED_IPC` and
/// `JED_TERMINAL` set as in any shell (a stand-in `claude` on the `PATH`, never the real one).
#[tokio::test(flavor = "multi_thread")]
async fn claude_ide_new_session_runs_claude_in_a_jed_shell() {
    use crate::command::Command;
    use std::os::unix::fs::PermissionsExt;
    let (d, root, state) = dirs();
    let (mut app, _socket) = listening_app(&root, &state, &d).await;
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let fake = bin.join("claude");
    std::fs::write(
        &fake,
        "#!/bin/sh\ntest -S \"$JED_IPC\" && echo FAKE_CLAUDE_SOCKET_OK term=$JED_TERMINAL\n",
    )
    .unwrap();
    let wrapper = bin.join("wrapper");
    std::fs::write(
        &wrapper,
        format!("#!/bin/sh\nPATH={}:$PATH exec /bin/sh\n", bin.display()),
    )
    .unwrap();
    for f in [&fake, &wrapper] {
        std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // A real shell on purpose: the fake never forks, and this runs a program off the `PATH`.
    app.tasks.shell = wrapper;
    assert_eq!(Command::ClaudeNewSession.name(), "claude.newSession");
    assert_eq!(Command::ClaudeNewSession.title(), "Claude: New Session");
    assert!(Command::all().contains(&Command::ClaudeNewSession));
    app.test_execute(Command::ClaudeNewSession);
    let seen = |a: &App| {
        a.groups.shell_tabs().chain(a.terminals.shell_tabs()).any(|s| {
            s.run
                .screen()
                .screen()
                .contents()
                .contains("FAKE_CLAUDE_SOCKET_OK term=")
        })
    };
    assert!(app.settle(seen).await, "the shell never ran claude");
}

fn plugin_file(rel: &str) -> Value {
    let path = crate::test_util::repo_root().join(rel);
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{rel}: {e}")))
        .unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The `jed claude ...` words of a plugin command, as `parse_cli` sees them.
fn cli_of(command: &str) -> crate::claude::Cli {
    let words: Vec<String> = command.split_whitespace().map(String::from).collect();
    assert_eq!(&words[..2], ["jed", "claude"], "{command}");
    crate::claude::parse_cli(&words[2..]).unwrap_or_else(|e| panic!("{command}: {e}"))
}

/// The plugin's manifests are valid JSON and name subcommands the CLI has.
#[test]
fn claude_ide_manifests_match_the_cli() {
    use crate::claude::{Cli, HookKind};
    let plugin = plugin_file("claude-plugin/.claude-plugin/plugin.json");
    assert_eq!(plugin["name"], "jed");
    let mcp = plugin_file("claude-plugin/.mcp.json");
    let server = &mcp["mcpServers"]["jed"];
    assert_eq!(server["command"], "jed");
    let args: Vec<&str> = server["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    assert_eq!(cli_of(&format!("jed {}", args.join(" "))), Cli::Mcp);
    let hooks = plugin_file("claude-plugin/hooks/hooks.json");
    let command = |event: &str| {
        let list = hooks["hooks"][event]
            .as_array()
            .unwrap_or_else(|| panic!("no {event} hook"));
        assert_eq!(list.len(), 1);
        let inner = list[0]["hooks"].as_array().unwrap();
        assert_eq!(inner.len(), 1);
        assert_eq!(inner[0]["type"], "command");
        inner[0]["command"].as_str().unwrap().to_string()
    };
    assert_eq!(cli_of(&command("SessionStart")), Cli::Hook(HookKind::SessionStart));
    assert_eq!(cli_of(&command("UserPromptSubmit")), Cli::Hook(HookKind::Prompt));
    assert_eq!(hooks["hooks"].as_object().unwrap().len(), 2);
    let market = plugin_file(".claude-plugin/marketplace.json");
    let entry = &market["plugins"][0];
    assert_eq!(entry["name"], plugin["name"]);
    assert_eq!(entry["source"], "./claude-plugin");
}

/// With the real `claude` CLI: it accepts both manifests (`claude plugin validate`, local and
/// free, with a scratch config directory). Never runs a prompt. Skipped when `claude` is absent.
#[test]
fn claude_ide_real_claude_validates_the_plugin() {
    let config = tempfile::tempdir().unwrap();
    let root = crate::test_util::repo_root();
    for target in ["claude-plugin", "."] {
        let out = match std::process::Command::new("claude")
            .args(["plugin", "validate", target])
            .current_dir(root)
            .env("CLAUDE_CONFIG_DIR", config.path())
            .output()
        {
            Ok(out) => out,
            Err(e) => {
                eprintln!("SKIPPED claude_ide_real_claude_validates_the_plugin: no `claude` ({e})");
                return;
            }
        };
        let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        if text.contains("unknown command") {
            eprintln!("SKIPPED claude_ide_real_claude_validates_the_plugin: no `plugin validate` in this claude");
            return;
        }
        assert!(out.status.success(), "claude plugin validate {target}: {text}");
    }
}
