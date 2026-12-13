//! End-to-end tests for the "Language features" task's subtasks, through the fake language
//! server. Covers lang-a (go to symbol in file, `@`):
//!
//! - `lang_go_to_symbol_lists_a_symbol_tree_with_containers`: both answer shapes
//!   (`DocumentSymbol[]` tree, `SymbolInformation[]`) as rows with icon, name and container;
//!   typing filters
//! - `lang_go_to_symbol_previews_moves_and_esc_restores`: moving the selection scrolls the
//!   editor without moving the cursor, Esc puts the scroll back
//! - `lang_go_to_symbol_enter_jumps_and_back_returns`: Enter moves the cursor, NavBack returns
//! - `lang_go_to_symbol_typed_at_sign_and_leaving_the_mode`: `@` typed in quick open, the
//!   no-match hint, deleting back to files restores the scroll
//! - `lang_go_to_symbol_short_jump_is_recorded_by_accept`: a jump under `MIN_LINES` still goes back
//! - `lang_go_to_symbol_answer_for_an_edited_buffer_is_dropped`: a stale answer is ignored
//! - `lang_go_to_symbol_without_a_server_or_support_says_so`: a text file, a server without
//!   `documentSymbol`
//!
//! and lang-b (go to symbol in workspace, `#`):
//!
//! - `lang_workspace_symbols_list_both_shapes_with_the_file`: `SymbolInformation` and
//!   `WorkspaceSymbol` rows with icon, name, container and the relative file; Enter opens the
//!   file at the symbol (or just opens it without a range) and NavBack returns
//! - `lang_workspace_symbols_rerequest_after_the_debounce_and_cancel_the_older`: typing sends
//!   one request per rest, the older is cancelled, only the latest answer is shown
//! - `lang_workspace_symbols_hints`: loading, no provider (a server without the capability), no matches
//! - `lang_workspace_symbols_failure_and_retry`: a cancelled / content-modified answer is asked again
//!   after the debounce; a real error shows "Workspace symbols failed"

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::app::App;
use crate::command::{Command, PaletteCommand as P};
use crate::lsp::fake::{FakeLauncher, FakeOptions};
use crate::milestone9_tests::{open_app, open_synced, project};
use crate::palette::Mode;

fn rng(a: u32, b: u32, c: u32, d: u32) -> Value {
    json!({"start": {"line": a, "character": b}, "end": {"line": c, "character": d}})
}

/// 120 lines: `int f<N>() {}`.
fn long_file() -> String {
    (0..120).map(|i| format!("int f{i}() {{}}\n")).collect()
}

struct Env {
    _dir: tempfile::TempDir,
    app: App,
    fake: Arc<FakeLauncher>,
    root: std::path::PathBuf,
}

async fn env(options: FakeOptions) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let root = project(
        dir.path(),
        &[("a.cpp", &long_file()), ("b.cpp", &long_file()), ("n.txt", "plain\n")],
    );
    let fake = FakeLauncher::new(FakeOptions { utf8: true, ..options });
    let mut app = open_app(&root, fake.clone());
    open_synced(&mut app, &fake, &root.join("a.cpp")).await;
    let view = &mut app.group_mut().active_tab_mut().unwrap().view;
    (view.height, view.width) = (10, 80);
    Env {
        _dir: dir,
        app,
        fake,
        root,
    }
}

/// The tree answer: `Shape` (line 20) holding `area` (line 30), and `main` (line 90).
fn tree() -> Value {
    json!([
        {"name": "Shape", "kind": 23, "range": rng(20, 0, 40, 1), "selectionRange": rng(20, 4, 20, 9),
         "children": [{"name": "area", "kind": 6, "range": rng(30, 0, 32, 1), "selectionRange": rng(30, 4, 30, 8)}]},
        {"name": "main", "kind": 12, "range": rng(90, 0, 95, 1), "selectionRange": rng(90, 4, 90, 8)}
    ])
}

fn rows(app: &App) -> Vec<(String, String)> {
    let p = app.palette.as_ref().unwrap();
    p.rows.iter().map(|r| (r.label.clone(), r.detail.clone())).collect()
}

async fn open_symbols(e: &mut Env, count: usize) {
    e.app.test_execute(Command::GoToSymbol);
    assert!(
        e.app
            .settle(|a| a.palette.as_ref().is_some_and(|p| p.rows.len() == count))
            .await,
        "rows: {:?}",
        e.app.palette.as_ref().map(|p| (p.rows.len(), p.hint.clone()))
    );
}

fn top(app: &App) -> usize {
    app.group().active_tab().unwrap().view.top_line()
}

fn cursor(app: &App) -> usize {
    app.group().active_tab().unwrap().view.selections.primary().head.0
}

fn line_start(app: &App, line: usize) -> usize {
    let tab = app.group().active_tab().unwrap();
    crate::buffer::pos::line_start(&app.buffers.get(tab.buffer).unwrap().rope, line).0
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_go_to_symbol_lists_a_symbol_tree_with_containers() {
    let mut e = env(FakeOptions::default()).await;
    e.fake.respond("textDocument/documentSymbol", tree());
    open_symbols(&mut e, 3).await;
    assert_eq!(e.app.palette.as_ref().unwrap().mode(), Mode::Symbols);
    assert_eq!(
        rows(&e.app),
        [
            ("Shape".to_string(), String::new()),
            ("area".to_string(), "Shape".to_string()),
            ("main".to_string(), String::new())
        ]
    );
    let icons: Vec<char> = e
        .app
        .palette
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .map(|r| r.icon.unwrap().0)
        .collect();
    assert_eq!(icons, ['S', 'm', 'f'], "struct, method, function");
    assert_eq!(e.fake.requests("textDocument/documentSymbol").len(), 1);

    // Typing filters locally (no new request).
    e.app.type_text("mai");
    assert_eq!(rows(&e.app), [("main".to_string(), String::new())]);
    assert_eq!(e.fake.requests("textDocument/documentSymbol").len(), 1);

    // The other shape.
    e.app.test_execute(Command::Palette(P::Close));
    let uri = crate::lsp::uri::from_path(&e.root.join("a.cpp"));
    let loc = |a, b, c, d| json!({"uri": uri.as_str(), "range": rng(a, b, c, d)});
    e.fake.respond(
        "textDocument/documentSymbol",
        json!([
            {"name": "Shape", "kind": 23, "location": loc(20, 0, 40, 1)},
            {"name": "area", "kind": 6, "containerName": "Shape", "location": loc(30, 4, 32, 1)},
            {"name": "main", "kind": 12, "location": loc(90, 0, 95, 1)}
        ]),
    );
    open_symbols(&mut e, 3).await;
    assert_eq!(rows(&e.app)[1], ("area".to_string(), "Shape".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_go_to_symbol_previews_moves_and_esc_restores() {
    let mut e = env(FakeOptions::default()).await;
    e.fake.respond("textDocument/documentSymbol", tree());
    let (before_cursor, before_top) = (cursor(&e.app), top(&e.app));
    open_symbols(&mut e, 3).await;
    // The first row (line 20) is off screen: the preview scrolls there, the cursor stays.
    assert!(
        top(&e.app) > before_top,
        "previewed the first symbol: top {}",
        top(&e.app)
    );
    e.app.test_execute(Command::Palette(P::Next));
    e.app.test_execute(Command::Palette(P::Next));
    let t = top(&e.app);
    assert!((85..=90).contains(&t), "main (line 90) is in view from top {t}");
    assert_eq!(cursor(&e.app), before_cursor, "the cursor didn't move");
    e.app.test_execute(Command::Palette(P::Close));
    assert!(e.app.palette.is_none());
    assert_eq!(
        (top(&e.app), cursor(&e.app)),
        (before_top, before_cursor),
        "Esc restores"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_go_to_symbol_enter_jumps_and_back_returns() {
    let mut e = env(FakeOptions::default()).await;
    e.fake.respond("textDocument/documentSymbol", tree());
    let start = cursor(&e.app);
    open_symbols(&mut e, 3).await;
    e.app.test_execute(Command::Palette(P::Next));
    e.app.test_execute(Command::Palette(P::Accept));
    assert!(e.app.palette.is_none());
    // `area` starts at column 4 of line 30.
    assert_eq!(cursor(&e.app), line_start(&e.app, 30) + 4);
    e.app.test_execute(Command::NavBack);
    assert_eq!(cursor(&e.app), start, "back returns to where the jump began");
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_go_to_symbol_without_a_server_or_support_says_so() {
    // A file with no language server.
    let mut e = env(FakeOptions::default()).await;
    let n: &Path = &e.root.join("n.txt");
    crate::milestone9_tests::open(&mut e.app, n);
    e.app.test_execute(Command::GoToSymbol);
    let p = e.app.palette.as_ref().unwrap();
    assert!(p.rows.is_empty());
    assert_eq!(p.hint.as_deref(), Some("No symbol information for this file"));

    // A server without documentSymbol.
    let mut e = env(FakeOptions {
        no_symbols: true,
        ..Default::default()
    })
    .await;
    e.app.test_execute(Command::GoToSymbol);
    let p = e.app.palette.as_ref().unwrap();
    assert!(p.rows.is_empty());
    assert_eq!(p.hint.as_deref(), Some("No symbol information for this file"));
    assert!(e.fake.requests("textDocument/documentSymbol").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_go_to_symbol_typed_at_sign_and_leaving_the_mode() {
    let mut e = env(FakeOptions::default()).await;
    e.fake.respond("textDocument/documentSymbol", tree());
    let before_top = top(&e.app);
    e.app.test_execute(Command::QuickOpen);
    assert!(e.fake.requests("textDocument/documentSymbol").is_empty());
    e.app.type_text("@");
    assert!(
        e.app
            .settle(|a| a
                .palette
                .as_ref()
                .is_some_and(|p| p.mode() == Mode::Symbols && p.rows.len() == 3))
            .await
    );
    assert!(top(&e.app) > before_top, "previewed");
    // A query nothing matches.
    e.app.type_text("zzzz");
    let p = e.app.palette.as_ref().unwrap();
    assert!(p.rows.is_empty());
    assert_eq!(p.hint.as_deref(), Some("No matching symbols"));
    // Deleting everything leaves the mode: the scroll goes back, the palette stays open.
    for _ in 0..5 {
        e.app.press(
            crossterm::event::KeyCode::Backspace,
            crossterm::event::KeyModifiers::NONE,
        );
    }
    let p = e.app.palette.as_ref().unwrap();
    assert_eq!(p.mode(), Mode::Files);
    assert_eq!(top(&e.app), before_top);
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_go_to_symbol_short_jump_is_recorded_by_accept() {
    let mut e = env(FakeOptions::default()).await;
    // Line 3 is fewer than `MIN_LINES` below the cursor: only Enter's own record makes it a jump.
    e.fake.respond(
        "textDocument/documentSymbol",
        json!([{"name": "near", "kind": 12, "range": rng(3, 0, 3, 14), "selectionRange": rng(3, 4, 3, 8)}]),
    );
    let start = cursor(&e.app);
    open_symbols(&mut e, 1).await;
    e.app.test_execute(Command::Palette(P::Accept));
    assert_eq!(cursor(&e.app), line_start(&e.app, 3) + 4);
    e.app.test_execute(Command::NavBack);
    assert_eq!(cursor(&e.app), start, "back returns to where the jump began");
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_go_to_symbol_answer_for_an_edited_buffer_is_dropped() {
    use crate::buffer::change::ChangeSet;
    use crate::buffer::pos::ByteIdx;
    use crate::buffer::undo::EditKind;
    let mut e = env(FakeOptions::default()).await;
    e.fake.respond("textDocument/documentSymbol", tree());
    e.fake.hold("textDocument/documentSymbol", true);
    e.app.test_execute(Command::GoToSymbol);
    assert!(
        e.app
            .settle(|a| !e.fake.requests("textDocument/documentSymbol").is_empty() && a.palette.is_some())
            .await
    );
    // The buffer changes while the request is in flight (as a background edit could).
    let id = e.app.group().active_tab().unwrap().buffer;
    {
        let buf = e.app.buffers.get_mut(id).unwrap();
        let mut set = ChangeSet::with_capacity(1, 1);
        set.push(ByteIdx(0), ByteIdx(0), "\n");
        let sels = crate::selection::Selections::single(crate::selection::Selection::cursor(ByteIdx(0)));
        buf.edit(set, sels.clone(), sels, EditKind::Other);
    }
    e.app
        .lsp
        .server_for(crate::syntax::Language::Cpp)
        .unwrap()
        .notify("test/flush", Value::Null);
    // The answer's lines are for the old text: it is dropped, the list keeps waiting.
    let until = tokio::time::Instant::now() + std::time::Duration::from_millis(300);
    e.app.settle(|_| tokio::time::Instant::now() >= until).await;
    let p = e.app.palette.as_ref().unwrap();
    assert!(p.rows.is_empty(), "rows: {:?}", rows(&e.app));
    assert_eq!(p.hint.as_deref(), Some("Loading symbols…"));
}

fn workspace_item(root: &Path, file: &str, name: &str, container: Option<&str>, at: Option<u32>) -> Value {
    let uri = crate::lsp::uri::from_path(&root.join(file));
    let mut location = json!({"uri": uri.as_str()});
    if let Some(line) = at {
        location["range"] = rng(line, 4, line, 8);
    }
    let mut v = json!({"name": name, "kind": 12, "location": location});
    if let Some(c) = container {
        v["containerName"] = json!(c);
    }
    v
}

fn queries(fake: &FakeLauncher) -> Vec<String> {
    fake.requests("workspace/symbol")
        .iter()
        .map(|p| p["query"].as_str().unwrap().to_string())
        .collect()
}

fn active_path(app: &App) -> std::path::PathBuf {
    app.active_buffer().unwrap().path.clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_workspace_symbols_list_both_shapes_with_the_file() {
    let mut e = env(FakeOptions::default()).await;
    let fake = e.fake.clone();
    e.fake.respond(
        "workspace/symbol",
        json!([
            workspace_item(&e.root, "b.cpp", "area", Some("impl Shape"), Some(30)),
            // A `WorkspaceSymbol` that left the range out.
            {"name": "main", "kind": 12, "location": {"uri": crate::lsp::uri::from_path(&e.root.join("b.cpp")).as_str()}},
        ]),
    );
    let start = cursor(&e.app);
    e.app.test_execute(Command::GoToWorkspaceSymbol);
    // Sent on opening, not after a debounce.
    assert!(e.app.workspace_symbols_deadline().is_none());
    assert_eq!(e.app.test_workspace_symbols_pending(), 1);
    assert!(
        e.app
            .settle(|a| a.palette.as_ref().is_some_and(|p| p.rows.len() == 2))
            .await
    );
    let p = e.app.palette.as_ref().unwrap();
    assert_eq!(p.mode(), Mode::WorkspaceSymbols);
    assert_eq!(
        rows(&e.app),
        [
            ("area".to_string(), "impl Shape  b.cpp".to_string()),
            ("main".to_string(), "b.cpp".to_string())
        ]
    );
    assert!(p.rows.iter().all(|r| r.icon.is_some()));
    assert_eq!(queries(&fake), [""], "an empty query is sent at once");

    e.app.test_execute(Command::Palette(P::Accept));
    assert!(e.app.palette.is_none());
    let b = e.root.join("b.cpp");
    assert!(e.app.settle(|a| a.active_buffer().is_some_and(|b2| b2.path == b)).await);
    assert!(
        e.app.settle(|a| cursor(a) == line_start(a, 30) + 4).await,
        "cursor {}",
        cursor(&e.app)
    );
    assert_eq!(active_path(&e.app), b);
    e.app.test_execute(Command::NavBack);
    assert_eq!(active_path(&e.app), e.root.join("a.cpp"));
    assert_eq!(cursor(&e.app), start, "back returns to where the jump began");

    // The second row has no range: the file just opens.
    e.app.test_execute(Command::GoToWorkspaceSymbol);
    assert!(
        e.app
            .settle(|a| a.palette.as_ref().is_some_and(|p| p.rows.len() == 2))
            .await
    );
    e.app.test_execute(Command::Palette(P::Next));
    e.app.test_execute(Command::Palette(P::Accept));
    assert!(e.app.settle(|a| active_path(a) == b).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_workspace_symbols_rerequest_after_the_debounce_and_cancel_the_older() {
    let mut e = env(FakeOptions::default()).await;
    let fake = e.fake.clone();
    e.fake.respond(
        "workspace/symbol",
        json!([workspace_item(&e.root, "b.cpp", "first", None, Some(3))]),
    );
    e.fake.hold("workspace/symbol", true);
    e.app.test_execute(Command::GoToWorkspaceSymbol);
    assert!(e.app.settle(|_| queries(&fake).len() == 1).await);

    // Two keystrokes in a row: nothing is sent until the query rests.
    e.app.type_text("ab");
    e.app.pump();
    assert_eq!(queries(&fake).len(), 1, "debounced");
    // The request the held answer belongs to is the one that carries it: script before sending.
    e.fake.respond(
        "workspace/symbol",
        json!([workspace_item(&e.root, "b.cpp", "abacus", None, Some(5))]),
    );

    assert!(e.app.workspace_symbols_deadline().is_some());
    e.app
        .test_workspace_symbols_tick(std::time::Instant::now() + std::time::Duration::from_secs(1));
    assert!(
        e.app.settle(|_| queries(&fake) == ["", "ab"]).await,
        "{:?}",
        queries(&fake)
    );
    assert!(
        e.app.settle(|_| !fake.cancelled().is_empty()).await,
        "the older request is cancelled"
    );
    assert!(!e.app.workspace_symbols_current(1) && e.app.workspace_symbols_current(2));
    assert!(e.app.palette.as_ref().unwrap().rows.is_empty());

    // The latest answer is shown; the next query replaces it.
    e.app
        .lsp
        .server_for(crate::syntax::Language::Cpp)
        .unwrap()
        .notify("test/flush", Value::Null);
    assert!(
        e.app
            .settle(|a| a.palette.as_ref().is_some_and(|p| p.rows.len() == 1))
            .await
    );
    assert_eq!(rows(&e.app)[0].0, "abacus");
    e.app.type_text("c");
    e.app
        .test_workspace_symbols_tick(std::time::Instant::now() + std::time::Duration::from_secs(1));
    assert!(e.app.settle(|_| queries(&fake).len() == 3).await);
    assert_eq!(queries(&fake)[2], "abc");
    // A late answer to the older request is not shown.
    e.fake.hold("workspace/symbol", true);
    e.app.type_text("d");
    e.app
        .test_workspace_symbols_tick(std::time::Instant::now() + std::time::Duration::from_secs(1));
    assert_eq!(e.app.test_workspace_symbols_pending(), 1);
    e.app
        .test_workspace_symbols_answer(3, &json!([workspace_item(&e.root, "b.cpp", "stale", None, Some(2))]));
    assert!(
        e.app.palette.as_ref().unwrap().rows.iter().all(|r| r.label != "stale"),
        "rows: {:?}",
        rows(&e.app)
    );
    // Closing the palette cancels the request in flight.
    let before = e.fake.cancelled().len();
    e.app.test_execute(Command::Palette(P::Close));
    assert_eq!(e.app.test_workspace_symbols_pending(), 0, "forgotten at once");
    assert!(e.app.settle(|_| fake.cancelled().len() > before).await);
    assert!(e.app.workspace_symbols_deadline().is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_workspace_symbols_hints() {
    // Loading, then no matches for an empty answer.
    let mut e = env(FakeOptions::default()).await;
    e.fake.respond("workspace/symbol", json!([]));
    e.fake.hold("workspace/symbol", true);
    e.app.test_execute(Command::GoToWorkspaceSymbol);
    assert_eq!(
        e.app.palette.as_ref().unwrap().hint.as_deref(),
        Some("Loading symbols…")
    );
    e.fake.hold("workspace/symbol", false);
    e.app
        .lsp
        .server_for(crate::syntax::Language::Cpp)
        .unwrap()
        .notify("test/flush", Value::Null);
    assert!(
        e.app
            .settle(|a| a.palette.as_ref().unwrap().hint.as_deref() == Some("No matching symbols"))
            .await,
        "hint: {:?}",
        e.app.palette.as_ref().unwrap().hint
    );

    // A server without the capability.
    let mut none = env(FakeOptions {
        no_symbols: true,
        ..Default::default()
    })
    .await;
    none.app.test_execute(Command::GoToWorkspaceSymbol);
    let p = none.app.palette.as_ref().unwrap();
    assert_eq!(p.hint.as_deref(), Some("No workspace symbol provider"));
    assert!(p.rows.is_empty());
    assert!(none.fake.requests("workspace/symbol").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_workspace_symbols_failure_and_retry() {
    let mut e = env(FakeOptions::default()).await;
    let fake = e.fake.clone();
    // A server not ready (content modified): asked again after the debounce, no message.
    e.fake.fail("workspace/symbol", -32801, "content modified");
    e.app.test_execute(Command::GoToWorkspaceSymbol);
    assert!(e.app.settle(|_| queries(&fake).len() == 1).await);
    assert!(
        e.app.settle(|a| a.workspace_symbols_deadline().is_some()).await,
        "a retry is armed"
    );
    e.fake.respond(
        "workspace/symbol",
        json!([workspace_item(&e.root, "b.cpp", "late", None, Some(1))]),
    );
    e.fake.unfail("workspace/symbol");
    e.app
        .test_workspace_symbols_tick(std::time::Instant::now() + std::time::Duration::from_secs(1));
    assert!(
        e.app
            .settle(|a| a.palette.as_ref().is_some_and(|p| p.rows.len() == 1))
            .await
    );
    assert_eq!(queries(&fake), ["", ""]);

    // A real error: the hint says so, and the next edit asks again.
    e.fake.fail("workspace/symbol", -32603, "boom");
    e.app.type_text("x");
    e.app
        .test_workspace_symbols_tick(std::time::Instant::now() + std::time::Duration::from_secs(1));
    assert!(
        e.app
            .settle(|a| a.palette.as_ref().unwrap().hint.as_deref() == Some("Workspace symbols failed"))
            .await
    );
    assert!(e.app.palette.as_ref().unwrap().rows.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_workspace_symbols_retries_are_capped() {
    let mut e = env(FakeOptions::default()).await;
    let fake = e.fake.clone();
    e.fake.fail("workspace/symbol", -32801, "content modified");
    e.app.test_execute(Command::GoToWorkspaceSymbol);
    let cap = 5;
    for sent in 1..=cap + 1 {
        assert!(e.app.settle(|_| queries(&fake).len() == sent).await, "request {sent}");
        assert!(
            e.app
                .settle(|a| a.workspace_symbols_deadline().is_some()
                    || a.palette.as_ref().unwrap().hint.as_deref() == Some("Workspace symbols failed"))
                .await
        );
        if e.app.workspace_symbols_deadline().is_none() {
            break;
        }
        e.app
            .test_workspace_symbols_tick(std::time::Instant::now() + std::time::Duration::from_secs(1));
    }
    assert_eq!(queries(&fake).len(), cap + 1, "the first ask and five retries");
    assert_eq!(
        e.app.palette.as_ref().unwrap().hint.as_deref(),
        Some("Workspace symbols failed")
    );
}
