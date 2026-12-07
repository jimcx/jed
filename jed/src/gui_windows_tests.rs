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
