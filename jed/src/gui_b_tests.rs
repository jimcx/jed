//! gui-b ("fitting"): the render-time writeback is model methods taking plain sizes. Covered
//! end to end: `App::screen` is the frame's size once drawn (and what the mouse clamps to, and
//! where the status row is); `App::fit_terminal` resizes a shell tab's PTY by run id and a
//! running task's. The state-only tests of each `fit` sit with its model (`View::fit`, the list
//! views, `Group::fit_tabs`, `DiffTab::fit`, `Tasks::fit`).

use crate::shell_tests::{dirs, draw, shell_app};

#[tokio::test(flavor = "multi_thread")]
async fn gui_b_screen_is_the_last_frames_size() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    assert_eq!(app.screen, (0, 0), "before the first draw");
    draw(&mut app, 100, 30);
    assert_eq!(app.screen, (100, 30));
    assert_eq!(
        app.hits.regions.status.y,
        app.screen.1 - 1,
        "the status bar is the last row"
    );
    draw(&mut app, 80, 24);
    assert_eq!(app.screen, (80, 24));
    // Too small to draw anything: the last real frame's size stays.
    draw(&mut app, 20, 3);
    assert_eq!(app.screen, (80, 24));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_b_fit_terminal_resizes_a_shell_by_run_id() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    let id = app.group().active_shell().unwrap().run.id;
    app.fit_terminal(id, 17, 61);
    let size = app.group().active_shell().unwrap().run.screen().screen().size();
    assert_eq!((size.0.get(), size.1.get()), (17, 61));
    // An unknown id is ignored.
    app.fit_terminal(crate::tasks::RunId(u64::MAX), 5, 5);
}

/// A task run fitted by id: its screen takes the size (the shell branch is tested above).
#[tokio::test(flavor = "multi_thread")]
async fn gui_b_fit_terminal_resizes_a_task_run() {
    let (_d, root, state) = dirs();
    let toml = "[tasks.cat]\ncommand = \"echo ready; exec cat\"\n";
    let mut app = crate::milestone12_tests::open_app(&root, &state, Some(toml));
    let id = app.run_task("cat").unwrap();
    assert!(
        app.settle(|a| a
            .tasks
            .get(id)
            .is_some_and(|r| r.screen().screen().contents().contains("ready")))
            .await
    );
    app.fit_terminal(id, 9, 33);
    let size = app.tasks.get(id).unwrap().screen().screen().size();
    assert_eq!((size.0.get(), size.1.get()), (9, 33));
}
