//! gui_windows-a ("one process, many Apps"): the process-wide state that jed-gui's windows share
//! is kept per `App` — each App's task socket has its own file (`SocketClaim`), and the panic
//! hook's dirty-buffer slots are keyed by workspace root, so one App's shutdown clears only its
//! own. The window registry itself is tested in `jed-gui/src/gui_tests.rs` (`gui_windows_a_*`).

use std::path::{Path, PathBuf};

use crate::buffer::Buffer;
use crate::milestone_tests::test_app;

/// An app on a fresh workspace with one dirty buffer, its crash snapshot handed to the panic hook.
fn dirty_app(root: &Path) -> crate::app::App {
    std::fs::write(root.join("a.txt"), "hello\n").unwrap();
    let mut app = test_app(root, Buffer::open(&root.join("a.txt")).unwrap());
    app.state_dir = Some(root.join("state"));
    app.test_start();
    app.type_text("x");
    app.test_crash_snapshot();
    app
}

/// Two Apps' dirty buffers are both kept for the hook, each into its own state directory; one
/// App's shutdown clears its slot and leaves the other's.
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_two_roots_have_their_own_dirty_slots() {
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (root_one, root_two) = (
        crate::workspace::normalize(one.path()),
        crate::workspace::normalize(two.path()),
    );
    let mut first = dirty_app(&root_one);
    let _second = dirty_app(&root_two);
    let written = crate::panic::back_up_root(&root_one);
    assert_eq!(written.len(), 1, "the first app's buffer is backed up");
    assert!(written[0].starts_with(root_one.join("state")), "{written:?}");
    let written = crate::panic::back_up_root(&root_two);
    assert_eq!(written.len(), 1, "and the second's, whatever the first did");
    assert!(written[0].starts_with(root_two.join("state")), "{written:?}");

    first.shutdown().await;
    assert!(
        crate::panic::back_up_root(&root_one).is_empty(),
        "a shut down app leaves no slot"
    );
    assert_eq!(
        crate::panic::back_up_root(&root_two).len(),
        1,
        "the other app's slot is still there"
    );
}

/// A closed window's App shuts down in the background; reopening the same folder meanwhile makes a
/// new App on the same root, whose dirty slot the old shutdown must not clear.
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_old_shutdown_keeps_reopened_roots_slot() {
    let dir = tempfile::tempdir().unwrap();
    let root = crate::workspace::normalize(dir.path());
    let mut old = dirty_app(&root);
    // The window is reopened on the same folder before the old shutdown finishes.
    let _new = dirty_app(&root);
    old.shutdown().await;
    assert_eq!(
        crate::panic::back_up_root(&root).len(),
        1,
        "the new app's slot survives the old app's shutdown"
    );
}

/// Apps in one process get different socket files; a dropped claim frees its file for the next.
#[test]
fn gui_windows_each_app_has_its_own_socket() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let pid = std::process::id();
    let first = crate::ipc::SocketClaim::new(dir);
    let second = crate::ipc::SocketClaim::new(dir);
    assert_eq!(first.path(), dir.join(format!("{pid}.sock")));
    assert_eq!(second.path(), dir.join(format!("{pid}-1.sock")));
    // Another directory has its own sequence.
    let elsewhere = tempfile::tempdir().unwrap();
    assert_eq!(
        crate::ipc::SocketClaim::new(elsewhere.path()).path(),
        elsewhere.path().join(format!("{pid}.sock"))
    );
    let freed: PathBuf = first.path().to_path_buf();
    drop(first);
    assert_eq!(crate::ipc::SocketClaim::new(dir).path(), freed, "released on drop");
}

// gui_windows-b: the window commands and the close signal.

use crate::app::WindowRequest;
use crate::command::Command;
use crossterm::event::{KeyCode, KeyModifiers};

/// A started app on a fresh folder with a clean file, as jed-gui runs it (`gui` set by `begin`).
fn gui_app(root: &Path) -> crate::app::App {
    std::fs::write(root.join("a.txt"), "hello\n").unwrap();
    let mut app = test_app(root, Buffer::open(&root.join("a.txt")).unwrap());
    app.test_start();
    app.gui = true;
    app
}

/// New Window is a request the frontend takes once; Quit is one too (the frontend walks the
/// windows); Close Window asks nothing of the frontend and, with nothing unsaved, closes at once.
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_commands_record_requests() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = gui_app(dir.path());
    assert_eq!(app.take_window_request(), None);
    app.test_execute(Command::NewWindow);
    assert_eq!(app.take_window_request(), Some(WindowRequest::New));
    assert_eq!(app.take_window_request(), None, "taken once");
    app.test_execute(Command::Quit);
    assert_eq!(app.take_window_request(), Some(WindowRequest::Quit));
    assert!(!app.quitting(), "Quit is the frontend's walk, not this window's close");
    app.test_execute(Command::CloseWindow);
    assert_eq!(app.take_window_request(), None);
    assert!(app.quitting() && app.closing());
}

/// The keys reach the commands (the platform's own binding).
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_keys_are_bound() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = gui_app(dir.path());
    app.press_bound(Command::NewWindow);
    assert_eq!(app.take_window_request(), Some(WindowRequest::New));
    app.press_bound(Command::CloseWindow);
    assert!(app.quitting());
}

/// The terminal UI has no windows: both commands say so and request nothing.
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_the_terminal_ui_says_they_are_jed_gui_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = gui_app(dir.path());
    app.gui = false;
    for cmd in [Command::NewWindow, Command::CloseWindow] {
        app.message = None;
        app.test_execute(cmd);
        let text = app.message.as_ref().map(|m| m.text.clone()).unwrap_or_default();
        assert!(text.contains("only in jed-gui"), "{cmd:?}: {text}");
        assert_eq!(app.take_window_request(), None);
        assert!(!app.quitting());
    }
}

/// Close Window with an unsaved file asks: `closing` while the prompt is up, false again once it
/// is cancelled (the Quit walk's stop signal); Discard closes.
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_close_asks_and_a_cancel_is_observable() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = gui_app(dir.path());
    app.type_text("x");
    assert!(!app.closing());
    app.test_execute(Command::CloseWindow);
    assert!(app.closing() && !app.quitting(), "the prompt is up");
    app.press(KeyCode::Char('c'), KeyModifiers::NONE);
    assert!(!app.closing() && !app.quitting(), "cancelled: the window stays");
    app.test_execute(Command::CloseWindow);
    assert!(app.closing());
    app.press(KeyCode::Char('d'), KeyModifiers::NONE);
    assert!(app.quitting(), "discard closes");
}

/// Esc cancels like `c`; a read-only file chosen to Save refuses and leaves the window open
/// (`closing` false again, so a Quit walk stops).
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_closing_is_false_after_every_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = gui_app(dir.path());
    app.type_text("x");
    app.test_execute(Command::CloseWindow);
    assert!(app.closing());
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    assert!(!app.closing() && !app.quitting(), "Esc cancels");

    app.active_mut().unwrap().0.read_only = Some("locked".into());
    app.test_execute(Command::CloseWindow);
    assert!(app.closing());
    app.press(KeyCode::Char('s'), KeyModifiers::NONE);
    assert!(!app.closing() && !app.quitting(), "a read-only file refuses to save");
}

/// Save in the prompt saves (asynchronously) and then closes; `closing` holds meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_save_then_close() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = gui_app(dir.path());
    app.type_text("x");
    app.test_execute(Command::CloseWindow);
    app.press(KeyCode::Char('s'), KeyModifiers::NONE);
    assert!(app.closing(), "saving, then closing");
    assert!(app.settle(|a| a.quitting()).await, "closes once the save is done");
    assert_eq!(std::fs::read_to_string(dir.path().join("a.txt")).unwrap(), "xhello\n");
}

/// A save that fails (the file's content changed on disk; the save compares content, not mtime) leaves the window open: `closing` is false.
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_a_failed_save_keeps_the_window_open() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = gui_app(dir.path());
    app.type_text("x");
    std::fs::write(dir.path().join("a.txt"), "changed elsewhere, longer\n").unwrap();
    app.test_execute(Command::CloseWindow);
    app.press(KeyCode::Char('s'), KeyModifiers::NONE);
    assert!(app.settle(|a| !a.closing()).await, "the failed save ends the close");
    assert!(!app.quitting());
}

/// An untitled buffer's Save As, abandoned with Esc, cancels the close.
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_an_abandoned_save_as_cancels_the_close() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = gui_app(dir.path());
    app.test_execute(Command::NewUntitledFile);
    app.type_text("x");
    app.test_execute(Command::CloseWindow);
    app.press(KeyCode::Char('s'), KeyModifiers::NONE);
    assert!(app.closing(), "the Save As prompt is up");
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    assert!(!app.closing() && !app.quitting());
}

// gui_windows-c: single instance — the `window` request, the hand-off client and `gui.sock`.

fn start_for(root: &Path, file: Option<&str>, mode: crate::app::Mode) -> crate::Start {
    crate::Start {
        mode,
        root: root.to_path_buf(),
        file: file.map(|f| (root.join(f), Some((3, 2)))),
        hint: None,
    }
}

/// The `window` request round-trips on the wire, and old requests (no `window`) still decode.
#[test]
fn gui_windows_window_request_wire_format() {
    let request = crate::ipc::Request {
        window: Some("/work/proj".into()),
        line: Some(3),
        col: Some(2),
        ..Default::default()
    };
    let line = crate::ipc::encode(&request);
    assert!(line.contains("\"window\":\"/work/proj\""), "{line}");
    assert_eq!(crate::ipc::decode::<crate::ipc::Request>(&line).unwrap(), request);
    assert!(request.is_valid(), "a window request asks for something");
    let old: crate::ipc::Request = crate::ipc::decode("{\"open\":\"/a.rs\"}").unwrap();
    assert_eq!(old.window, None);
    assert!(!crate::ipc::encode(&old).contains("window"));
}

/// The request for a start: the file with its position, else the folder; none in single file mode.
#[test]
fn gui_windows_request_for_a_start() {
    let root = Path::new("/work/proj");
    let folder = crate::window_request(&start_for(root, None, crate::app::Mode::Workspace)).unwrap();
    assert_eq!((folder.window.as_deref(), folder.line), (Some(root), None));
    let file = crate::window_request(&start_for(root, Some("a.rs"), crate::app::Mode::Workspace)).unwrap();
    assert_eq!(file.window, Some(root.join("a.rs")));
    assert_eq!((file.line, file.col), (Some(3), Some(2)));
    assert!(crate::window_request(&start_for(root, Some("a.rs"), crate::app::Mode::SingleFile)).is_none());
}

/// A second launch hands its request to the listening jed-gui and exits 0; with nobody listening
/// it carries on; single file mode never connects.
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_hand_off_reaches_the_instance() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("sock");
    crate::ipc::prepare_dir(&dir).unwrap();
    let socket = crate::ipc::gui_socket_path(&dir);
    let root = crate::workspace::normalize(tmp.path());
    let workspace = start_for(&root, Some("a.rs"), crate::app::Mode::Workspace);
    let single = start_for(&root, Some("a.rs"), crate::app::Mode::SingleFile);
    assert_eq!(
        tokio::task::spawn_blocking({
            let (socket, root) = (socket.clone(), root.clone());
            move || crate::hand_off(&socket, &start_for(&root, None, crate::app::Mode::Workspace))
        })
        .await
        .unwrap(),
        None,
        "nobody listens"
    );
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let _instance = crate::gui::serve_instance(&socket, move |request, responder| {
        let _ = tx.send((request.path, request.at));
        responder.answer(crate::ipc::Reply::opened());
    })
    .unwrap();
    let (s, w, sg) = (socket.clone(), workspace, single);
    let (code, single_code) = tokio::task::spawn_blocking(move || (crate::hand_off(&s, &w), crate::hand_off(&s, &sg)))
        .await
        .unwrap();
    assert_eq!(code, Some(0));
    assert_eq!(single_code, None, "single file mode doesn't hand off");
    let got = rx.recv().await.unwrap();
    assert_eq!(got, (root.join("a.rs"), Some((3, 2))));
    // A relative path or a request of another kind never reaches the callback.
    let (relative, other) = tokio::task::spawn_blocking(move || {
        let ask = |request: crate::ipc::Request| {
            let mut connection = crate::ipc::client::Connection::connect(&socket, None).unwrap();
            connection.request(&request).unwrap().error.is_some()
        };
        let relative = ask(crate::ipc::Request {
            window: Some("rel/dir".into()),
            ..Default::default()
        });
        let other = ask(crate::ipc::Request {
            open: root.join("a.rs"),
            ..Default::default()
        });
        (relative, other)
    })
    .await
    .unwrap();
    assert!(relative && other, "both are answered with an error");
    assert!(rx.try_recv().is_err(), "only the one request arrived");
}

/// The deepest open root holding a file wins; a folder is its own; a file outside every root
/// gets the root `jed-gui <file>` picks.
#[test]
fn gui_windows_route_target_picks_the_deepest_root() {
    let tmp = tempfile::tempdir().unwrap();
    let outer = crate::workspace::normalize(tmp.path());
    let inner = outer.join("inner");
    std::fs::create_dir(&inner).unwrap();
    std::fs::write(inner.join("f.txt"), "").unwrap();
    std::fs::write(outer.join("g.txt"), "").unwrap();
    let roots = vec![outer.clone(), inner.clone()];
    assert_eq!(
        crate::gui::route_target(&inner.join("f.txt"), &roots),
        (inner.clone(), Some(inner.join("f.txt")))
    );
    assert_eq!(
        crate::gui::route_target(&outer.join("g.txt"), &roots),
        (outer.clone(), Some(outer.join("g.txt")))
    );
    assert_eq!(crate::gui::route_target(&inner, &roots), (inner.clone(), None));
    let (root, file) = crate::gui::route_target(&inner.join("f.txt"), &[]);
    assert_eq!(file, Some(inner.join("f.txt")));
    assert_eq!(root, crate::workspace::root_for_file(&inner.join("f.txt")));
}

/// `Process::start`'s jed-gui step: a listening instance gets the request and the launch ends with
/// its answer (0, or 1 for an error reply); with nobody listening the target comes back to carry on.
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_gui_start_hands_off_before_logging() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("sock");
    let root = crate::workspace::normalize(tmp.path());
    let run = || {
        let (arg, dir) = (root.to_string_lossy().into_owned(), dir.clone());
        async move {
            tokio::task::spawn_blocking(move || {
                let args = crate::parse_args_from([arg]).unwrap();
                crate::gui_hand_off(&args, &dir, None)
            })
            .await
            .unwrap()
        }
    };
    let carried = run().await;
    assert_eq!(carried.unwrap().unwrap().root, root, "nobody listens: carry on");
    let refuse = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let _instance = crate::gui::serve_instance(&crate::ipc::gui_socket_path(&dir), {
        let refuse = refuse.clone();
        move |request, responder| {
            let _ = tx.send(request.path);
            responder.answer(if refuse.load(std::sync::atomic::Ordering::SeqCst) {
                crate::ipc::Reply::error("no")
            } else {
                crate::ipc::Reply::opened()
            });
        }
    })
    .unwrap();
    assert_eq!(run().await.err(), Some(0));
    assert_eq!(rx.recv().await.unwrap(), root);
    refuse.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(run().await.err(), Some(1), "an error reply is not success");
}

// gui_windows-d: Open Recent in jed-gui.

/// Open Recent in jed-gui marks the workspaces that have a window (from the roots the registry
/// shares, not the terminal), and picking one is a `WindowRequest::Open` for the frontend: no
/// terminal is asked. Closing a window drops its mark.
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_open_recent_marks_the_registry_and_requests_open() {
    let dir = tempfile::tempdir().unwrap();
    let base = crate::workspace::normalize(dir.path());
    let (root, state) = (base.join("root"), base.join("state"));
    let (open, other) = (base.join("open"), base.join("other"));
    for p in [&root, &open, &other] {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(root.join("a.txt"), "hello\n").unwrap();
    for p in [&open, &other] {
        crate::recent::record(&state, p).unwrap();
    }
    let mut app = test_app(&root, Buffer::open(&root.join("a.txt")).unwrap());
    app.state_dir = Some(state);
    app.test_start();
    app.gui = true;
    let shared = crate::app::WindowRoots::default();
    app.set_window_roots(shared.clone());
    shared.lock().unwrap().push(open.clone());

    let marks = |app: &crate::app::App| -> Vec<(PathBuf, bool)> {
        let picker = app.recent.picker.as_ref().expect("the picker is open");
        picker.iter().map(|e| (e.path.clone(), e.gui_window)).collect()
    };
    app.test_execute(Command::OpenRecentWorkspace);
    assert!(app.settle(|a| a.recent.listing_running == 0).await, "listed");
    assert_eq!(marks(&app), [(other.clone(), false), (open.clone(), true)]);

    // The window on `open` closed meanwhile: a fresh listing no longer marks it.
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    shared.lock().unwrap().clear();
    app.test_execute(Command::OpenRecentWorkspace);
    assert!(app.settle(|a| a.recent.listing_running == 0).await, "listed");
    assert_eq!(marks(&app), [(other, false), (open.clone(), false)]);

    // Picking the second row asks the frontend to open it; nothing else happens.
    app.press(KeyCode::Down, KeyModifiers::NONE);
    app.press(KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(app.take_window_request(), Some(WindowRequest::Open(open)));
    assert_eq!(app.take_window_request(), None);
    assert!(app.palette.is_none() && !app.quitting());
}

/// The terminal UI never reads the shared roots: its marks are the terminal's windows.
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_open_recent_in_the_terminal_ignores_the_roots() {
    let dir = tempfile::tempdir().unwrap();
    let base = crate::workspace::normalize(dir.path());
    let (root, state, open) = (base.join("root"), base.join("state"), base.join("open"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&open).unwrap();
    std::fs::write(root.join("a.txt"), "hello\n").unwrap();
    crate::recent::record(&state, &open).unwrap();
    let mut app = test_app(&root, Buffer::open(&root.join("a.txt")).unwrap());
    app.state_dir = Some(state);
    app.test_start();
    let shared = crate::app::WindowRoots::default();
    app.set_window_roots(shared.clone());
    shared.lock().unwrap().push(open);
    app.test_execute(Command::OpenRecentWorkspace);
    assert!(app.settle(|a| a.recent.listing_running == 0).await, "listed");
    let picker = app.recent.picker.as_ref().unwrap();
    assert!(picker.iter().all(|e| e.window.is_none() && !e.gui_window));
    app.press(KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(app.take_window_request(), None, "the terminal route is termctl's");
}

/// jed-gui never drives a terminal: with a kitty socket in the environment that would mark and
/// focus a workspace, Open Recent marks nothing from it, asks it nothing, and a pick is a request.
#[tokio::test(flavor = "multi_thread")]
async fn gui_windows_open_recent_never_asks_the_terminal() {
    use crate::termctl::Env;
    use crate::termctl::kitty::fake::{Mode, serve};
    let dir = tempfile::tempdir().unwrap();
    let base = crate::workspace::normalize(dir.path());
    let (root, state, open) = (base.join("root"), base.join("state"), base.join("open"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&open).unwrap();
    std::fs::write(root.join("a.txt"), "hello\n").unwrap();
    crate::recent::record(&state, &open).unwrap();
    let (sock, log) = serve(Mode::Normal, crate::kitty_recent_tests::ls(&[(41, &open)]));
    let mut app = test_app(&root, Buffer::open(&root.join("a.txt")).unwrap());
    app.state_dir = Some(state);
    app.test_termctl_env(Env {
        kitty_listen_on: Some(format!("unix:{}", sock.display())),
    });
    app.gui = true;
    app.test_start();
    assert!(!app.test_has_termctl(), "jed-gui doesn't look for a terminal");
    app.test_execute(Command::OpenRecentWorkspace);
    assert!(app.settle(|a| a.recent.listing_running == 0).await, "listed");
    let picker = app.recent.picker.as_ref().expect("the picker is open");
    assert_eq!(picker.len(), 1);
    assert!(
        picker.iter().all(|e| e.window.is_none() && !e.gui_window),
        "no terminal mark"
    );
    app.press(KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(app.take_window_request(), Some(WindowRequest::Open(open)));
    assert!(app.settle(|a| a.recent.opening_running == 0).await);
    assert!(
        log.lock().unwrap().is_empty(),
        "the terminal was asked: {:?}",
        log.lock().unwrap()
    );
}
