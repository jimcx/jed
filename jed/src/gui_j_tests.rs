//! gui-j1 "Done when", the jed side: a shell tab in an editor group fits its run through
//! `fit_terminal` and `group_shell` lays its screen out as neutral rows (the terminal cells'
//! colours, the mouse selection, the search bar and the cursor), and keys reach the shell's run.

use std::path::Path;

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use crate::app::App;
use crate::mouse_target::MouseAction;
use crate::shell_tests::{dirs, draw, screen_text, shell_app};

/// A workspace app with the fake shell open in the active editor group, at its prompt on a
/// 40 x 8 screen.
async fn shell_group(root: &Path, state: &Path) -> App {
    let mut app = shell_app(root, state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    draw(&mut app, 40, 8);
    assert!(
        app.settle(|a| screen_text(a).contains(jterm::testing::FAKE_PROMPT))
            .await,
        "the shell reached its prompt:\n{}",
        screen_text(&app)
    );
    app
}

/// `group_shell` lays the shell's screen out: its rows carry the screen's text, and its cursor
/// sits on the screen's cursor (the group is focused).
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_group_shell_rows_match_the_screen() {
    let (_d, root, state) = dirs();
    let mut app = shell_group(&root, &state).await;
    let id = app.group().active_shell().unwrap().run.id;
    app.fit_terminal(id, 8, 40);
    app.group().active_shell().unwrap().run.write(b"hello");
    assert!(
        app.settle(|a| screen_text(a).contains("hello")).await,
        "the shell echoed the input:\n{}",
        screen_text(&app)
    );
    let (row, col) = app
        .group()
        .active_shell()
        .unwrap()
        .run
        .screen()
        .screen()
        .cursor_position();

    let term = app.group_shell(app.groups.active, 40, 8).expect("a shell tab's rows");
    let drawn: String = term
        .rows
        .iter()
        .flat_map(|row| row.iter().map(|run| run.text.as_str()))
        .collect();
    assert!(drawn.contains("hello"), "{drawn:?}");
    assert_eq!(term.cursor, Some((col, row)), "the terminal cursor, focused");
}

/// A key bound to nothing while a shell tab has the keys goes to the shell (the fake shell echoes
/// it back).
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_keys_reach_the_shell() {
    let (_d, root, state) = dirs();
    let mut app = shell_group(&root, &state).await;
    app.press(KeyCode::Char('x'), KeyModifiers::NONE);
    assert!(
        app.settle(|a| screen_text(a).contains("x")).await,
        "the shell echoed the key:\n{}",
        screen_text(&app)
    );
}

/// A left drag over the shell's editor selects the row it covers: the mouse resolves the shell
/// through `ViewPoint::Terminal` / `DragPoint::Terminal` (no TUI `hits`), and the cell is the
/// editor-local one, not shifted by the editor's origin (below the tab bar).
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_mouse_selects_the_shell() {
    let (_d, root, state) = dirs();
    let mut app = shell_group(&root, &state).await;
    let id = app.group().active_shell().unwrap().run.id;
    app.fit_terminal(id, 8, 40);
    app.group().active_shell().unwrap().run.write(b"echo hi\r\n");
    assert!(
        app.settle(|a| screen_text(a).lines().count() >= 2).await,
        "the prompt moved to a second row:\n{}",
        screen_text(&app)
    );
    let f = app.workspace_frame(40, 8);
    let ed = f.groups[0].editor;
    app.group_shell(f.groups[0].id, ed.width, ed.height);
    let mut mouse = |kind, col: u16, row: u16| {
        let (x, y) = (ed.x + col, ed.y + row);
        app.workspace_mouse(&f, i32::from(x), i32::from(y), MouseAction::new(kind, (x, y)));
    };
    // Drag across the screen's second row (below the prompt row), from column 2 to 6.
    mouse(MouseEventKind::Down(MouseButton::Left), 2, 1);
    mouse(MouseEventKind::Drag(MouseButton::Left), 6, 1);
    mouse(MouseEventKind::Up(MouseButton::Left), 6, 1);
    let sel = app
        .group()
        .active_shell()
        .unwrap()
        .run
        .selection()
        .expect("a drag selects");
    let ((start_line, start_col), (end_line, end_col)) = sel.rows();
    assert_eq!(
        (start_line, end_line),
        (1, 1),
        "the selection is the screen's second row"
    );
    assert_eq!((start_col, end_col), (2, 6), "from column 2 to 6");
}
