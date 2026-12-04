//! gui-c ("mouse targets"): the app's mouse handling takes what the pointer is over as a
//! frontend-neutral `MouseTarget` (`App::mouse_on`) and, during a drag, a `DragPoint`
//! (`drag_start` / `drag_move` / `drag_end`), not a screen cell and the last frame's `HitMap`.
//! These tests build the targets directly, as a pixel frontend would: a click places the cursor,
//! the click count picks the word / line, shift extends, a text drag selects, a divider drag
//! sets the split's ratio, the side border its width, a tab click activates and a tab drag
//! reorders, an Explorer row click selects / toggles, a scroll bar press and drag scroll, a list
//! row click gives the panel the keys and the wheel scrolls. The terminal frontend's resolver
//! (`app/mouse_hit.rs`) is covered by every existing test that draws and then clicks a cell.

use crossterm::event::{KeyModifiers, MouseButton, MouseEventKind};

use crate::app::tab_drag::TabDrop;
use crate::app::{App, Focus};
use crate::buffer::Buffer;
use crate::buffer::pos::{self, DisplayCol};
use crate::command::Command;
use crate::layout::{GroupId, ScrollTarget};
use crate::milestone_tests::test_app;
use crate::mouse_target::{
    BarPoint, DragPoint, EditorHit, MouseAction, MouseTarget, PanelHit, SideHit, Special, TextPoint, ViewPoint,
};
use crate::shell_tests::{dirs, draw, screen_text, shell_app};

const DOWN: MouseEventKind = MouseEventKind::Down(MouseButton::Left);
const DRAG: MouseEventKind = MouseEventKind::Drag(MouseButton::Left);
const UP: MouseEventKind = MouseEventKind::Up(MouseButton::Left);

/// A single press (or another event: its kind is all the count means to it).
fn action(kind: MouseEventKind) -> MouseAction {
    MouseAction::new(kind.into(), 1)
}

fn with(kind: MouseEventKind, modifiers: KeyModifiers) -> MouseAction {
    MouseAction {
        modifiers,
        ..action(kind)
    }
}

fn point(app: &mut App, line: usize, col: usize) -> TextPoint {
    let (buf, _) = app.active_mut().unwrap();
    let at = pos::byte_at_col(&buf.rope, line, DisplayCol(col), 4);
    TextPoint {
        line,
        at,
        col: DisplayCol(col),
        in_text: true,
        over: true,
        at_end: false,
        past_end: false,
        first_row: true,
        marker_col: false,
    }
}

pub(crate) fn text_target(app: &mut App, line: usize, col: usize) -> MouseTarget {
    let group = app.groups.active;
    let tp = point(app, line, col);
    MouseTarget::Editor(EditorHit {
        group,
        view: ViewPoint::Text(Some(tp)),
        special: Special::None,
    })
}

pub(crate) fn selection(app: &mut App) -> (usize, usize) {
    let s = app.active_mut().unwrap().1.selections.primary();
    (s.anchor.0, s.head.0)
}

pub(crate) fn text_app(text: &str) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = test_app(dir.path(), Buffer::from_str(text));
    app.test_start();
    (dir, app)
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_a_click_places_the_cursor_and_counts_make_words_and_lines() {
    let (_d, mut app) = text_app("alpha beta\ngamma delta\n");
    let t = text_target(&mut app, 0, 7);
    app.mouse_on(t.clone(), action(DOWN));
    assert_eq!(selection(&mut app), (7, 7));
    // A second click on the same spot selects the word, a third the line (the count the
    // frontend reports, not the core's own).
    app.mouse_on(t.clone(), MouseAction::new(DOWN.into(), 2));
    assert_eq!(selection(&mut app), (6, 10));
    app.mouse_on(t, MouseAction::new(DOWN.into(), 3));
    assert_eq!(selection(&mut app), (0, 11));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_shift_click_extends_the_selection() {
    let (_d, mut app) = text_app("alpha beta\ngamma delta\n");
    let from = text_target(&mut app, 0, 2);
    app.mouse_on(from, action(DOWN));
    let to = text_target(&mut app, 1, 3);
    let shift = with(DOWN, KeyModifiers::SHIFT);
    app.mouse_on(to, shift);
    assert_eq!(selection(&mut app), (2, 14));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_a_text_drag_selects_from_the_press_to_the_pointer() {
    let (_d, mut app) = text_app("alpha beta\ngamma delta\n");
    let press = text_target(&mut app, 0, 1);
    app.mouse_on(press, action(DOWN));
    // The drag follows the pointer by what the frontend resolves under it.
    let tp = point(&mut app, 1, 4);
    let over = MouseTarget::Nothing;
    app.drag_move(&over, DragPoint::Text(Some(tp)), action(DRAG));
    assert_eq!(selection(&mut app), (1, 15));
    // Back before the press: the anchor stays.
    let tp = point(&mut app, 0, 0);
    app.drag_move(&over, DragPoint::Text(Some(tp)), action(DRAG));
    assert_eq!(selection(&mut app), (1, 0));
    app.drag_end(&over, DragPoint::None, action(UP));
    // The drag is over: another move changes nothing.
    let tp = point(&mut app, 1, 4);
    app.drag_move(&over, DragPoint::Text(Some(tp)), action(DRAG));
    assert_eq!(selection(&mut app), (1, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_the_wheel_scrolls_the_editor_under_it() {
    let text: String = (0..200).map(|i| format!("line {i}\n")).collect();
    let (_d, mut app) = text_app(&text);
    draw(&mut app, 100, 30);
    let t = text_target(&mut app, 0, 0);
    let top = |app: &mut App| app.active_mut().unwrap().1.top_line();
    assert_eq!(top(&mut app), 0);
    app.mouse_on(t.clone(), action(MouseEventKind::ScrollDown));
    assert_eq!(top(&mut app), 3);
    app.mouse_on(t, action(MouseEventKind::ScrollUp));
    assert_eq!(top(&mut app), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_a_scroll_bar_press_and_drag_scroll_the_view() {
    let text: String = (0..400).map(|i| format!("line {i}\n")).collect();
    let (_d, mut app) = text_app(&text);
    draw(&mut app, 100, 30);
    let g = app.groups.active;
    let top = |app: &mut App| app.active_mut().unwrap().1.top_line();
    // A press on the track, away from the thumb: the view jumps so the thumb centres there.
    let bar = BarPoint {
        target: ScrollTarget::Group(g),
        along: 12,
        len: 24,
        thumb: Some(false),
    };
    app.mouse_on(MouseTarget::ScrollBar(bar), action(DOWN));
    let jumped = top(&mut app);
    assert!(jumped > 100, "the thumb centred on the middle of the track: {jumped}");
    // Dragging further down the track scrolls on.
    let over = MouseTarget::Nothing;
    app.drag_move(&over, DragPoint::ScrollBar { along: 20, len: 24 }, action(DRAG));
    assert!(top(&mut app) > jumped);
    // Past the track's end clamps to the end of the text.
    app.drag_move(&over, DragPoint::ScrollBar { along: 90, len: 24 }, action(DRAG));
    let last = top(&mut app);
    assert!(last > 300 && last <= 400, "{last}");
    app.drag_end(&over, DragPoint::None, action(UP));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_the_side_border_drag_sets_the_width_to_at_least_the_minimum() {
    let (_d, mut app) = text_app("x\n");
    draw(&mut app, 100, 30);
    app.mouse_on(MouseTarget::SideBorder, action(DOWN));
    let over = MouseTarget::Nothing;
    app.drag_move(&over, DragPoint::SideWidth(40), action(DRAG));
    assert_eq!(app.ui.side_width, 40);
    app.drag_move(&over, DragPoint::SideWidth(2), action(DRAG));
    assert_eq!(app.ui.side_width, crate::layout::MIN_SIDE_WIDTH);
    app.drag_end(&over, DragPoint::None, action(UP));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_a_divider_drag_sets_the_splits_ratio() {
    let (_d, mut app) = text_app("x\n");
    app.test_execute(Command::SplitRight);
    draw(&mut app, 120, 30);
    let widths = |app: &App| app.hits.groups.iter().map(|g| g.editor.width).collect::<Vec<_>>();
    let before = widths(&app);
    assert_eq!(before.len(), 2);
    let divider = app.hits.dividers[0].clone();
    app.mouse_on(MouseTarget::Divider(divider.id.clone()), action(DOWN));
    let over = MouseTarget::Nothing;
    app.drag_move(&over, DragPoint::Divider(0.25), action(DRAG));
    app.drag_end(&over, DragPoint::None, action(UP));
    draw(&mut app, 120, 30);
    let after = widths(&app);
    assert!(
        after[0] * 2 < after[1],
        "the first group is about a third of the second: {after:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_a_tab_click_activates_it_and_a_tab_drag_reorders() {
    let (_d, mut app) = text_app("x\n");
    app.test_execute(Command::NewUntitledFile);
    app.test_execute(Command::NewUntitledFile);
    let g: GroupId = app.groups.active;
    let identities = |app: &App| -> Vec<_> { app.group().tabs.iter().map(crate::group::Tab::identity).collect() };
    let [a, b, c] = <[_; 3]>::try_from(identities(&app)).unwrap();
    assert_eq!(app.group().active, 2);
    app.mouse_on(MouseTarget::Tab(g, 0), action(DOWN));
    assert_eq!(app.group().active, 0);
    // Dragging it past the last tab and letting go moves it there.
    let over = MouseTarget::Nothing;
    let drop = DragPoint::Tab(Some(TabDrop::TabBar { group: g, index: 3 }));
    app.drag_move(&over, drop.clone(), action(DRAG));
    app.drag_end(&over, drop, action(UP));
    assert_eq!(identities(&app), vec![b, c, a]);
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_an_explorer_row_click_selects_a_file_and_toggles_a_folder() {
    let (_d, root, state) = dirs();
    std::fs::create_dir(root.join("sub")).unwrap();
    std::fs::write(root.join("sub").join("inner.txt"), "x").unwrap();
    std::fs::write(root.join("top.txt"), "x").unwrap();
    let mut app = shell_app(&root, &state);
    let names = |app: &App| -> Vec<String> {
        app.explorer
            .rows()
            .iter()
            .map(|r| r.entry.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    };
    assert!(app.settle(|a| names(a).contains(&"top.txt".to_string())).await);
    let index = |app: &App, name: &str| names(app).iter().position(|n| n == name).unwrap();
    // A file: selected.
    let file = index(&app, "top.txt");
    app.mouse_on(MouseTarget::ExplorerRow(file), action(DOWN));
    assert_eq!(app.explorer.selected, Some(root.join("top.txt")));
    assert_eq!(app.ui.focus, Focus::SidePanel);
    // A folder: opens on a single click, its children list.
    let dir = index(&app, "sub");
    app.mouse_on(MouseTarget::ExplorerRow(dir), MouseAction::new(DOWN.into(), 0));
    assert!(app.settle(|a| names(a).contains(&"inner.txt".to_string())).await);
    // And closes on the next.
    let dir = index(&app, "sub");
    app.mouse_on(MouseTarget::ExplorerRow(dir), MouseAction::new(DOWN.into(), 0));
    assert!(app.settle(|a| !names(a).contains(&"inner.txt".to_string())).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_a_panel_list_click_gives_the_panel_the_keys() {
    let (_d, mut app) = text_app("x\n");
    app.test_execute(Command::ToggleProblems);
    app.ui.focus = Focus::Editor;
    let hit = PanelHit {
        row: Some((std::path::PathBuf::from("nowhere.rs"), 0)),
        term: None,
    };
    app.mouse_on(MouseTarget::Panel(hit), action(DOWN));
    assert_eq!(app.ui.focus, Focus::Panel);
    // A side panel's blank space gives its view the keys the same way.
    app.ui.focus = Focus::Editor;
    app.mouse_on(MouseTarget::SidePanel(SideHit::Plain), action(DOWN));
    assert_eq!(app.ui.focus, Focus::SidePanel);
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_a_word_drag_back_past_its_anchor_keeps_the_whole_word() {
    let (_d, mut app) = text_app("alpha beta\ngamma delta\n");
    let t = text_target(&mut app, 0, 7);
    app.mouse_on(t.clone(), action(DOWN));
    app.mouse_on(t, MouseAction::new(DOWN.into(), 2));
    assert_eq!(selection(&mut app), (6, 10));
    let over = MouseTarget::Nothing;
    // Before the word: the whole word stays selected, the head at the pointer.
    let tp = point(&mut app, 0, 1);
    app.drag_move(&over, DragPoint::Text(Some(tp)), action(DRAG));
    assert_eq!(selection(&mut app), (10, 0));
    // After it: from the word's start, rounded out to the word under the pointer.
    let tp = point(&mut app, 1, 2);
    app.drag_move(&over, DragPoint::Text(Some(tp)), action(DRAG));
    assert_eq!(selection(&mut app), (6, 16));
    app.drag_end(&over, DragPoint::None, action(UP));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_a_line_drag_back_past_its_anchor_keeps_the_whole_line() {
    let (_d, mut app) = text_app("alpha beta\ngamma delta\nzeta\n");
    let t = text_target(&mut app, 1, 3);
    for count in 1..=3 {
        app.mouse_on(t.clone(), MouseAction::new(DOWN.into(), count));
    }
    let (start, end) = selection(&mut app);
    assert!(start == 11 && end > 11, "the line is selected: {start}..{end}");
    // Above it: the whole line stays selected, the head at the pointer.
    let tp = point(&mut app, 0, 2);
    app.drag_move(&MouseTarget::Nothing, DragPoint::Text(Some(tp)), action(DRAG));
    assert_eq!(selection(&mut app), (end, 2));
    // Below it: from the line's start.
    let tp = point(&mut app, 2, 2);
    app.drag_move(&MouseTarget::Nothing, DragPoint::Text(Some(tp)), action(DRAG));
    assert_eq!(selection(&mut app), (start, 25));
    app.drag_end(&MouseTarget::Nothing, DragPoint::None, action(UP));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_a_press_ends_a_stale_drag_whose_release_never_came() {
    let (_d, mut app) = text_app("alpha beta\ngamma delta\n");
    let press = text_target(&mut app, 0, 1);
    app.mouse_on(press, action(DOWN));
    assert_eq!(selection(&mut app), (1, 1));
    // The release was lost; a press that arms no drag (the side panel's blank space) comes.
    app.mouse_on(MouseTarget::SidePanel(SideHit::Plain), MouseAction::new(DOWN.into(), 0));
    let before = selection(&mut app);
    let tp = point(&mut app, 1, 4);
    app.drag_move(&MouseTarget::Nothing, DragPoint::Text(Some(tp)), action(DRAG));
    assert_eq!(
        selection(&mut app),
        before,
        "the old text drag must not follow the pointer"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_a_side_border_drag_through_the_terminal_sets_the_exact_width() {
    let (_d, mut app) = text_app("x\n");
    draw(&mut app, 100, 30);
    let side = app.hits.regions.side.unwrap();
    let border = side.x + side.width - 1;
    app.mouse(DOWN, border, 10);
    app.mouse(DRAG, 40, 10);
    // The border sits on the width's last column: the pointer's column plus one, from the left edge.
    assert_eq!(app.ui.side_width, 40 + 1 - side.x);
    app.mouse(UP, 40, 10);
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_a_report_drag_press_outside_its_area_ends_the_stale_drag() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    let presses = |app: &App| screen_text(app).matches("^[[<0;").count();
    assert!(
        app.group()
            .active_shell()
            .unwrap()
            .run
            .write(b"printf '\\033[?1000h\\033[?1006h'; cat\n")
    );
    assert!(
        app.settle(|a| {
            let run = &a.group().active_shell().unwrap().run;
            run.screen().screen().mouse_protocol_mode() != vt100::MouseProtocolMode::None
        })
        .await,
        "the program asked for the mouse:\n{}",
        screen_text(&app)
    );
    drop(draw(&mut app, 100, 30));
    let area = app.hits.group(app.groups.active).unwrap().editor;
    let status = app.screen.1 - 1;
    let (x, y) = (area.x + 2, area.y + 2);
    // A press inside is the program's and arms its drag; its release is lost, then a press
    // outside the area (the status bar) ends that drag and is not sent on.
    app.mouse(DOWN, x, y);
    assert!(app.settle(|a| presses(a) == 1).await, "{}", screen_text(&app));
    app.mouse(DOWN, x, status);
    // A press inside again is reported: two presses and one release in all, so the outside one never reached the program.
    app.mouse(UP, x, y);
    app.mouse(DOWN, x, y);
    assert!(app.settle(|a| presses(a) >= 3).await, "{}", screen_text(&app));
    assert_eq!(presses(&app), 3, "{}", screen_text(&app));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_c_back_and_forward_buttons_clear_the_tab_tooltip_rest() {
    let (_d, mut app) = text_app("x\n");
    draw(&mut app, 100, 30);
    let (x, y) = {
        let g = app.hits.group(app.groups.active).unwrap();
        (g.tabs[0].x0 + 1, g.tab_bar.y)
    };
    app.mouse(MouseEventKind::Moved, x, y);
    assert!(app.tab_tip.deadline().is_some());
    app.mouse(MouseEventKind::Down(MouseButton::Back), x, y);
    assert!(app.tab_tip.deadline().is_none(), "any other event clears the rest");
}

/// A target resolved before an edit shortened the text (a touch tap replays the press made up to
/// a hold earlier; a reload or format may land in between): the click clamps into the text and
/// the gutter marker lookup stays in range, instead of panicking on a position past the end.
#[tokio::test(flavor = "multi_thread")]
async fn gui_c_a_target_older_than_an_edit_clamps_into_the_text() {
    let (_d, mut app) = text_app("alpha beta\ngamma delta\nthird line here\n");
    let mut stale = text_target(&mut app, 2, 8);
    if let MouseTarget::Editor(EditorHit {
        view: ViewPoint::Text(Some(tp)),
        ..
    }) = &mut stale
    {
        tp.marker_col = true;
    }
    app.test_execute(Command::SelectAll);
    app.test_execute(Command::DeleteLeft);
    assert_eq!(app.active_buffer().unwrap().rope.len(), 0);
    for count in [1u8, 2, 3] {
        app.mouse_on(stale.clone(), MouseAction::new(DOWN.into(), count));
        assert_eq!(selection(&mut app), (0, 0), "click count {count}");
    }
    // A box selection to the stale line clamps too.
    app.mouse_on(stale, with(DOWN, KeyModifiers::SHIFT | KeyModifiers::ALT));
    assert_eq!(selection(&mut app), (0, 0));
}

/// An Explorer row dragged onto a folder row moves the file into it; the drop target is what
/// the frontend resolves under the pointer (`DragPoint::Target`), the release moves it.
#[tokio::test(flavor = "multi_thread")]
async fn gui_c_an_explorer_drag_moves_a_file_into_the_folder_under_the_pointer() {
    let (_d, root, state) = dirs();
    std::fs::create_dir(root.join("sub")).unwrap();
    std::fs::write(root.join("top.txt"), "x").unwrap();
    let mut app = shell_app(&root, &state);
    let index = |app: &App, name: &str| {
        app.explorer
            .rows()
            .iter()
            .position(|r| r.entry.path.file_name().is_some_and(|n| n == name))
    };
    assert!(
        app.settle(|a| index(a, "top.txt").is_some() && index(a, "sub").is_some())
            .await
    );
    let over = MouseTarget::Nothing;
    // Onto the folder's row.
    let (file, folder) = (index(&app, "top.txt").unwrap(), index(&app, "sub").unwrap());
    app.mouse_on(MouseTarget::ExplorerRow(file), action(DOWN));
    let drop = DragPoint::Target(Box::new(MouseTarget::ExplorerRow(folder)));
    app.drag_move(&over, drop.clone(), action(DRAG));
    app.drag_end(&over, drop, action(UP));
    assert!(
        app.settle(|_| root.join("sub").join("top.txt").exists() && !root.join("top.txt").exists())
            .await
    );
    // Onto the side panel's blank space: the workspace root, so it moves back out.
    let inner = |a: &App| {
        a.explorer
            .rows()
            .iter()
            .position(|r| r.entry.path == root.join("sub").join("top.txt"))
    };
    assert!(app.settle(|a| index(a, "sub").is_some()).await);
    let folder = index(&app, "sub").unwrap();
    app.mouse_on(MouseTarget::ExplorerRow(folder), MouseAction::new(DOWN.into(), 0));
    assert!(app.settle(|a| inner(a).is_some()).await);
    let nested = inner(&app).unwrap();
    app.mouse_on(MouseTarget::ExplorerRow(nested), MouseAction::new(DOWN.into(), 0));
    let drop = DragPoint::Target(Box::new(MouseTarget::SidePanel(SideHit::Plain)));
    app.drag_move(&over, drop.clone(), action(DRAG));
    app.drag_end(&over, drop, action(UP));
    assert!(
        app.settle(|_| root.join("top.txt").exists() && !root.join("sub").join("top.txt").exists())
            .await
    );
}

/// An open cheat sheet has every mouse event first, the back / forward buttons too: a Back press
/// inside it does nothing, one outside closes it, and neither navigates the editor under it.
#[tokio::test(flavor = "multi_thread")]
async fn gui_c_back_buttons_belong_to_an_open_overlay() {
    use crate::mouse_target::OverlayPart;
    const BACK: MouseEventKind = MouseEventKind::Down(MouseButton::Back);
    let (_d, mut app) = text_app("x\n");
    app.test_execute(Command::NewUntitledFile);
    assert_eq!(app.group().active, 1);
    // Without an overlay Back navigates to the first file.
    app.mouse_on(MouseTarget::Nothing, action(BACK));
    assert_eq!(app.group().active, 0, "Back navigates when nothing is open");
    let g = app.groups.active;
    app.mouse_on(MouseTarget::Tab(g, 1), action(DOWN));
    assert_eq!(app.group().active, 1);

    app.test_execute(Command::CheatSheet);
    assert!(app.cheat_sheet.is_some());
    app.mouse_on(MouseTarget::CheatSheet(OverlayPart::Inside), action(BACK));
    assert_eq!(app.group().active, 1, "a Back press inside the sheet does nothing");
    assert!(app.cheat_sheet.is_some());
    app.mouse_on(MouseTarget::CheatSheet(OverlayPart::Outside), action(BACK));
    assert_eq!(app.group().active, 1, "one outside only closes it");
    assert!(app.cheat_sheet.is_none());
}
