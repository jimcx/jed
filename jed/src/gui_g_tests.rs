//! gui-g1, jed's half ("the shell and the Explorer"): what the `jed::gui` facade gives jed-gui to
//! draw the activity bar and the Explorer natively. The neutral row model (`side_explorer`: depth,
//! chevron state, git colour key, selection, drop shade, the inline rename field, fitted through
//! `Explorer::fit`), and the pointer on them as `MouseTarget`s through `side_mouse`: an icon
//! toggling a view (a greyed one doing nothing), rows selecting, expanding and opening, the
//! wheel, a border drag setting the width and an Explorer drag moving a file into a folder.

use crossterm::event::{MouseButton, MouseEventKind};

use crate::Loaded;
use crate::app::Mode;
use crate::app::{App, Focus, SidePoint};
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
    app.side_mouse(target, SidePoint::width(width), MouseAction::new(kind, (0, 0)));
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
        app.side_mouse(
            MouseTarget::ExplorerRow(2),
            SidePoint::default(),
            MouseAction::new(kind, at),
        );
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

// gui-g2: the history sections and Source Control.

use crate::git::test_repo::{commit_all, init};
use crate::history_rows::HistoryCells;
use crate::mouse_target::{ScmPart, ScmPoint};
use crate::scm::{RowKey, Section};
use crate::scm_rows::{NO_CHANGES, NO_REPO, ScmRowKind};

/// A repository on `main` whose `a.txt` has two commits ("first", "second"), then a modified
/// `a.txt` and an untracked `new.txt`; `a.txt` open, git read and its history loaded.
async fn repo_app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let root = crate::workspace::normalize(dir.path());
    init(&root);
    std::fs::write(root.join("a.txt"), "one\n").unwrap();
    commit_all(&root, "first");
    std::fs::write(root.join("a.txt"), "two\n").unwrap();
    commit_all(&root, "second");
    std::fs::write(root.join("a.txt"), "three\n").unwrap();
    std::fs::write(root.join("new.txt"), "n\n").unwrap();
    let mut app = Loaded::scratch(&root, Some(&root.join("a.txt")))
        .unwrap()
        .into_app(false);
    app.begin();
    assert!(
        app.settle(|a| {
            !a.git.running()
                && a.git.status.as_ref().is_some_and(|s| s.entries.len() == 2)
                && a.git_history.commits.len() == 2
                && !a.git_history.loading
        })
        .await
    );
    (dir, app)
}

fn at(to_bottom: u16, body: u16) -> SidePoint {
    SidePoint {
        width: 0,
        to_bottom,
        body,
        field: 0,
    }
}

fn drag(app: &mut App, kind: MouseEventKind, to_bottom: u16, body: u16) {
    app.side_mouse(
        MouseTarget::SidePanel(SideHit::Plain),
        at(to_bottom, body),
        MouseAction::new(kind, (0, 0)),
    );
}

/// The Explorer's body divides between the tree and the history sections (heights add up to the
/// rows given), and the Git History rows carry each commit's text, newest first.
#[tokio::test(flavor = "multi_thread")]
async fn gui_g_git_history_rows_are_a_neutral_model() {
    let (_dir, mut app) = repo_app().await;
    let ex = app.side_explorer(24);
    let file = ex.file_history.clone().expect("the File History section shows");
    let hist = ex.history.clone().expect("the Git History section shows");
    assert_eq!(ex.tree_rows + file.height + hist.height, 24);
    assert_eq!((file.title, hist.title), ("FILE HISTORY", "GIT HISTORY"));
    let rows: Vec<_> = hist
        .rows
        .iter()
        .map(|r| match &r.cells {
            HistoryCells::Commit(c) => (r.index, c.summary.clone(), c.short.len() >= 7, c.ago.is_empty()),
            other => panic!("not a commit: {other:?}"),
        })
        .collect();
    assert_eq!(
        rows,
        [
            (0, "second".to_string(), true, false),
            (1, "first".to_string(), true, false)
        ]
    );
    assert_eq!(hist.len, 2);
    assert!(hist.note.is_none() && !hist.collapsed);
}

/// A header click collapses its section (the rows go, the divider and header stay and the tree
/// gets the room), and a commit row opens its commit tab.
#[tokio::test(flavor = "multi_thread")]
async fn gui_g_history_headers_collapse_and_rows_open_commits() {
    let (_dir, mut app) = repo_app().await;
    let before = app.side_explorer(24).history.unwrap();
    click(&mut app, MouseTarget::HistoryHeader);
    let after = app.side_explorer(24).history.unwrap();
    assert!(after.collapsed && after.rows.is_empty());
    assert!(after.height < before.height, "a collapsed section is smaller");
    click(&mut app, MouseTarget::HistoryHeader);
    assert!(!app.side_explorer(24).history.unwrap().collapsed);
    click(&mut app, MouseTarget::FileHistoryHeader);
    assert!(app.side_explorer(24).file_history.unwrap().collapsed);
    click(&mut app, MouseTarget::HistoryRow(1));
    assert!(
        app.side_explorer(24).history.unwrap().rows[1].selected,
        "the clicked row is selected"
    );
    assert!(app.settle(|a| a.active_commit().is_some()).await, "a commit tab opens");
}

/// Dragging a divider through `DragPoint::SideSection` sets the section's height: the pointer's
/// distance from the body's bottom (the sections below it keep theirs).
#[tokio::test(flavor = "multi_thread")]
async fn gui_g_dragging_a_history_divider_resizes_the_section() {
    let (_dir, mut app) = repo_app().await;
    app.side_explorer(30);
    mouse(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        MouseTarget::HistoryDivider,
        0,
    );
    assert!(app.side_dragging());
    drag(&mut app, MouseEventKind::Drag(MouseButton::Left), 12, 30);
    drag(&mut app, MouseEventKind::Drag(MouseButton::Left), 9, 30);
    drag(&mut app, MouseEventKind::Up(MouseButton::Left), 9, 30);
    assert!(!app.side_dragging());
    let ex = app.side_explorer(30);
    assert_eq!(ex.history.unwrap().height, 9);
    assert_eq!(ex.tree_rows + ex.file_history.unwrap().height + 9, 30);
    // The File History's divider drags the same way.
    mouse(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        MouseTarget::FileHistoryDivider,
        0,
    );
    assert!(app.side_dragging());
    drag(&mut app, MouseEventKind::Drag(MouseButton::Left), 16, 30);
    drag(&mut app, MouseEventKind::Up(MouseButton::Left), 16, 30);
    assert!(!app.side_dragging());
    let ex = app.side_explorer(30);
    assert_eq!(ex.history.as_ref().unwrap().height, 9);
    assert_eq!(ex.file_history.unwrap().height, 16 - 9);
}

fn scm_row_point(key: &RowKey, part: fn(RowKey) -> ScmPart) -> MouseTarget {
    MouseTarget::SidePanel(SideHit::Scm(Some(ScmPoint {
        part: part(key.clone()),
        row: Some(key.clone()),
    })))
}

/// Source Control's model: the branch line, the sections' headers with counts, files with their
/// letter and colour key; hovering shows a row's `+`, a click on it stages the file.
#[tokio::test(flavor = "multi_thread")]
async fn gui_g_scm_rows_hover_buttons_and_stage() {
    let (_dir, mut app) = repo_app().await;
    app.test_execute(Command::FocusScm);
    let scm = app.side_scm(24);
    assert_eq!(scm.branch.as_deref(), Some("main*"));
    assert!(scm.note.is_none());
    let kinds: Vec<_> = scm
        .rows
        .iter()
        .map(|r| match &r.kind {
            ScmRowKind::Header { title, count, .. } => format!("{title} {count}"),
            ScmRowKind::File {
                name, letter, deleted, ..
            } => format!("{name} {letter} {deleted}"),
        })
        .collect();
    assert_eq!(kinds, ["Changes 2", "a.txt M false", "new.txt U false"]);
    let h = scm.history.expect("the COMMITS pane shows");
    assert_eq!(h.title, "COMMITS");
    assert_eq!(scm.list_rows + h.height, 24);
    let a = RowKey::File(Section::Changes, "a.txt".into());
    let new = RowKey::File(Section::Changes, "new.txt".into());
    let row_of = |app: &mut App, key: &RowKey| app.side_scm(24).rows.into_iter().find(|r| &r.key == key).unwrap();
    assert_eq!(row_of(&mut app, &new).button, None);
    mouse(&mut app, MouseEventKind::Moved, scm_row_point(&new, ScmPart::Row), 0);
    let hovered = row_of(&mut app, &new);
    assert_eq!((hovered.button, hovered.discard), (Some(false), true));
    mouse(
        &mut app,
        MouseEventKind::Moved,
        MouseTarget::SidePanel(SideHit::Scm(None)),
        0,
    );
    assert_eq!(
        row_of(&mut app, &new).button,
        None,
        "leaving the list takes the buttons away"
    );
    // The button stages the file: a Staged Changes section appears.
    click(&mut app, scm_row_point(&a, |k| ScmPart::Button(k, false)));
    assert!(
        app.settle(|a| a
            .git
            .status
            .as_ref()
            .is_some_and(|s| s.entries.iter().any(|e| e.staged.is_some())))
            .await
    );
    assert!(app.settle(|a| !a.git.running()).await);
    let titles: Vec<_> = app
        .side_scm(24)
        .rows
        .iter()
        .filter_map(|r| match &r.kind {
            ScmRowKind::Header { title, .. } => Some(*title),
            _ => None,
        })
        .collect();
    assert_eq!(titles, ["Staged Changes", "Changes"]);

    // A hovered header with files offers its section's button (unstage for Staged Changes) but
    // no discard; once Changes is empty, its hovered header offers nothing.
    let staged = RowKey::Header(Section::Staged);
    mouse(&mut app, MouseEventKind::Moved, scm_row_point(&staged, ScmPart::Row), 0);
    let r = row_of(&mut app, &staged);
    assert_eq!((r.button, r.discard), (Some(true), false));
    click(&mut app, scm_row_point(&new, |k| ScmPart::Button(k, false)));
    assert!(
        app.settle(|a| a
            .git
            .status
            .as_ref()
            .is_some_and(|s| s.entries.iter().all(|e| e.staged.is_some())))
            .await
    );
    assert!(app.settle(|a| !a.git.running()).await);
    let changes = RowKey::Header(Section::Changes);
    mouse(
        &mut app,
        MouseEventKind::Moved,
        scm_row_point(&changes, ScmPart::Row),
        0,
    );
    let r = row_of(&mut app, &changes);
    assert!(matches!(r.kind, ScmRowKind::Header { count: 0, .. }));
    assert_eq!((r.button, r.discard), (None, false), "an empty section has no button");
}

/// A section header collapses its files; the title's refresh reads the status again.
#[tokio::test(flavor = "multi_thread")]
async fn gui_g_scm_headers_collapse_and_refresh_reads_again() {
    let (_dir, mut app) = repo_app().await;
    app.test_execute(Command::FocusScm);
    let header = RowKey::Header(Section::Changes);
    let toggle = |app: &mut App| click(app, scm_row_point(&header, ScmPart::Row));
    toggle(&mut app);
    assert_eq!(app.side_scm(24).rows.len(), 1, "only the header is left");
    toggle(&mut app);
    assert_eq!(app.side_scm(24).rows.len(), 3);
    std::fs::remove_file(app.workspace.root.join("new.txt")).unwrap();
    click(
        &mut app,
        MouseTarget::SidePanel(SideHit::Scm(Some(ScmPoint {
            part: ScmPart::Refresh,
            row: None,
        }))),
    );
    assert!(
        app.settle(|a| a.git.status.as_ref().is_some_and(|s| s.entries.len() == 1))
            .await
    );
}

/// The empty states: no repository, then a repository with nothing changed.
#[tokio::test(flavor = "multi_thread")]
async fn gui_g_scm_notes_replace_the_list() {
    let (_dir, mut app) = explorer_app().await;
    app.test_execute(Command::FocusScm);
    assert!(app.settle(|a| !a.git.running()).await);
    let scm = app.side_scm(10);
    assert_eq!(
        (scm.note, scm.branch.is_some(), scm.history.is_none()),
        (Some(NO_REPO), false, true)
    );
    let dir = tempfile::tempdir().unwrap();
    let root = crate::workspace::normalize(dir.path());
    init(&root);
    std::fs::write(root.join("a.txt"), "x\n").unwrap();
    commit_all(&root, "first");
    let mut app = Loaded::scratch(&root, None).unwrap().into_app(false);
    app.begin();
    app.test_execute(Command::FocusScm);
    assert!(app.settle(|a| !a.git.running() && a.git.status.is_some()).await);
    let scm = app.side_scm(10);
    assert_eq!((scm.note, scm.rows.len()), (Some(NO_CHANGES), 0));
    assert_eq!(scm.branch.as_deref(), Some("main"));
}

// gui-g3: the Search and Tools views' models and the pointer on them.
mod search_and_tools {
    use super::*;
    use crate::command::SearchCommand;
    use crate::mouse_target::{SearchPart, SearchPoint};
    use crate::search_rows::{PieceKind, SearchRowKind};
    use crate::search_view::Input;

    /// `a.txt` (two lines with "foo") and `src/b.rs` (one), searched for "foo" through the view.
    async fn search_app() -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::write(root.join("a.txt"), "foo one\nthe foo\n").unwrap();
        std::fs::write(root.join("src/b.rs"), "let x = foo;\n").unwrap();
        let mut app = Loaded::scratch(&root, None).unwrap().into_app(false);
        app.begin();
        app.test_execute(Command::FindInFiles);
        app.type_text("foo");
        assert!(
            app.settle(
                |a| a.search.as_ref().is_some_and(|r| r.done && r.total == 3) && a.search_view.deadline().is_none()
            )
            .await
        );
        (dir, app)
    }

    fn target(part: SearchPart, list_row: Option<usize>, row: Option<crate::grouped::RowKey>) -> MouseTarget {
        MouseTarget::SidePanel(SideHit::Search(Some(SearchPoint { part, list_row, row })))
    }

    fn part(app: &mut App, part: SearchPart) {
        click(app, target(part, None, None));
    }

    /// The header and each visible row as a frontend paints them: the summary, the files with
    /// their names, folders and counts, a line's matched piece.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_g_search_rows_are_a_neutral_model() {
        let (_dir, mut app) = search_app().await;
        let s = app.side_search(20, 40);
        assert_eq!(s.query.text, "foo");
        assert_eq!(s.summary.as_deref(), Some("3 results in 2 files"));
        assert_eq!(s.toggles, [false; 4]);
        assert!(!s.details && !s.replacing && s.error.is_none());
        // One header row (the query) and the summary.
        assert_eq!(s.list_rows, 20 - 2);
        // a.txt, its two lines, src/b.rs, its line.
        assert_eq!(s.count, 5);
        assert_eq!(s.rows.len(), 5);
        let SearchRowKind::File {
            name,
            dir,
            count,
            collapsed,
        } = &s.rows[0].kind
        else {
            panic!("a file row first");
        };
        assert_eq!(
            (name.as_str(), dir.as_str(), count.as_str(), *collapsed),
            ("a.txt", "", "2", false)
        );
        let SearchRowKind::Line { pieces, .. } = &s.rows[1].kind else {
            panic!("a line row");
        };
        assert_eq!(
            pieces.iter().map(|(t, k)| (t.as_str(), *k)).collect::<Vec<_>>(),
            [
                ("", PieceKind::Plain),
                ("foo", PieceKind::Matched),
                (" one", PieceKind::Plain)
            ]
        );
        let SearchRowKind::File { dir, .. } = &s.rows[3].kind else {
            panic!("src/b.rs's row");
        };
        assert_eq!(dir, "src");
    }

    /// The toggles, the details button and the replace toggle through the pointer; the header
    /// grows with the inputs they show, and the list gets the rows left.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_g_search_toggles_details_and_replace() {
        let (_dir, mut app) = search_app().await;
        part(&mut app, SearchPart::Toggle(SearchCommand::ToggleCase));
        let s = app.side_search(20, 40);
        assert!(s.toggles[0] && app.search_view.options.case_sensitive);
        part(&mut app, SearchPart::Toggle(SearchCommand::ToggleRegex));
        assert!(app.side_search(20, 40).toggles[2]);
        part(&mut app, SearchPart::Details);
        let s = app.side_search(20, 40);
        assert!(s.details && s.details_lit);
        // Query, include, exclude, summary.
        assert_eq!(s.list_rows, 20 - 4);
        part(&mut app, SearchPart::ReplaceToggle);
        let s = app.side_search(20, 40);
        assert!(s.replacing);
        assert_eq!(s.list_rows, 20 - 5);
        assert_eq!(app.ui.focus, Focus::SidePanel);
    }

    /// While replacing with text in the replace input, a drawn line's match is struck and
    /// followed by its replacement.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_g_search_shows_the_replacement_preview() {
        let (_dir, mut app) = search_app().await;
        part(&mut app, SearchPart::ReplaceToggle);
        part(&mut app, SearchPart::Input(Input::Replace, 0));
        app.type_text("bar");
        let s = app.side_search(20, 40);
        assert_eq!(s.replace.text, "bar");
        let SearchRowKind::Line { pieces, .. } = &s.rows[1].kind else {
            panic!("a line row");
        };
        let kinds: Vec<_> = pieces.iter().map(|(t, k)| (t.as_str(), *k)).collect();
        assert!(kinds.contains(&("foo", PieceKind::Removed)));
        assert!(kinds.contains(&("bar", PieceKind::Inserted)));
        assert!(!kinds.iter().any(|(_, k)| *k == PieceKind::Matched));
    }

    /// A press in an input puts the caret at the offset the frontend resolved and takes the
    /// keys; a drag extends the selection to the offset it resolves.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_g_search_input_press_and_drag_set_the_caret_and_selection() {
        let (_dir, mut app) = search_app().await;
        let down = MouseAction::new(MouseEventKind::Down(MouseButton::Left), (0, 0));
        let at = |field| SidePoint {
            field,
            ..SidePoint::default()
        };
        app.side_mouse(target(SearchPart::Input(Input::Query, 1), None, None), at(0), down);
        assert_eq!(app.search_view.query.cursor, 1);
        assert!(app.side_dragging());
        let drag = MouseAction::new(MouseEventKind::Drag(MouseButton::Left), (0, 0));
        app.side_mouse(MouseTarget::Nothing, at(3), drag);
        assert_eq!(app.search_view.query.selection(), Some(1..3));
        let s = app.side_search(20, 40);
        assert_eq!(s.query.selection, Some(1..3));
        assert!(s.focused && s.input == Input::Query);
        let up = MouseAction::new(MouseEventKind::Up(MouseButton::Left), (0, 0));
        app.side_mouse(MouseTarget::Nothing, at(3), up);
        assert!(!app.side_dragging());
    }

    /// A chevron collapses its file, a line row opens the match, the hovered row's `×`
    /// dismisses it, and the pointer over a row marks it hovered.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_g_search_rows_collapse_open_hover_and_dismiss() {
        let (_dir, mut app) = search_app().await;
        let keys: Vec<_> = app.side_search(20, 40).rows.iter().map(|r| r.key.clone()).collect();
        // Collapse a.txt: its two lines go.
        click(
            &mut app,
            target(SearchPart::Chevron(keys[0].0.clone()), Some(0), Some(keys[0].clone())),
        );
        let s = app.side_search(20, 40);
        assert_eq!(s.count, 3);
        assert!(matches!(s.rows[0].kind, SearchRowKind::File { collapsed: true, .. }));
        // The pointer over the second file's row.
        let b = s.rows[1].key.clone();
        let over = target(SearchPart::Row(b.clone()), Some(1), Some(b.clone()));
        mouse(&mut app, MouseEventKind::Moved, over, 0);
        let s = app.side_search(20, 40);
        assert!(s.rows[1].hovered && !s.rows[0].hovered);
        assert_eq!(app.search_hovered(), Some(&b));
        // A line row opens the match.
        let line = s.rows[2].key.clone();
        click(&mut app, target(SearchPart::Row(line.clone()), Some(2), Some(line)));
        assert!(
            app.settle(|a| a.active_buffer().is_some_and(|b| b.path.ends_with("b.rs")))
                .await
        );
        // Dismissing the file removes its rows.
        click(&mut app, target(SearchPart::Dismiss(b.clone()), Some(1), Some(b)));
        assert_eq!(app.side_search(20, 40).count, 1);
    }

    /// An invalid regex shows its message in the header (no results under it), and the header
    /// counts that row.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_g_search_invalid_regex_shows_its_message() {
        let (_dir, mut app) = search_app().await;
        part(&mut app, SearchPart::Toggle(SearchCommand::ToggleRegex));
        part(&mut app, SearchPart::Input(Input::Query, 3));
        app.type_text("(");
        assert!(app.settle(|a| a.search_view.error.is_some()).await);
        let s = app.side_search(20, 40);
        assert!(s.error.as_deref().is_some_and(|e| !e.is_empty()));
        assert!(s.rows.is_empty() && s.count == 0);
        // Query and the message: no summary under an error.
        assert!(s.summary.is_none());
        assert_eq!(s.list_rows, 20 - 2);
    }

    /// The wheel over the list scrolls it and moves the hover to the row under the pointer.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_g_search_wheel_scrolls_the_list() {
        let (_dir, mut app) = search_app().await;
        // Three rows of room: the five rows scroll.
        assert_eq!(app.side_search(5, 40).rows.len(), 3);
        let t = target(SearchPart::Elsewhere, Some(0), None);
        mouse(&mut app, MouseEventKind::ScrollDown, t, 0);
        let s = app.side_search(5, 40);
        assert_eq!(s.scroll, 2);
        assert!(s.rows[0].hovered);
    }

    /// The Tools view's rows (jed's own log is always there) and a click selecting one.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_g_tools_rows_and_click() {
        let (_dir, mut app) = search_app().await;
        let t = app.side_tools(10);
        let jed = t.rows.iter().find(|r| r.name == "jed").expect("jed's row");
        assert_eq!((jed.mark.as_str(), jed.detail.as_str()), ("≡", "jed's own log"));
        assert_eq!(t.count, t.rows.len());
        let key = jed.key.clone();
        click(
            &mut app,
            MouseTarget::SidePanel(SideHit::Tools(Some(Some(key.clone())))),
        );
        let t = app.side_tools(10);
        assert!(t.rows.iter().any(|r| r.key == key && r.selected));
        // Below the rows: nothing, but the focus is the panel's.
        click(&mut app, MouseTarget::SidePanel(SideHit::Tools(Some(None))));
        assert_eq!(app.ui.focus, Focus::SidePanel);
        // The wheel over a short list stays put.
        mouse(
            &mut app,
            MouseEventKind::ScrollDown,
            MouseTarget::SidePanel(SideHit::Tools(None)),
            0,
        );
        assert_eq!(app.side_tools(10).scroll, 0);
    }
}
