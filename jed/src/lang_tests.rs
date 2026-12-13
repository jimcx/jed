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
//!
//! and lang-c (signature help):
//!
//! - `lang_signature_typing_a_call_shows_it_and_follows_the_parameter`: `(` asks (trigger
//!   character), the popup is drawn above the cursor with the active parameter highlighted, `,`
//!   retriggers and the highlight moves, `)` answered with null closes it
//! - `lang_signature_command_esc_and_leaving_the_call`: Cmd+Shift+Space asks as `Invoked`, Esc and
//!   moving before the anchor close it, a text file says "No parameter hints."
//! - `lang_signature_overloads_cycle_with_up_and_down`: Up / Down (the `ParameterHints` context)
//!   cycle the overloads, "2/3" is drawn, one overload leaves the arrows to the cursor
//! - `lang_signature_coexists_with_the_completion_list`: both drawn, completion below the
//!   cursor and signature above, and the completion's keys win
//! - `lang_signature_one_request_per_change_and_nested_calls_stay_open`: one request per change
//!   while shown, a nested call's `)` answered non-null keeps the popup
//! - `lang_signature_a_nested_ask_replaced_before_its_answer_keeps_its_anchor`: a content ask replacing
//!   the nested call's in-flight ask answers at the nested `(`
//! - `lang_signature_esc_without_the_popup_keeps_the_find_widget_behaviour`: Esc still closes find
//!
//! and lang-d (breadcrumbs):
//!
//! - `lang_breadcrumbs_off_by_default_then_path_and_symbols_follow_the_cursor`: no row and no
//!   request while the setting is off; on, `src › a.cpp › Shape › area` from the server's
//!   `documentSymbol`, following the cursor, the editor one row lower
//! - `lang_breadcrumbs_outline_is_asked_again_after_an_edit`: the debounced re-request, the
//!   answer replaces the names
//! - `lang_breadcrumbs_fall_back_to_the_parse_tree_for_rust_and_c`: a server without
//!   `documentSymbol` (no request): `impl Foo › bar` and `make` from tree-sitter
//! - `lang_breadcrumbs_click_lists_the_siblings_and_enter_jumps`: a click on a symbol crumb opens
//!   the `@` list with that level, the crumb selected; Enter jumps, Esc restores; a path crumb
//!   only focuses
//! - `lang_breadcrumbs_turning_the_setting_off_drops_the_row`: the row and the outline go
//! - `lang_breadcrumbs_group_content_carves_the_row_for_the_gui`: `App::group_content`'s row,
//!   hit data and the click through `MouseTarget::Breadcrumbs`
//!
//! and lang-e (sticky scroll):
//!
//! - `lang_sticky_off_by_default_then_the_enclosing_lines_are_pinned_from_the_parse_tree`: nothing
//!   pinned while off; on, `impl Foo {` and `fn bar` over the top rows with their line numbers and
//!   the real text from the third row, no request to the server
//! - `lang_sticky_scrolling_past_a_scope_unpins_it`: inside `baz` only `impl` and `baz`, past
//!   the end of `impl` nothing, at the file's top nothing
//! - `lang_sticky_click_on_a_pinned_row_goes_to_its_line`: the cursor moves, centred, recorded as a
//!   jump (Back returns)
//! - `lang_sticky_from_the_outline_asks_for_it_and_caps_the_stack`: only `sticky_scroll` on asks
//!   the server once; seven nested scopes pin the innermost five, a short editor half its height
//! - `lang_sticky_a_reveal_keeps_the_cursor_below_the_stack`: moving up from the row under the
//!   stack, and typing there, scroll the cursor clear of it; a wheel scroll may leave it under
//! - `lang_sticky_boundaries_name_line_end_line_and_shared_ends`: the top on a scope's name line,
//!   its last line and the line after
//! - `milestone_sticky_scroll_budget_frames_in_a_1mb_file`: release frame time with it on
//! - `lang_sticky_gui_rows_hits_and_hidden_cursor`: `App::group_layout`'s `EditorRows::sticky`,
//!   `GroupHits::sticky` and the click through `group_content_target`; the cursor under the stack
//!   is not drawn
//!
//! and lang-f (gaps and the done-when against the real servers):
//!
//! - `lang_go_to_symbol_stale_answer_is_asked_again`, `lang_signature_esc_while_the_first_request_is_in_flight_cancels_it`,
//!   `lang_sticky_shift_wheel_over_the_stack_scrolls_sideways`: the three gaps (the fourth, the GUI
//!   crumb separator, is jed-gui's paint)
//! - `lang_done_when_rust_analyzer`, `lang_done_when_clangd`: the task's done-when against the real
//!   servers on a small project (skipped with a note where the server is absent): `@` lists the
//!   items with containers, a preview and Esc, Enter jumps; `#` finds a struct in another file;
//!   typing `add(` shows the signature and the active parameter moves on `,` and closes on `)`;
//!   the breadcrumbs follow the cursor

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

/// A project of `files` with `open` open (synced with the fake server, utf-8), the view 10 x 80.
async fn env_with(files: &[(&str, &str)], open: &str, options: FakeOptions) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let root = project(dir.path(), files);
    let fake = FakeLauncher::new(FakeOptions { utf8: true, ..options });
    let mut app = open_app(&root, fake.clone());
    open_synced(&mut app, &fake, &root.join(open)).await;
    let view = &mut app.group_mut().active_tab_mut().unwrap().view;
    (view.height, view.width) = (10, 80);
    Env {
        _dir: dir,
        app,
        fake,
        root,
    }
}

async fn env(options: FakeOptions) -> Env {
    let long = long_file();
    let files = [("a.cpp", long.as_str()), ("b.cpp", long.as_str()), ("n.txt", "plain\n")];
    env_with(&files, "a.cpp", options).await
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
    edit_in_place(&mut e.app);
    e.app
        .lsp
        .server_for(crate::syntax::Language::Cpp)
        .unwrap()
        .notify("test/flush", Value::Null);
    // The answer's lines are for the old text: it is dropped and the list asks again (the second,
    // held request); it keeps waiting.
    assert!(
        e.app
            .settle(|_| e.fake.requests("textDocument/documentSymbol").len() >= 2)
            .await,
        "asked again"
    );
    let p = e.app.palette.as_ref().unwrap();
    assert!(p.rows.is_empty(), "rows: {:?}", rows(&e.app));
    assert_eq!(p.hint.as_deref(), Some("Loading symbols…"));
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_go_to_symbol_stale_answer_is_asked_again() {
    let mut e = env(FakeOptions::default()).await;
    e.fake.respond("textDocument/documentSymbol", tree());
    e.fake.hold("textDocument/documentSymbol", true);
    e.app.test_execute(Command::GoToSymbol);
    assert!(
        e.app
            .settle(|_| !e.fake.requests("textDocument/documentSymbol").is_empty())
            .await
    );
    edit_in_place(&mut e.app);
    e.fake.hold("textDocument/documentSymbol", false);
    e.app
        .lsp
        .server_for(crate::syntax::Language::Cpp)
        .unwrap()
        .notify("test/flush", Value::Null);
    // The first answer is for the old text and dropped; the list asks again and shows the second.
    assert!(
        e.app
            .settle(|a| a.palette.as_ref().is_some_and(|p| p.rows.len() == 3))
            .await,
        "rows {:?}, hint {:?}, requests {}",
        rows(&e.app),
        e.app.palette.as_ref().map(|p| p.hint.clone()),
        e.fake.requests("textDocument/documentSymbol").len()
    );
    assert!(e.fake.requests("textDocument/documentSymbol").len() >= 2);
}

/// A newline at the start of the active buffer, as a background edit would make it (no input event).
fn edit_in_place(app: &mut App) {
    use crate::buffer::change::ChangeSet;
    use crate::buffer::pos::ByteIdx;
    use crate::buffer::undo::EditKind;
    let id = active_id(app);
    let buf = app.buffers.get_mut(id).unwrap();
    let mut set = ChangeSet::with_capacity(1, 1);
    set.push(ByteIdx(0), ByteIdx(0), "\n");
    let sels = crate::selection::Selections::single(crate::selection::Selection::cursor(ByteIdx(0)));
    buf.edit(set, sels.clone(), sels, EditKind::Other);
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

// ---- lang-c: signature help ----

fn signature_answer(active: u64) -> Value {
    json!({
        "signatures": [{
            "label": "foo(int alpha, int beta)",
            "documentation": {"kind": "markdown", "value": "Adds the **two**."},
            "parameters": [{"label": "int alpha"}, {"label": [15, 23]}]
        }],
        "activeSignature": 0,
        "activeParameter": active
    })
}

fn popup(app: &App) -> Option<&crate::app::signature::Popup> {
    app.signature.popup.as_ref()
}

fn active(app: &App) -> Option<String> {
    let h = &popup(app)?.help;
    Some(h.current().label[h.active_range()?].to_string())
}

/// The cursor (alone) on the start of line `line`; no draw.
fn at_line(app: &mut App, line: usize) {
    let at = line_start(app, line);
    set_cursor(app, at);
}

fn screen(app: &mut App) -> ratatui::Terminal<ratatui::backend::TestBackend> {
    crate::shell_tests::draw(app, 100, 30)
}

/// The first cell of `needle` on the drawn screen.
fn find_cell(term: &ratatui::Terminal<ratatui::backend::TestBackend>, needle: &str) -> Option<(u16, u16)> {
    let buf = term.backend().buffer();
    let area = buf.area;
    (0..area.height).find_map(|y| {
        let row: String = (0..area.width).map(|x| buf[(x, y)].symbol()).collect();
        row.find(needle).map(|i| (row[..i].chars().count() as u16, y))
    })
}

fn fg(term: &ratatui::Terminal<ratatui::backend::TestBackend>, at: (u16, u16)) -> Option<ratatui::style::Color> {
    term.backend().buffer()[at].fg.into()
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_signature_typing_a_call_shows_it_and_follows_the_parameter() {
    let mut e = env(FakeOptions::default()).await;
    let fake = e.fake.clone();
    at_line(&mut e.app, 5);
    fake.respond("textDocument/signatureHelp", signature_answer(0));
    e.app.type_text("foo(");
    assert!(e.app.settle(|a| popup(a).is_some()).await, "{:?}", fake.methods());
    let ctx = fake.requests("textDocument/signatureHelp")[0]["context"].clone();
    assert_eq!(ctx["triggerKind"], 2);
    assert_eq!(ctx["triggerCharacter"], "(");
    assert_eq!(ctx["isRetrigger"], false);
    assert_eq!(active(&e.app).as_deref(), Some("int alpha"));

    // Drawn above the cursor's row, `alpha` in the highlight colour and the rest in the text's.
    let term = screen(&mut e.app);
    let (x, y) = find_cell(&term, "foo(int alpha").expect("the signature is drawn");
    let dump = || {
        let b = term.backend().buffer();
        (0..12)
            .map(|y| (0..60).map(|x| b[(x, y)].symbol().to_string()).collect::<String>())
            .collect::<Vec<_>>()
    };
    let (_, cursor_y) = find_cell(&term, "foo(int f5").unwrap_or_else(|| panic!("the typed call: {:#?}", dump()));
    assert!(y < cursor_y, "above the cursor row: {y} vs {cursor_y}");
    let hl = e.app.theme.get("editorHoverWidget.highlightForeground").fg;
    let normal = e.app.theme.get("editorHoverWidget.foreground").fg;
    assert_ne!(hl, normal);
    let at = |dx: u16| fg(&term, (x + dx, y));
    assert_eq!(at(4), hl, "the `i` of `int alpha`");
    assert_eq!(at(0), normal);
    assert_eq!(at(15), normal, "`beta` is not active");
    assert!(find_cell(&term, "Adds the two.").is_some(), "its documentation below");

    // A comma retriggers: the server moves the active parameter.
    fake.respond("textDocument/signatureHelp", signature_answer(1));
    e.app.type_text("1,");
    assert!(
        e.app.settle(|a| active(a).as_deref() == Some("int beta")).await,
        "{:?}",
        active(&e.app)
    );
    let last = fake.requests("textDocument/signatureHelp").last().unwrap()["context"].clone();
    assert_eq!(
        (last["triggerCharacter"].clone(), last["isRetrigger"].clone()),
        (json!(","), json!(true))
    );
    let term = screen(&mut e.app);
    let (x, y) = find_cell(&term, "foo(int alpha").unwrap();
    assert_eq!(fg(&term, (x + 15, y)), hl, "`beta` is highlighted now");
    assert_eq!(fg(&term, (x + 4, y)), normal);

    // Backspace over the comma goes back (a content-change retrigger).
    fake.respond("textDocument/signatureHelp", signature_answer(0));
    e.app.test_execute(Command::DeleteLeft);
    assert!(e.app.settle(|a| active(a).as_deref() == Some("int alpha")).await);
    assert_eq!(
        fake.requests("textDocument/signatureHelp").last().unwrap()["context"]["triggerKind"],
        3
    );

    // `)` leaves the call: the server answers null and the popup closes.
    fake.respond("textDocument/signatureHelp", Value::Null);
    e.app.type_text(")");
    assert!(e.app.settle(|a| popup(a).is_none()).await);
    assert!(find_cell(&screen(&mut e.app), "foo(int alpha").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_signature_esc_while_the_first_request_is_in_flight_cancels_it() {
    let mut e = env(FakeOptions::default()).await;
    let fake = e.fake.clone();
    fake.respond("textDocument/signatureHelp", signature_answer(0));
    fake.hold("textDocument/signatureHelp", true);
    at_line(&mut e.app, 5);
    e.app.type_text("foo(");
    assert!(
        e.app
            .settle(|_| !fake.requests("textDocument/signatureHelp").is_empty())
            .await
    );
    assert!(popup(&e.app).is_none(), "still in flight");
    e.app.test_execute(Command::CancelSelection);
    fake.hold("textDocument/signatureHelp", false);
    e.app
        .lsp
        .server_for(crate::syntax::Language::Cpp)
        .unwrap()
        .notify("test/flush", Value::Null);
    // Esc cancelled the request; the held answer finds nobody waiting.
    let id = fake
        .received()
        .iter()
        .find(|m| m["method"] == "textDocument/signatureHelp")
        .and_then(|m| m["id"].as_i64())
        .expect("the request's id");
    assert!(
        e.app.settle(|_| fake.cancelled().contains(&id)).await,
        "cancelled: {:?}",
        fake.cancelled()
    );
    assert!(popup(&e.app).is_none(), "the answer found nobody waiting");
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_signature_command_esc_and_leaving_the_call() {
    let mut e = env(FakeOptions::default()).await;
    let fake = e.fake.clone();
    fake.respond("textDocument/signatureHelp", signature_answer(1));
    at_line(&mut e.app, 8);
    e.app.type_text("foo(1, ");
    // Typing `(` already asked and the popup is up: close it, then ask by command.
    assert!(e.app.settle(|a| popup(a).is_some()).await);
    e.app.test_execute(Command::CancelSelection);
    assert!(popup(&e.app).is_none(), "Esc closes it");

    e.app.test_execute(Command::TriggerParameterHints);
    assert!(e.app.settle(|a| popup(a).is_some()).await);
    let ctx = fake.requests("textDocument/signatureHelp").last().unwrap()["context"].clone();
    assert_eq!(
        (ctx["triggerKind"].clone(), ctx["isRetrigger"].clone()),
        (json!(1), json!(false))
    );
    assert_eq!(active(&e.app).as_deref(), Some("int beta"));
    let anchor = popup(&e.app).unwrap().anchor.0;
    assert_eq!(anchor, cursor(&e.app), "anchored where it was asked");

    // Typing on and moving back within the call keeps it; before the anchor leaves the call.
    let left = Command::Move {
        motion: crate::command::Motion::Left,
        select: false,
    };
    e.app.type_text("x");
    e.app.test_execute(left);
    assert!(
        popup(&e.app).is_some(),
        "inside the call ({anchor} vs {})",
        cursor(&e.app)
    );
    e.app.test_execute(left);
    assert!(popup(&e.app).is_none(), "the cursor before the anchor closes it");

    // A text file has no server.
    crate::milestone9_tests::open(&mut e.app, &e.root.join("n.txt"));
    e.app.test_execute(Command::TriggerParameterHints);
    assert!(
        e.app
            .settle(|a| a.message.as_ref().is_some_and(|m| m.text == "No parameter hints."))
            .await
    );
}

fn overloads() -> Value {
    json!({
        "signatures": [
            {"label": "foo(int a)", "parameters": [{"label": "int a"}]},
            {"label": "foo(int a, int b)", "parameters": [{"label": "int a"}, {"label": "int b"}]},
            {"label": "foo(char c)", "parameters": [{"label": "char c"}]}
        ],
        "activeSignature": 1,
        "activeParameter": 1
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_signature_overloads_cycle_with_up_and_down() {
    let mut e = env(FakeOptions::default()).await;
    let fake = e.fake.clone();
    fake.respond("textDocument/signatureHelp", overloads());
    at_line(&mut e.app, 8);
    e.app.type_text("foo(");
    assert!(e.app.settle(|a| popup(a).is_some()).await);
    assert_eq!(e.app.test_context(), crate::config::keymap::Context::ParameterHints);
    assert!(find_cell(&screen(&mut e.app), "2/3 foo(int a, int b)").is_some());
    assert_eq!(active(&e.app).as_deref(), Some("int b"));

    let before = cursor(&e.app);
    e.app
        .press_bound(Command::Signature(crate::command::SignatureCommand::Next));
    assert_eq!(popup(&e.app).unwrap().help.active, 2);
    assert_eq!(active(&e.app), None, "the third has no second parameter");
    assert!(find_cell(&screen(&mut e.app), "3/3 foo(char c)").is_some());
    e.app
        .press_bound(Command::Signature(crate::command::SignatureCommand::Next));
    assert_eq!(popup(&e.app).unwrap().help.active, 0, "wraps round");
    e.app
        .press_bound(Command::Signature(crate::command::SignatureCommand::Previous));
    assert_eq!(popup(&e.app).unwrap().help.active, 2);
    assert_eq!(cursor(&e.app), before, "the cursor didn't move");

    // Typing on keeps the overload cycled to while the server's list is the same.
    e.app.type_text("x");
    assert!(
        e.app
            .settle(|_| fake.requests("textDocument/signatureHelp").len() >= 2)
            .await
    );
    e.app.pump();
    assert_eq!(popup(&e.app).unwrap().help.active, 2);

    // Esc in that context closes it.
    e.app
        .press_bound(Command::Signature(crate::command::SignatureCommand::Close));
    assert!(popup(&e.app).is_none());

    // One overload: Up / Down are the editor's.
    fake.respond("textDocument/signatureHelp", signature_answer(0));
    e.app.test_execute(Command::TriggerParameterHints);
    assert!(e.app.settle(|a| popup(a).is_some()).await);
    assert_eq!(e.app.test_context(), crate::config::keymap::Context::Editor);
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_signature_coexists_with_the_completion_list() {
    let mut e = env(FakeOptions::default()).await;
    let fake = e.fake.clone();
    fake.respond("textDocument/signatureHelp", overloads());
    fake.respond(
        "textDocument/completion",
        json!([{"label": "alpha"}, {"label": "beta"}, {"label": "gamma"}]),
    );
    at_line(&mut e.app, 12);
    e.app.type_text("foo(");
    assert!(e.app.settle(|a| popup(a).is_some()).await);
    e.app.test_execute(Command::TriggerSuggest);
    assert!(e.app.settle(|a| a.completion.popup.is_some()).await);
    let term = screen(&mut e.app);
    let (_, sig_y) = find_cell(&term, "foo(int a, int b)").expect("signature drawn");
    let (_, call_y) = find_cell(&term, "foo(int f12").expect("the call");
    let (_, list_y) = find_cell(&term, "alpha").expect("completion drawn");
    assert!(sig_y < call_y && call_y < list_y, "{sig_y} {call_y} {list_y}");

    // Completion's Up / Down win while its list is up; the signature's overload stays.
    assert_eq!(e.app.test_context(), crate::config::keymap::Context::Suggest);
    e.app
        .press_bound(Command::Suggest(crate::command::SuggestCommand::Down));
    assert_eq!(popup(&e.app).unwrap().help.active, 1);
    // Esc closes the list first, then the signature.
    e.app
        .press_bound(Command::Suggest(crate::command::SuggestCommand::Close));
    assert!(e.app.completion.popup.is_none() && popup(&e.app).is_some());
    assert_eq!(e.app.test_context(), crate::config::keymap::Context::ParameterHints);
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_signature_one_request_per_change_and_nested_calls_stay_open() {
    let mut e = env(FakeOptions::default()).await;
    let fake = e.fake.clone();
    let asked = || fake.requests("textDocument/signatureHelp").len();
    fake.respond("textDocument/signatureHelp", signature_answer(0));
    at_line(&mut e.app, 8);
    e.app.type_text("foo(");
    assert!(e.app.settle(|a| popup(a).is_some()).await);
    assert_eq!(asked(), 1, "only the `(` asked");
    let outer = popup(&e.app).unwrap().anchor;

    // One request per typed character while shown, none for events that change nothing.
    e.app.type_text("x");
    assert!(e.app.settle(|_| asked() == 2).await);
    e.app.pump();
    e.app.pump();
    assert_eq!(asked(), 2);

    // A nested call: its `(` asks and moves the anchor; its `)` is answered with the outer call
    // (non-null), so the popup stays, anchored at the outer call's inner `(`.
    e.app.type_text("bar(");
    assert!(e.app.settle(|a| popup(a).is_some_and(|p| p.anchor != outer)).await);
    let inner = popup(&e.app).unwrap().anchor;
    e.app.type_text(")");
    assert!(e.app.settle(|_| asked() == 7).await, "{}", asked());
    e.app.pump();
    assert!(popup(&e.app).is_some(), "still inside foo(");
    assert_eq!(popup(&e.app).unwrap().anchor, inner);
    let last = fake.requests("textDocument/signatureHelp").last().unwrap()["context"].clone();
    assert_eq!(last["triggerKind"], 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_signature_a_nested_ask_replaced_before_its_answer_keeps_its_anchor() {
    let mut e = env(FakeOptions::default()).await;
    let fake = e.fake.clone();
    fake.respond("textDocument/signatureHelp", signature_answer(0));
    at_line(&mut e.app, 8);
    e.app.type_text("foo(x");
    assert!(e.app.settle(|a| popup(a).is_some()).await);
    let outer = popup(&e.app).unwrap().anchor;
    let asked = || fake.requests("textDocument/signatureHelp").len();
    let before = asked();
    // The nested `bar(` asks (re-anchoring) and its answer is held; typing on replaces the ask
    // with a content one before the answer comes.
    fake.hold("textDocument/signatureHelp", true);
    e.app.type_text("bar(");
    let inner = cursor(&e.app);
    assert!(e.app.settle(|_| asked() > before).await);
    let before = asked();
    e.app.type_text("y");
    assert!(e.app.settle(|_| asked() > before).await);
    fake.hold("textDocument/signatureHelp", false);
    e.app
        .lsp
        .server_for(crate::syntax::Language::Cpp)
        .unwrap()
        .notify("test/flush", Value::Null);
    assert!(
        e.app.settle(|a| popup(a).is_some_and(|p| p.anchor != outer)).await,
        "the popup moved to the nested call"
    );
    assert_eq!(popup(&e.app).unwrap().anchor.0, inner, "anchored at the nested `(`");
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_signature_esc_without_the_popup_keeps_the_find_widget_behaviour() {
    let mut e = env(FakeOptions::default()).await;
    at_line(&mut e.app, 8);
    e.app.test_execute(Command::OpenFind);
    assert!(e.app.find.visible);
    // The widget stays up with the focus back in the editor (as after F3).
    e.app.ui.focus = crate::app::Focus::Editor;
    e.app.test_execute(Command::CancelSelection);
    assert!(!e.app.find.visible, "Esc closes the find widget as before");
}

// ---- lang-d: breadcrumbs

const RUST_SRC: &str = "struct Foo;\nimpl Foo {\n    fn bar(&self) {\n        let x = 1;\n    }\n}\n";
const C_SRC: &str = "int make(int n) {\n    return n;\n}\n";

/// A project with `src/a.cpp` (the long file), `src/lib.rs` and `src/m.c`, `a.cpp` open and the
/// setting on.
async fn crumb_env(options: FakeOptions) -> Env {
    let long = long_file();
    let files = [
        ("src/a.cpp", long.as_str()),
        ("src/lib.rs", RUST_SRC),
        ("src/m.c", C_SRC),
    ];
    env_with(&files, "src/a.cpp", options).await
}

/// The drawn row holding the path `src › `, icons left as drawn.
fn crumb_row(app: &mut App) -> Option<String> {
    let term = screen(app);
    let buf = term.backend().buffer();
    let area = buf.area;
    (0..area.height).find_map(|y| {
        let row: String = (0..area.width).map(|x| buf[(x, y)].symbol()).collect();
        row.contains("src › ").then_some(row)
    })
}

/// Whether the crumbs row shows `names` in order (icons and padding between them ignored).
fn shows(app: &mut App, names: &[&str]) -> bool {
    let Some(row) = crumb_row(app) else { return false };
    let mut from = 0;
    names.iter().all(|n| match row[from..].find(n) {
        Some(i) => {
            from += i + n.len();
            true
        }
        None => false,
    })
}

fn active_id(app: &App) -> crate::buffer::BufferId {
    app.group().active_tab().unwrap().buffer
}

/// The active buffer's outline has these top-level names.
fn outline_is(app: &App, names: &[&str]) -> bool {
    app.breadcrumbs.test_outline(active_id(app)).as_deref()
        == Some(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>()[..])
}

fn set_cursor(app: &mut App, at: usize) {
    let view = &mut app.group_mut().active_tab_mut().unwrap().view;
    view.selections =
        crate::selection::Selections::single(crate::selection::Selection::cursor(crate::buffer::pos::ByteIdx(at)));
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_breadcrumbs_off_by_default_then_path_and_symbols_follow_the_cursor() {
    let mut e = crumb_env(FakeOptions::default()).await;
    e.fake.respond("textDocument/documentSymbol", tree());
    assert!(!e.app.settings.breadcrumbs, "off by default");
    at_line(&mut e.app, 31);
    assert!(crumb_row(&mut e.app).is_none());
    let height = |app: &mut App| {
        screen(app);
        app.group().active_tab().unwrap().view.height
    };
    let before = height(&mut e.app);
    e.app.settle(|_| true).await;
    assert!(
        e.fake.requests("textDocument/documentSymbol").is_empty(),
        "nothing asked while off"
    );

    e.app.settings.breadcrumbs = true;
    assert!(
        e.app.settle(|a| outline_is(a, &["Shape", "main"])).await,
        "row: {:?}",
        crumb_row(&mut e.app)
    );
    assert_eq!(height(&mut e.app), before - 1, "the editor has a row less");
    assert_eq!(e.fake.requests("textDocument/documentSymbol").len(), 1);
    // The cursor moves: only the symbols change, with no new request.
    at_line(&mut e.app, 91);
    assert!(shows(&mut e.app, &["a.cpp", "main"]));
    assert!(!shows(&mut e.app, &["Shape"]));
    at_line(&mut e.app, 10);
    assert!(shows(&mut e.app, &["src", "a.cpp"]));
    assert!(!shows(&mut e.app, &["Shape"]) && !shows(&mut e.app, &["main"]));
    assert_eq!(e.fake.requests("textDocument/documentSymbol").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_breadcrumbs_outline_is_asked_again_after_an_edit() {
    let mut e = crumb_env(FakeOptions::default()).await;
    e.app.settings.breadcrumbs = true;
    e.fake.respond("textDocument/documentSymbol", tree());
    at_line(&mut e.app, 31);
    assert!(e.app.settle(|a| outline_is(a, &["Shape", "main"])).await);
    assert!(
        shows(&mut e.app, &["Shape", "area"]),
        "row: {:?}",
        crumb_row(&mut e.app)
    );
    // The server now names them differently (its outline of the edited text).
    e.fake.respond(
        "textDocument/documentSymbol",
        json!([{"name": "Renamed", "kind": 23, "range": rng(20, 0, 40, 1), "selectionRange": rng(20, 4, 20, 9),
            "children": [{"name": "inner", "kind": 6, "range": rng(30, 0, 32, 1), "selectionRange": rng(30, 4, 30, 8)}]}]),
    );
    e.app.type_text("x");
    assert!(
        e.app.settle(|a| outline_is(a, &["Renamed"])).await,
        "outline: {:?}",
        e.app.breadcrumbs.test_outline(active_id(&e.app))
    );
    assert!(
        shows(&mut e.app, &["Renamed", "inner"]),
        "row: {:?}",
        crumb_row(&mut e.app)
    );
    assert_eq!(
        e.fake.requests("textDocument/documentSymbol").len(),
        2,
        "one request per rest"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_breadcrumbs_fall_back_to_the_parse_tree_for_rust_and_c() {
    let mut e = crumb_env(FakeOptions {
        no_symbols: true,
        ..Default::default()
    })
    .await;
    e.app.settings.breadcrumbs = true;
    for (file, marker, want) in [
        ("src/lib.rs", "let x", &["lib.rs", "impl Foo", "bar"][..]),
        ("src/m.c", "return", &["m.c", "make"][..]),
    ] {
        let path = e.root.join(file);
        open_synced(&mut e.app, &e.fake, &path).await;
        let text = std::fs::read_to_string(&path).unwrap();
        set_cursor(&mut e.app, text.find(marker).unwrap());
        assert!(
            e.app
                .settle(|a| a.buffers.get(active_id(a)).unwrap().syntax.tree().is_some())
                .await
        );
        assert!(shows(&mut e.app, want), "{file}: row {:?}", crumb_row(&mut e.app));
    }
    assert!(
        e.fake.requests("textDocument/documentSymbol").is_empty(),
        "the server isn't asked"
    );
    // While the tree is behind an edit the last chain stays.
    e.app.type_text("\n");
    assert!(shows(&mut e.app, &["m.c", "make"]));
}

/// A press and release at `at`.
fn click_at(app: &mut App, at: (u16, u16)) {
    use crossterm::event::{MouseButton, MouseEventKind};
    app.mouse(MouseEventKind::Down(MouseButton::Left), at.0, at.1);
    app.mouse(MouseEventKind::Up(MouseButton::Left), at.0, at.1);
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_breadcrumbs_click_lists_the_siblings_and_enter_jumps() {
    let mut e = crumb_env(FakeOptions::default()).await;
    e.app.settings.breadcrumbs = true;
    e.fake.respond("textDocument/documentSymbol", tree());
    at_line(&mut e.app, 31);
    assert!(e.app.settle(|a| outline_is(a, &["Shape", "main"])).await);
    assert!(
        shows(&mut e.app, &["Shape", "area"]),
        "row: {:?}",
        crumb_row(&mut e.app)
    );
    let before = cursor(&e.app);
    let scroll = top(&e.app);

    // A path crumb only focuses.
    let term = screen(&mut e.app);
    let (x, y) = find_cell(&term, "a.cpp").unwrap();
    click_at(&mut e.app, (x, y));
    assert!(e.app.palette.is_none());

    // The `Shape` crumb: its siblings are `Shape` and `main`, `Shape` chosen.
    let (x, y) = find_cell(&term, "Shape").unwrap();
    click_at(&mut e.app, (x, y));
    assert_eq!(e.app.palette.as_ref().unwrap().mode(), Mode::Symbols);
    assert_eq!(
        rows(&e.app),
        [
            ("Shape".to_string(), String::new()),
            ("main".to_string(), String::new())
        ]
    );
    assert_eq!(e.app.palette.as_ref().unwrap().selected, 0);
    assert_eq!(cursor(&e.app), before, "opening doesn't move the cursor");
    // Moving previews; Esc restores the scroll.
    e.app.test_execute(Command::Palette(P::Next));
    assert_eq!(cursor(&e.app), before);
    assert!(top(&e.app) > scroll, "previewed");
    e.app.test_execute(Command::Palette(P::Close));
    assert_eq!(top(&e.app), scroll);
    assert_eq!(
        e.fake.requests("textDocument/documentSymbol").len(),
        1,
        "the list needs no request"
    );

    // The `area` crumb: the symbols inside `Shape` (just itself); Enter on `main` after a click on `Shape`.
    let term = screen(&mut e.app);
    let (x, y) = find_cell(&term, "area").unwrap();
    click_at(&mut e.app, (x, y));
    assert_eq!(rows(&e.app), [("area".to_string(), String::new())]);
    e.app.test_execute(Command::Palette(P::Close));
    let (x, y) = find_cell(&term, "Shape").unwrap();
    click_at(&mut e.app, (x, y));
    e.app.test_execute(Command::Palette(P::Next));
    e.app.test_execute(Command::Palette(P::Accept));
    assert!(e.app.palette.is_none());
    assert_eq!(cursor(&e.app), line_start(&e.app, 90) + 4, "Enter jumps to main's name");
    e.app.test_execute(Command::NavBack);
    assert_eq!(cursor(&e.app), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_breadcrumbs_click_on_a_tree_sitter_crumb_lists_its_siblings() {
    let mut e = crumb_env(FakeOptions {
        no_symbols: true,
        ..Default::default()
    })
    .await;
    e.app.settings.breadcrumbs = true;
    let path = e.root.join("src/lib.rs");
    open_synced(&mut e.app, &e.fake, &path).await;
    set_cursor(&mut e.app, RUST_SRC.find("let x").unwrap());
    assert!(
        e.app
            .settle(|a| a.buffers.get(active_id(a)).unwrap().syntax.tree().is_some())
            .await
    );
    let term = screen(&mut e.app);
    let (x, y) = find_cell(&term, "impl Foo").unwrap();
    click_at(&mut e.app, (x, y));
    assert_eq!(
        rows(&e.app).into_iter().map(|r| r.0).collect::<Vec<_>>(),
        ["Foo", "impl Foo"]
    );
    assert_eq!(e.app.palette.as_ref().unwrap().selected, 1, "the crumb's own row");
    e.app.test_execute(Command::Palette(P::Previous));
    e.app.test_execute(Command::Palette(P::Accept));
    assert_eq!(cursor(&e.app), 7, "the struct's name");
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_breadcrumbs_ask_only_for_the_buffers_shown_in_groups() {
    let mut e = crumb_env(FakeOptions::default()).await;
    // m.c is open in a background tab of the group that ends up showing lib.rs.
    e.app.test_execute(Command::SplitRight);
    let (m, lib) = (e.root.join("src/m.c"), e.root.join("src/lib.rs"));
    open_synced(&mut e.app, &e.fake, &m).await;
    open_synced(&mut e.app, &e.fake, &lib).await;
    assert_eq!(e.app.groups.ids().len(), 2);
    e.fake.respond("textDocument/documentSymbol", tree());
    e.app.settings.breadcrumbs = true;
    let shown: Vec<_> = e
        .app
        .groups
        .ids()
        .into_iter()
        .map(|g| e.app.groups.get(g).unwrap().active_tab().unwrap().buffer)
        .collect();
    assert_eq!(shown.len(), 2);
    assert!(
        e.app
            .settle(|a| shown.iter().all(|b| a.breadcrumbs.test_outline(*b).is_some()))
            .await,
        "each shown buffer has its own outline"
    );
    let uris: std::collections::BTreeSet<String> = e
        .fake
        .requests("textDocument/documentSymbol")
        .iter()
        .map(|p| p["textDocument"]["uri"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(uris.len(), 2, "one per shown buffer: {uris:?}");
    assert!(uris.iter().any(|u| u.ends_with("a.cpp")) && uris.iter().any(|u| u.ends_with("lib.rs")));
    assert!(
        e.fake.requests("textDocument/documentSymbol").len() == 2,
        "the background tab's m.c isn't asked"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_breadcrumbs_a_hidden_buffer_loses_its_outline_and_asks_again_when_shown() {
    let mut e = crumb_env(FakeOptions::default()).await;
    e.app.settings.breadcrumbs = true;
    e.fake.respond("textDocument/documentSymbol", tree());
    let cpp = active_id(&e.app);
    assert!(e.app.settle(|a| a.breadcrumbs.test_outline(cpp).is_some()).await);
    let lib = e.root.join("src/lib.rs");
    open_synced(&mut e.app, &e.fake, &lib).await;
    let rs = active_id(&e.app);
    assert!(e.app.settle(|a| a.breadcrumbs.test_outline(rs).is_some()).await);
    assert!(
        e.app.breadcrumbs.test_outline(cpp).is_none(),
        "a.cpp is in a background tab: its outline is dropped"
    );
    e.app.test_execute(Command::PrevTab);
    assert_eq!(active_id(&e.app), cpp);
    assert!(e.app.settle(|a| a.breadcrumbs.test_outline(cpp).is_some()).await);
    assert_eq!(e.fake.requests("textDocument/documentSymbol").len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_breadcrumbs_turning_the_setting_off_drops_the_row() {
    let mut e = crumb_env(FakeOptions::default()).await;
    e.app.settings.breadcrumbs = true;
    e.fake.respond("textDocument/documentSymbol", tree());
    at_line(&mut e.app, 31);
    assert!(e.app.settle(|a| outline_is(a, &["Shape", "main"])).await);
    assert!(
        shows(&mut e.app, &["Shape", "area"]),
        "row: {:?}",
        crumb_row(&mut e.app)
    );
    e.app.settings.breadcrumbs = false;
    e.app.settle(|_| true).await;
    assert!(crumb_row(&mut e.app).is_none());
    assert!(e.app.breadcrumbs.deadline().is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_breadcrumbs_group_content_carves_the_row_for_the_gui() {
    use crossterm::event::{MouseButton, MouseEventKind};

    use crate::layout::CellRect;
    use crate::mouse_target::{DragPoint, MouseTarget};
    let mut e = crumb_env(FakeOptions::default()).await;
    let id = e.app.groups.active;
    let plain = e.app.group_content(id, 80, 20, 0).unwrap();
    assert!(plain.breadcrumbs.is_none());
    e.app.settings.breadcrumbs = true;
    e.fake.respond("textDocument/documentSymbol", tree());
    at_line(&mut e.app, 31);
    assert!(e.app.settle(|a| outline_is(a, &["Shape", "main"])).await);
    assert!(
        shows(&mut e.app, &["Shape", "area"]),
        "row: {:?}",
        crumb_row(&mut e.app)
    );
    let frame = e.app.group_content(id, 80, 20, 0).unwrap();
    let row = frame.breadcrumbs.expect("the row");
    assert_eq!(row.row, CellRect::new(0, 0, 80, 1));
    assert_eq!(frame.editor.y, plain.editor.y + 1, "the editor starts below it");
    assert_eq!(frame.editor.height + 1, plain.editor.height);
    let texts: Vec<&str> = row.view.parts.iter().map(|p| p.item.text.as_str()).collect();
    assert_eq!(texts, ["src", "a.cpp", "Shape", "area"]);
    assert_eq!(row.hit.symbols.iter().map(|(_, d)| *d).collect::<Vec<_>>(), [0, 1]);
    // A click on the first symbol crumb, as jed-gui resolves it.
    let (cell, depth) = row.hit.symbols[0];
    let f = crate::gui_native_chrome_tests::test_frame(&mut e.app, 100, 30);
    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    ] {
        f.send(
            &mut e.app,
            kind,
            (i32::from(cell.x), i32::from(cell.y)),
            MouseTarget::Breadcrumbs(id, Some(depth)),
            DragPoint::None,
        );
    }
    assert_eq!(e.app.palette.as_ref().unwrap().mode(), Mode::Symbols);
    assert_eq!(rows(&e.app).len(), 2);
}

// ---- lang-e: sticky scroll

/// `impl Foo` (line 1) holding `bar` (2..=41, body lines `let v<N>`) and `baz` (42..=61), then
/// `fn tail<N>() {}` lines.
fn sticky_rust() -> String {
    let mut text = String::from("struct Foo;\nimpl Foo {\n    fn bar(&self) {\n");
    for i in 3..=40 {
        text += &format!("        let v{i} = {i};\n");
    }
    text += "    }\n    fn baz() {\n";
    for i in 43..=60 {
        text += &format!("        let w{i} = {i};\n");
    }
    text += "    }\n}\n";
    for i in 0..30 {
        text += &format!("fn tail{i}() {{}}\n");
    }
    text
}

/// A project with `src/lib.rs` (`sticky_rust`) open, a server without `documentSymbol` (the parse
/// tree answers).
async fn sticky_env() -> Env {
    sticky_env_with(&sticky_rust()).await
}

/// `sticky_env` over `text`.
async fn sticky_env_with(text: &str) -> Env {
    let options = FakeOptions {
        no_symbols: true,
        ..Default::default()
    };
    let mut e = env_with(&[("src/lib.rs", text)], "src/lib.rs", options).await;
    assert!(
        e.app
            .settle(|a| a.buffers.get(active_id(a)).unwrap().syntax.tree().is_some())
            .await
    );
    e
}

/// The view's top at `line`, the cursor on it (so a draw does not scroll it back).
fn scroll_to(app: &mut App, line: usize) {
    at_line(app, line);
    let id = active_id(app);
    let rope = app.buffers.get(id).unwrap().rope.clone();
    app.group_mut().active_tab_mut().unwrap().view.set_top_line(&rope, line);
}

fn screen_row(term: &ratatui::Terminal<ratatui::backend::TestBackend>, y: u16) -> String {
    let buf = term.backend().buffer();
    (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_sticky_off_by_default_then_the_enclosing_lines_are_pinned_from_the_parse_tree() {
    let mut e = sticky_env().await;
    assert!(!e.app.settings.sticky_scroll, "off by default");
    scroll_to(&mut e.app, 10);
    let term = screen(&mut e.app);
    assert!(find_cell(&term, "impl Foo {").is_none(), "nothing pinned while off");
    let y = find_cell(&term, "let v10").expect("the top line").1;

    e.app.settings.sticky_scroll = true;
    let term = screen(&mut e.app);
    let (_, y0) = find_cell(&term, "impl Foo {").expect("impl pinned");
    assert_eq!(y0, y, "over the editor's top row");
    let (row0, row1, row2) = (
        screen_row(&term, y0),
        screen_row(&term, y0 + 1),
        screen_row(&term, y0 + 2),
    );
    assert!(row0.contains(" 2 impl Foo {"), "{row0:?}");
    assert!(row1.contains(" 3     fn bar(&self) {"), "{row1:?}");
    assert!(
        row2.contains("let v12 = 12;"),
        "the text goes on below the stack: {row2:?}"
    );
    assert!(find_cell(&term, "let v10").is_none() && find_cell(&term, "let v11").is_none());
    // The pinned rows are drawn with the band's style: last one on `editorStickyScroll.border`.
    let theme_bg = |key: &str| e.app.theme.get(key).bg;
    let cell = |y: u16| term.backend().buffer()[(60, y)].bg;
    assert_eq!(Some(cell(y0)), theme_bg("editorStickyScroll.background"));
    assert_eq!(Some(cell(y0 + 1)), theme_bg("editorStickyScroll.border"));
    assert!(
        e.fake.requests("textDocument/documentSymbol").is_empty(),
        "the parse tree answers"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_sticky_scrolling_past_a_scope_unpins_it() {
    let mut e = sticky_env().await;
    e.app.settings.sticky_scroll = true;
    let lines = |app: &mut App, top: usize| {
        scroll_to(app, top);
        let id = active_id(app);
        let buf = app.buffers.get(id).unwrap();
        app.breadcrumbs.sticky_lines(id, buf, top, 5)
    };
    assert_eq!(lines(&mut e.app, 45), [1, 42], "inside baz");
    assert_eq!(lines(&mut e.app, 20), [1, 2], "inside bar");
    assert_eq!(lines(&mut e.app, 41), [1], "bar ends under the stack: unpinned");
    assert!(lines(&mut e.app, 62).is_empty(), "impl's last line: nothing pinned");
    assert!(lines(&mut e.app, 70).is_empty(), "past it");
    assert!(lines(&mut e.app, 0).is_empty(), "the file's top");
    // Drawn: the stack follows the top line.
    scroll_to(&mut e.app, 45);
    let term = screen(&mut e.app);
    assert!(find_cell(&term, "fn baz() {").is_some() && find_cell(&term, "fn bar").is_none());
    scroll_to(&mut e.app, 70);
    let term = screen(&mut e.app);
    assert!(find_cell(&term, "impl Foo").is_none() && find_cell(&term, "fn baz").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_sticky_click_on_a_pinned_row_goes_to_its_line() {
    let mut e = sticky_env().await;
    e.app.settings.sticky_scroll = true;
    let _ = screen(&mut e.app); // spends the open's pending reveal
    scroll_to(&mut e.app, 20);
    let term = screen(&mut e.app);
    let (_, y0) = find_cell(&term, "impl Foo {").expect("pinned");
    // The wheel over the stack scrolls the editor as anywhere else.
    e.app.mouse(crossterm::event::MouseEventKind::ScrollDown, 60, y0);
    assert!(top(&e.app) > 20, "scrolled, top {}", top(&e.app));
    scroll_to(&mut e.app, 20);
    let _ = screen(&mut e.app);
    click_at(&mut e.app, (60, y0 + 1));
    let line = |app: &App| {
        let tab = app.group().active_tab().unwrap();
        crate::buffer::pos::line_of(
            &app.buffers.get(tab.buffer).unwrap().rope,
            tab.view.selections.primary().head,
        )
    };
    assert_eq!(line(&e.app), 2, "on `fn bar`");
    assert_eq!(cursor(&e.app), line_start(&e.app, 2) + 4, "its first character");
    let term = screen(&mut e.app);
    assert!(top(&e.app) < 2 + 1, "scrolled up to show it, top {}", top(&e.app));
    assert!(find_cell(&term, "fn bar(&self) {").is_some());
    // A jump: Back returns to where the click came from.
    e.app.test_execute(Command::NavBack);
    assert_eq!(line(&e.app), 20);
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_sticky_a_reveal_keeps_the_cursor_below_the_stack() {
    let mut e = sticky_env().await;
    e.app.settings.sticky_scroll = true;
    let up = Command::Move {
        motion: crate::command::Motion::Up,
        select: false,
    };
    let down = Command::Move {
        motion: crate::command::Motion::Down,
        select: false,
    };
    // Moving up from the first row under the stack (top 20, two lines pinned, so line 22).
    scroll_to(&mut e.app, 20);
    at_line(&mut e.app, 22);
    e.app.test_execute(up);
    let term = screen(&mut e.app);
    let (_, y0) = find_cell(&term, "impl Foo {").expect("pinned");
    let (_, y) = find_cell(&term, "let v21 =").expect("the cursor line shows");
    assert_eq!(y, y0 + 2, "right under the two pinned rows, not under them");
    assert_eq!(top(&e.app), 19);
    // Typing on the first row under the stack leaves it there; moving down scrolls nothing.
    e.app.type_text("x");
    e.app.test_execute(down);
    let _ = screen(&mut e.app);
    assert_eq!(top(&e.app), 19);
    // Off, the same move scrolls only as far as the text's own top.
    e.app.settings.sticky_scroll = false;
    scroll_to(&mut e.app, 20);
    at_line(&mut e.app, 20);
    e.app.test_execute(up);
    let _ = screen(&mut e.app);
    assert_eq!(top(&e.app), 19, "without the stack the cursor line is the top one");
    // A scroll by the wheel (no reveal) may leave the cursor under the stack.
    e.app.settings.sticky_scroll = true;
    scroll_to(&mut e.app, 30);
    let _ = screen(&mut e.app);
    assert_eq!(top(&e.app), 30);
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_sticky_boundaries_name_line_end_line_and_shared_ends() {
    let mut e = sticky_env().await;
    e.app.settings.sticky_scroll = true;
    let lines = |app: &mut App, top: usize| {
        let id = active_id(app);
        let buf = app.buffers.get(id).unwrap();
        app.breadcrumbs.sticky_lines(id, buf, top, 5)
    };
    assert!(
        lines(&mut e.app, 1).is_empty(),
        "the top line on impl's name line: not pinned"
    );
    assert_eq!(lines(&mut e.app, 2), [1], "on bar's name line only impl");
    assert_eq!(lines(&mut e.app, 3), [1, 2], "the first body line");
    assert_eq!(lines(&mut e.app, 39), [1, 2], "two lines below bar's last body line");
    assert_eq!(
        lines(&mut e.app, 40),
        [1],
        "bar's last body line hides under the stack: unpinned"
    );
    assert_eq!(lines(&mut e.app, 41), [1], "bar's closing line");
    assert_eq!(lines(&mut e.app, 42), [1], "baz's name line");
    assert_eq!(lines(&mut e.app, 61), [1], "baz's closing line: impl alone");
    assert!(lines(&mut e.app, 62).is_empty(), "impl's closing line");
    assert!(lines(&mut e.app, 63).is_empty());
}

/// A frame with sticky scroll on, in a 1 MB Rust file of nested scopes (three deep, so three
/// pinned lines), stays within a 60 Hz frame: the chain at the top line is a lookup in the tree,
/// and only the pinned lines are laid out. Timings are asserted in release builds only:
/// `cargo test --release milestone -- --nocapture`.
#[tokio::test(flavor = "multi_thread")]
async fn milestone_sticky_scroll_budget_frames_in_a_1mb_file() {
    let size = if cfg!(debug_assertions) { 250_000 } else { 1_000_000 };
    let mut text = String::new();
    let mut blocks = 0;
    while text.len() < size {
        text += &format!("mod m{blocks} {{\n    impl S{blocks} {{\n        fn f{blocks}() {{\n");
        for i in 0..20 {
            text += &format!("            let value_{i} = compute({i}) + {blocks};\n");
        }
        text += "        }\n    }\n}\n";
        blocks += 1;
    }
    let mut e = sticky_env_with(&text).await;
    e.app.settings.sticky_scroll = true;
    let _ = screen(&mut e.app);
    let frame = |app: &mut App, block: usize| {
        scroll_to(app, block * 26 + 8);
        let term = screen(app);
        assert!(
            find_cell(&term, &format!("fn f{block}()")).is_some(),
            "block {block} pinned"
        );
    };
    frame(&mut e.app, blocks / 2); // warm
    let n = 20;
    // `frame_clock`: a debug run's CPU time (no `.await` in the loop), so a loaded parallel run
    // can't stretch it; a release run's wall time.
    let clock = crate::test_util::frame_clock;
    let t = clock();
    for k in 0..n {
        frame(&mut e.app, blocks / 3 + k);
    }
    let avg = (clock() - t) / n as u32;
    println!("sticky scroll: {n} frames in a 1 MB file, avg {avg:?}");
    if !cfg!(debug_assertions) {
        assert!(
            avg < std::time::Duration::from_millis(16),
            "frame too slow: avg {avg:?}"
        );
    }
}

/// `depth` nested symbols `n0` (lines 0..100) holding `n1` (1..100) and so on.
fn nested(depth: u32) -> Value {
    let mut level = json!([]);
    for d in (0..depth).rev() {
        level = json!([{"name": format!("n{d}"), "kind": 12, "range": rng(d, 0, 100, 1),
                        "selectionRange": rng(d, 4, d, 6), "children": level}]);
    }
    level
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_sticky_from_the_outline_asks_for_it_and_caps_the_stack() {
    let mut e = crumb_env(FakeOptions::default()).await;
    e.fake.respond("textDocument/documentSymbol", nested(7));
    e.app.settings.sticky_scroll = true;
    assert!(
        e.app
            .settle(|a| a.breadcrumbs.test_outline(active_id(a)).is_some())
            .await,
        "only sticky_scroll on asks for the outline"
    );
    assert_eq!(e.fake.requests("textDocument/documentSymbol").len(), 1);
    // The open's pending reveal is spent on a first frame (it would keep the cursor clear of
    // the stack, which the view is about to be scrolled under).
    let _ = screen(&mut e.app);
    scroll_to(&mut e.app, 20);
    let id = active_id(&e.app);
    let lines = |app: &App, max: usize| {
        let buf = app.buffers.get(id).unwrap();
        app.breadcrumbs.sticky_lines(id, buf, 20, max)
    };
    assert_eq!(lines(&e.app, 5), [2, 3, 4, 5, 6], "the outermost two dropped");
    assert_eq!(lines(&e.app, 3), [4, 5, 6]);
    // Drawn: the top rows are the five scope lines (`int f2() {}` ...), then the text.
    let term = screen(&mut e.app);
    let (_, y0) = find_cell(&term, "int f2() {}").expect("pinned");
    for (i, l) in (2..=6).enumerate() {
        assert!(screen_row(&term, y0 + i as u16).contains(&format!("int f{l}() {{}}")));
    }
    assert!(
        screen_row(&term, y0 + 5).contains("int f25() {}"),
        "text below the stack"
    );
    // A short editor pins at most half its rows.
    let id = e.app.groups.active;
    let layout = e.app.group_layout(id, 80, 6).unwrap();
    let crate::app::GroupRows::Text(rows) = &layout.rows else {
        panic!("text rows")
    };
    assert_eq!(rows.sticky.iter().map(|r| r.line).collect::<Vec<_>>(), [4, 5, 6]);
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_sticky_gui_rows_hits_and_hidden_cursor() {
    use crate::mouse_target::MouseTarget;
    let mut e = sticky_env().await;
    let id = e.app.groups.active;
    scroll_to(&mut e.app, 20);
    let rows_of = |app: &mut App| {
        let layout = app.group_layout(id, 80, 12).unwrap();
        let crate::app::GroupRows::Text(rows) = layout.rows else {
            panic!("text rows")
        };
        (rows, layout.hit)
    };
    let (rows, hit) = rows_of(&mut e.app);
    assert!(rows.sticky.is_empty() && hit.sticky.is_empty(), "off");
    e.app.settings.sticky_scroll = true;
    scroll_to(&mut e.app, 20);
    let (rows, hit) = rows_of(&mut e.app);
    assert_eq!(hit.sticky, [1, 2]);
    let texts: Vec<String> = rows
        .sticky
        .iter()
        .map(|r| r.runs.iter().map(|run| run.text.as_str()).collect())
        .collect();
    assert_eq!(texts, ["impl Foo {", "    fn bar(&self) {"]);
    assert_eq!(rows.sticky[0].number.as_ref().unwrap().0.trim(), "2");
    assert_eq!(rows.sticky[1].number.as_ref().unwrap().0.trim(), "3");
    assert!(
        rows.sticky[0].runs.iter().any(|r| r.style.fg.is_some()),
        "syntax colours kept"
    );
    assert!(rows.cursor.is_none(), "the cursor on the top line is under the stack");
    // The click as jed-gui resolves it: a cell in a pinned row.
    let col = (hit.grid.gutter_cols + 3) as i32;
    assert_eq!(
        e.app.group_content_target(id, Some(&hit), col, 1),
        MouseTarget::StickyLine(id, 2)
    );
    assert!(matches!(
        e.app.group_content_target(id, Some(&hit), col, 2),
        MouseTarget::Editor(_)
    ));
    // The cursor below the stack is drawn.
    at_line(&mut e.app, 25);
    let (rows, _) = rows_of(&mut e.app);
    assert!(rows.cursor.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_sticky_shift_wheel_over_the_stack_scrolls_sideways() {
    use crossterm::event::{KeyModifiers as M, MouseEventKind as Mouse};
    let wide = format!("        let v30 = \"{}\";\n", "x".repeat(300));
    let text = sticky_rust().replace("        let v30 = 30;\n", &wide);
    let mut e = sticky_env_with(&text).await;
    e.app.settings.sticky_scroll = true;
    let _ = screen(&mut e.app);
    scroll_to(&mut e.app, 20);
    let term = screen(&mut e.app);
    let (_, y0) = find_cell(&term, "impl Foo {").expect("pinned");
    let left = |app: &App| app.group().active_tab().unwrap().view.left_col;
    assert_eq!(left(&e.app), 0);
    e.app.mouse_with(Mouse::ScrollDown, 60, y0, M::SHIFT);
    assert!(left(&e.app) > 0, "scrolled sideways");
    assert_eq!(top(&e.app), 20, "and not down");
}

// ---- lang-f: the done-when against the real servers ----

/// What a real-server run opens and expects (see `real_done_when`).
struct Real {
    process: &'static str,
    /// `(path, text)`; the first is the main file (under `src/`).
    files: Vec<(&'static str, String)>,
    /// Row of the `@` list jumped to with Enter, the container its detail shows (if any) and the
    /// text its declaration starts with in the main file (the cursor lands on the name in it).
    jump: (&'static str, Option<&'static str>, &'static str),
    /// `#` query, the struct's row label and the file it is in.
    workspace: (&'static str, &'static str),
    /// The text typed to open the call, and the two parameters shown in turn.
    call: (&'static str, &'static str, &'static str),
    /// A marker line in the main file, after which an empty line is where the call is typed.
    call_after: &'static str,
    /// The cursor in a symbol (a substring of the main text) and the crumbs shown for it.
    crumbs: (&'static str, Vec<&'static str>),
}

/// Asks (`ask`) and settles a few seconds, until `done` or `secs` pass: a server answers nothing
/// (or content-modified) while it loads.
async fn retry(app: &mut App, secs: u64, mut ask: impl FnMut(&mut App), done: impl Fn(&App) -> bool) -> bool {
    let t = std::time::Instant::now();
    loop {
        ask(app);
        if crate::milestone9_tests::settle_for(app, 3, &done).await {
            return true;
        }
        if t.elapsed() >= std::time::Duration::from_secs(secs) {
            return false;
        }
    }
}

fn has_row(app: &App, label: &str) -> bool {
    app.palette
        .as_ref()
        .is_some_and(|p| p.rows.iter().any(|r| r.label == label))
}

async fn real_done_when(app_setup: impl FnOnce(&mut App, &Path), spec: Real) {
    use crate::lsp::ProcessLauncher;
    use crate::milestone9_tests::{put_cursor, real_server_lock, settle_for};
    let _one_at_a_time = real_server_lock(spec.process).await;
    let dir = tempfile::tempdir().unwrap();
    let files: Vec<(&str, &str)> = spec.files.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let root = project(dir.path(), &files);
    let mut app = open_app(&root, Arc::new(ProcessLauncher));
    app_setup(&mut app, &root);
    let main = root.join(spec.files[0].0);
    let text = spec.files[0].1.clone();
    let label = spec.process;
    crate::milestone9_tests::open(&mut app, &main);
    let language = app.active_buffer().unwrap().syntax.language();
    assert!(
        settle_for(&mut app, 60, |a| crate::milestone9_tests::encoding(a, language)
            .is_some())
        .await,
        "{label} initialized ({language:?}); message {:?}",
        app.message.as_ref().map(|m| &m.text)
    );
    let view = &mut app.group_mut().active_tab_mut().unwrap().view;
    (view.height, view.width) = (10, 100);
    let at_of = |needle: &str| {
        text.find(needle)
            .unwrap_or_else(|| panic!("{needle:?} in the main file"))
    };

    // `@`: the file's items, asked until the server has read it.
    let (name, container, decl) = spec.jump;
    let listed = retry(
        &mut app,
        180,
        |a| {
            a.test_execute(Command::Palette(P::Close));
            a.test_execute(Command::GoToSymbol);
        },
        |a| has_row(a, name),
    )
    .await;
    assert!(
        listed,
        "{label} lists {name}: {:?}; hint {:?}",
        app.palette.as_ref().map(|_| rows(&app)),
        app.palette.as_ref().map(|p| p.hint.clone())
    );
    let all = rows(&app);
    if let Some(c) = container {
        let row = all.iter().find(|r| r.0 == name).unwrap();
        assert!(row.1.contains(c), "{label}: {name}'s container: {all:?}");
    }
    assert!(
        app.palette.as_ref().unwrap().rows.iter().all(|r| r.icon.is_some()),
        "{label}: kind icons"
    );

    // Moving the selection previews the place; Esc goes back.
    let (start, cursor_before) = (top(&app), cursor(&app));
    for _ in 1..all.len() {
        app.test_execute(Command::Palette(P::Next));
    }
    assert_ne!(top(&app), start, "{label}: the preview scrolled");
    assert_eq!(cursor(&app), cursor_before, "{label}: the preview leaves the cursor");
    app.test_execute(Command::Palette(P::Close));
    assert_eq!(
        (top(&app), cursor(&app)),
        (start, cursor_before),
        "{label}: Esc restores"
    );

    // Enter jumps (the list is typed down to the one row).
    app.test_execute(Command::GoToSymbol);
    assert!(
        settle_for(&mut app, 30, |a| has_row(a, name)).await,
        "{label}: {:?}",
        rows(&app)
    );
    app.type_text(name);
    assert!(
        settle_for(&mut app, 10, |a| {
            let p = a.palette.as_ref().unwrap();
            p.rows.get(p.selected).is_some_and(|r| r.label == name)
        })
        .await,
        "{label}: {:?}",
        rows(&app)
    );
    app.test_execute(Command::Palette(P::Accept));
    assert!(app.palette.is_none());
    assert_eq!(
        cursor(&app),
        at_of(decl) + decl.rfind(name).unwrap(),
        "{label}: Enter jumps"
    );
    app.test_execute(Command::NavBack);
    assert_eq!(cursor(&app), cursor_before, "{label}: back from the jump");

    // `#`: a struct of another file.
    let (query, want) = spec.workspace;
    let other = root.join(spec.files[1].0);
    let found = retry(
        &mut app,
        180,
        |a| {
            a.test_execute(Command::Palette(P::Close));
            a.test_execute(Command::GoToWorkspaceSymbol);
            a.type_text(query);
        },
        |a| has_row(a, want),
    )
    .await;
    assert!(
        found,
        "{label} finds {want}: {:?}",
        app.palette.as_ref().map(|_| rows(&app))
    );
    let file = spec.files[1].0.rsplit('/').next().unwrap();
    assert!(
        rows(&app).iter().any(|r| r.0 == want && r.1.contains(file)),
        "{label}: the row names its file: {:?}",
        rows(&app)
    );
    {
        let p = app.palette.as_mut().unwrap();
        let i = p
            .rows
            .iter()
            .position(|r| r.label == want && r.detail.contains(file))
            .unwrap();
        p.select(i);
    }
    app.test_execute(Command::Palette(P::Accept));
    assert!(
        settle_for(&mut app, 30, |a| active_path(a) == other).await,
        "{label}: opened {other:?}"
    );
    app.test_execute(Command::NavBack);
    assert!(
        settle_for(&mut app, 30, |a| active_path(a) == main).await,
        "{label}: back in the main file"
    );

    // Breadcrumbs: path, container, function, following the cursor.
    app.settings.breadcrumbs = true;
    let (inside, names) = &spec.crumbs;
    put_cursor(&mut app, at_of(inside));
    // From the server's outline, not the parse tree's fallback (which would show the same names).
    let id = active_id(&app);
    let container = names[1];
    assert!(
        settle_for(&mut app, 120, |a| a
            .breadcrumbs
            .test_outline(id)
            .is_some_and(|o| o.iter().any(|n| n.contains(container))))
        .await,
        "{label}: the server's outline: {:?}",
        app.breadcrumbs.test_outline(id)
    );
    let t = std::time::Instant::now();
    while !shows(&mut app, names) && t.elapsed() < std::time::Duration::from_secs(60) {
        settle_for(&mut app, 2, |_| false).await;
    }
    assert!(
        shows(&mut app, names),
        "{label} crumbs {names:?}: {:?}",
        crumb_row(&mut app)
    );
    put_cursor(&mut app, at_of(spec.call_after));
    let moved = names.last().unwrap();
    let t = std::time::Instant::now();
    while shows_now(&mut app, moved) && t.elapsed() < std::time::Duration::from_secs(20) {
        settle_for(&mut app, 1, |_| false).await;
    }
    assert!(
        !shows_now(&mut app, moved),
        "{label}: the crumbs follow the cursor out of {moved}"
    );

    // Signature help: `add(` opens it on the first parameter, `,` moves it, `)` closes it.
    let (open, first, second) = spec.call;
    let after = at_of(spec.call_after) + spec.call_after.len();
    put_cursor(&mut app, after);
    app.type_text(open);
    let t = std::time::Instant::now();
    while active(&app).as_deref() != Some(first) && t.elapsed() < std::time::Duration::from_secs(120) {
        app.test_execute(Command::TriggerParameterHints);
        settle_for(&mut app, 3, |a| active(a).as_deref() == Some(first)).await;
    }
    assert_eq!(active(&app).as_deref(), Some(first), "{label}: the first parameter");
    let term = screen(&mut app);
    let hl = app.theme.get("editorHoverWidget.highlightForeground").fg;
    let (x, y) = find_cell(&term, first).expect("the parameter is drawn");
    assert_eq!(fg(&term, (x, y)), hl, "{label}: the active parameter is highlighted");
    app.type_text("1,");
    assert!(
        settle_for(&mut app, 30, |a| active(a).as_deref() == Some(second)).await,
        "{label}: the second parameter, active {:?}",
        active(&app)
    );
    app.type_text(" 2)");
    assert!(
        settle_for(&mut app, 30, |a| popup(a).is_none()).await,
        "{label}: `)` closes it"
    );

    app.test_execute(Command::Quit);
    app.shutdown_servers().await;
}

fn shows_now(app: &mut App, name: &str) -> bool {
    crumb_row(app).is_some_and(|r| r.contains(name))
}

fn filler() -> String {
    (0..30).map(|i| format!("// filler {i}\n")).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_done_when_rust_analyzer() {
    let runs = std::process::Command::new("rust-analyzer")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !runs {
        eprintln!(
            "lang_done_when_rust_analyzer: skipped, rust-analyzer doesn't run (`rustup component add rust-analyzer`)"
        );
        return;
    }
    let toolchain = std::fs::read_to_string(crate::test_util::repo_root().join("rust-toolchain.toml")).unwrap();
    let main = format!(
        "mod util;\n\nuse util::Point;\n\npub struct Holder;\n\nimpl Holder {{\n    pub fn go(&self) -> i32 {{\n        let pt = Point {{ xcoord: 1, ycoord: 2 }};\n        pt.xcoord\n    }}\n}}\n\npub fn add(left: i32, right: i32) -> i32 {{\n    left + right\n}}\n\n{}\nfn main() {{\n    println!(\"{{}}\", Holder.go());\n    let _ = 0;\n\n}}\n",
        filler()
    );
    real_done_when(
        |app, root| {
            // Its own target directory: its `cargo check` never waits on (or for) another build.
            let target = crate::workspace::normalize(root.parent().unwrap()).join("target");
            app.lsp.builtins.rust_analyzer.init_options = Some(json!({ "cargo": { "targetDir": target } }));
        },
        Real {
            process: "rust-analyzer",
            files: vec![
                ("src/main.rs", main),
                (
                    "src/util.rs",
                    "/// A point.\npub struct Point {\n    pub xcoord: i32,\n    pub ycoord: i32,\n}\n".into(),
                ),
                (
                    "Cargo.toml",
                    "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n".into(),
                ),
                ("rust-toolchain.toml", toolchain),
            ],
            jump: ("go", Some("Holder"), "fn go"),
            workspace: ("Point", "Point"),
            call: ("add(", "left: i32", "right: i32"),
            call_after: "let _ = 0;\n",
            crumbs: ("pt.xcoord", vec!["main.rs", "Holder", "go"]),
        },
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn lang_done_when_clangd() {
    if crate::milestone9_tests::which("clangd").is_none() {
        eprintln!("lang_done_when_clangd: skipped, clangd isn't on PATH");
        return;
    }
    let main = format!(
        "#include \"point.h\"\n\nstatic int add(int left, int right) {{\n  return left + right;\n}}\n\n{}\nint scale(struct Point p) {{\n  return p.x * 2;\n}}\n\nint main(void) {{\n  int z = 0;\n\n  return z;\n}}\n",
        filler()
    );
    real_done_when(
        |_, root| {
            let commands: Vec<Value> = ["src/main.c"]
                .iter()
                .map(|f| json!({ "directory": root, "file": f, "arguments": ["clang", "-c", f] }))
                .collect();
            std::fs::write(root.join("compile_commands.json"), Value::Array(commands).to_string()).unwrap();
        },
        Real {
            process: "clangd",
            files: vec![
                ("src/main.c", main),
                ("src/point.h", "struct Point {\n  int x;\n  int y;\n};\n".into()),
            ],
            jump: ("scale", None, "int scale"),
            workspace: ("Point", "Point"),
            call: ("add(", "int left", "int right"),
            call_after: "int z = 0;\n",
            crumbs: ("p.x * 2", vec!["main.c", "scale"]),
        },
    )
    .await;
}
