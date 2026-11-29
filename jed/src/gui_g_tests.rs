//! gui-g1, jed's half ("the shell and the Explorer"): what the `jed::gui` facade gives jed-gui to
//! draw the activity bar and the Explorer natively. The neutral row model (`side_explorer`: depth,
//! chevron state, git colour key, selection, drop shade, the inline rename field, fitted through
//! `Explorer::fit`), and the pointer on them as `MouseTarget`s through `side_mouse`: an icon
//! toggling a view (a greyed one doing nothing), rows selecting, expanding and opening, the
//! wheel, a border drag setting the width and an Explorer drag moving a file into a folder.

use crossterm::event::{MouseButton, MouseEventKind};

use crate::Loaded;
use crate::app::Mode;
use crate::app::{App, Focus};
use crate::command::{Command, ExplorerCommand};
use crate::layout::SidePanel;
use crate::mouse_target::{MouseAction, MouseTarget, SideHit};

/// A started scratch app over a workspace with a folder `sub/` (holding `inner.txt`) and the
/// files `a.txt`, `b.txt`; its Explorer listed (folders first: `sub`, `a.txt`, `b.txt`).
async fn explorer_app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/inner.txt"), "inner\n").unwrap();
    std::fs::write(dir.path().join("a.txt"), "a\n").unwrap();
    std::fs::write(dir.path().join("b.txt"), "b\n").unwrap();
    let mut app = Loaded::scratch(dir.path(), None).unwrap().into_app(false);
    app.begin();
    assert!(app.settle(|a| a.explorer.row_count() == 3).await);
    (dir, app)
}

fn names(app: &mut App, height: usize) -> Vec<String> {
    app.side_explorer(height).rows.into_iter().map(|r| r.name).collect()
}

fn mouse(app: &mut App, kind: MouseEventKind, target: MouseTarget, width: u16) {
    app.side_mouse(target, width, MouseAction::new(kind, (0, 0)));
}

fn click(app: &mut App, target: MouseTarget) {
    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    ] {
        mouse(app, kind, target.clone(), 0);
    }
}

/// The rows carry what a frontend paints: names in order, depth, chevron state, and the index a
/// click on them is addressed with.
#[tokio::test(flavor = "multi_thread")]
async fn gui_g_explorer_rows_are_a_neutral_model() {
    let (_dir, mut app) = explorer_app().await;
    let ex = app.side_explorer(10);
    assert_eq!(ex.count, 3);
    assert_eq!(ex.scroll, 0);
    let rows: Vec<_> = ex
        .rows
        .iter()
        .map(|r| (r.index, r.name.as_str(), r.is_dir, r.depth))
        .collect();
    assert_eq!(
        rows,
        [(0, "sub", true, 0), (1, "a.txt", false, 0), (2, "b.txt", false, 0)]
    );
    assert!(
        ex.rows
            .iter()
            .all(|r| !r.expanded && !r.selected && !r.dropping && r.rename.is_none())
    );
    assert!(ex.rows.iter().all(|r| r.text_key().is_none() && r.letter().is_none()));
    assert_eq!(ex.header, app.workspace.name().to_uppercase());
}

/// The list is fitted to the rows the frontend has room for (`Explorer::fit`): only those come
/// back, and the wheel scrolls through the rest.
#[tokio::test(flavor = "multi_thread")]
async fn gui_g_explorer_is_fitted_and_the_wheel_scrolls() {
    let (_dir, mut app) = explorer_app().await;
    assert_eq!(names(&mut app, 2), ["sub", "a.txt"]);
    assert_eq!(app.explorer.height, 2);
    let any = MouseTarget::SidePanel(SideHit::Plain);
    mouse(&mut app, MouseEventKind::ScrollDown, any.clone(), 0);
    assert_eq!(names(&mut app, 2), ["a.txt", "b.txt"], "scrolled to the end");
    mouse(&mut app, MouseEventKind::ScrollUp, any, 0);
    assert_eq!(names(&mut app, 2), ["sub", "a.txt"]);
}

/// A press selects a row and focuses the panel; a folder expands on a single click, a file
/// opens on a double click.
#[tokio::test(flavor = "multi_thread")]
async fn gui_g_clicking_rows_selects_expands_and_opens() {
    let (_dir, mut app) = explorer_app().await;
    click(&mut app, MouseTarget::ExplorerRow(1));
    assert_eq!(app.ui.focus, Focus::SidePanel);
    let ex = app.side_explorer(10);
    assert!(ex.focused);
    assert_eq!(
        ex.rows
            .iter()
            .filter(|r| r.selected)
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        ["a.txt"]
    );
    assert!(
        app.groups.active_group().tabs.is_empty(),
        "one click on a file doesn't open it"
    );

    click(&mut app, MouseTarget::ExplorerRow(0));
    assert!(app.settle(|a| a.explorer.row_count() == 4).await);
    let ex = app.side_explorer(10);
    assert!(ex.rows[0].expanded && ex.rows[1].depth == 1 && ex.rows[1].name == "inner.txt");

    // The same cell twice in a row is a double click.
    let at = (0, 2);
    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    ] {
        app.side_mouse(MouseTarget::ExplorerRow(2), 0, MouseAction::new(kind, at));
    }
    assert!(app.settle(|a| a.groups.active_group().tabs.len() == 1).await);
    assert_eq!(app.ui.focus, Focus::Editor);
}

/// An icon shows its view, or hides the one shown; a greyed one (no workspace) does nothing.
#[tokio::test(flavor = "multi_thread")]
async fn gui_g_activity_icons_toggle_views_and_greyed_ones_do_nothing() {
    let (_dir, mut app) = explorer_app().await;
    let items = app.activity_items();
    assert_eq!(items.len(), SidePanel::ALL.len());
    assert!(items[0].active && items.iter().all(|i| i.enabled));

    click(&mut app, MouseTarget::Icon(SidePanel::Search));
    assert!(app.ui.side_visible && app.ui.side_panel == SidePanel::Search);
    assert!(
        app.activity_items()
            .iter()
            .any(|i| i.panel == SidePanel::Search && i.active)
    );
    click(&mut app, MouseTarget::Icon(SidePanel::Search));
    assert!(!app.ui.side_visible, "the shown view's icon hides the panel");
    assert!(app.activity_items().iter().all(|i| !i.active));

    app.mode = Mode::SingleFile;
    app.ui.side_visible = true;
    app.ui.side_panel = SidePanel::Explorer;
    let disabled: Vec<_> = app
        .activity_items()
        .into_iter()
        .filter(|i| !i.enabled)
        .map(|i| i.panel)
        .collect();
    assert!(!disabled.is_empty(), "single file mode greys out views");
    let panel = disabled[0];
    let before = (app.ui.side_visible, app.ui.side_panel);
    click(&mut app, MouseTarget::Icon(panel));
    assert_eq!((app.ui.side_visible, app.ui.side_panel), before);
}

/// Dragging the panel's border sets `side_width` from the pointer's column.
#[tokio::test(flavor = "multi_thread")]
async fn gui_g_dragging_the_border_sets_the_width() {
    let (_dir, mut app) = explorer_app().await;
    mouse(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        MouseTarget::SideBorder,
        0,
    );
    assert!(app.side_dragging());
    mouse(
        &mut app,
        MouseEventKind::Drag(MouseButton::Left),
        MouseTarget::Nothing,
        44,
    );
    assert_eq!(app.ui.side_width, 44);
    mouse(
        &mut app,
        MouseEventKind::Up(MouseButton::Left),
        MouseTarget::Nothing,
        50,
    );
    assert_eq!(
        app.ui.side_width, 44,
        "a release off the drag point keeps the last width"
    );
    assert!(!app.side_dragging());
}

/// A row dragged over a folder shades it; releasing moves the entry into it.
#[tokio::test(flavor = "multi_thread")]
async fn gui_g_dragging_a_row_onto_a_folder_moves_it() {
    let (dir, mut app) = explorer_app().await;
    mouse(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        MouseTarget::ExplorerRow(1),
        0,
    );
    assert!(app.side_dragging());
    mouse(
        &mut app,
        MouseEventKind::Drag(MouseButton::Left),
        MouseTarget::ExplorerRow(0),
        0,
    );
    let ex = app.side_explorer(10);
    assert_eq!(
        ex.rows
            .iter()
            .filter(|r| r.dropping)
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        ["sub"]
    );
    mouse(
        &mut app,
        MouseEventKind::Up(MouseButton::Left),
        MouseTarget::ExplorerRow(0),
        0,
    );
    assert!(app.settle(|_| dir.path().join("sub/a.txt").exists()).await);
    assert!(!dir.path().join("a.txt").exists());
}

/// The inline rename field is part of its row: text, caret and selection.
#[tokio::test(flavor = "multi_thread")]
async fn gui_g_rename_field_is_in_the_row() {
    let (_dir, mut app) = explorer_app().await;
    click(&mut app, MouseTarget::ExplorerRow(1));
    app.test_execute(Command::Explorer(ExplorerCommand::Rename));
    let ex = app.side_explorer(10);
    let field = ex.rows[1].rename.clone().expect("the selected row is being renamed");
    assert_eq!((field.text.as_str(), field.cursor), ("a.txt", 5));
    assert!(ex.rows[0].rename.is_none() && ex.rows[2].rename.is_none());
}

/// A scrolled list keeps each row's absolute index (what a click on it is addressed with).
#[tokio::test(flavor = "multi_thread")]
async fn gui_g_scrolled_rows_keep_their_absolute_index() {
    let (_dir, mut app) = explorer_app().await;
    names(&mut app, 2);
    mouse(
        &mut app,
        MouseEventKind::ScrollDown,
        MouseTarget::SidePanel(SideHit::Plain),
        0,
    );
    let rows: Vec<_> = app
        .side_explorer(2)
        .rows
        .into_iter()
        .map(|r| (r.index, r.name))
        .collect();
    assert_eq!(rows, [(1, "a.txt".to_string()), (2, "b.txt".to_string())]);
}
