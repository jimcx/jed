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
    let root = project(dir.path(), &[("a.cpp", &long_file()), ("n.txt", "plain\n")]);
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
