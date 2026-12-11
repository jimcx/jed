//! gui-f, jed's half ("tabs and groups"): what the `jed::gui` facade gives jed-gui to draw and
//! drive every group. The split tree's layout in cells (`test_frame`: each group's tab bar
//! model and editor area, the dividers), the tab bar's content (dirty marks, group numbers,
//! overflow arrows), the core handling the targets a frontend resolves (tabs, `×`, arrows,
//! dividers, through `workspace_mouse`) and the editors' content (`group_content_target`), a
//! divider drag changing the ratio, a tab dropped on an editor's edge splitting its group, and
//! the splash an empty group shows. jed-gui's `gui_f_*` / `gui_native_chrome_*` tests press the
//! chrome's pixels.

use crossterm::event::{MouseButton, MouseEventKind};

use crate::app::{App, GroupContent, TabDrop};
use crate::buffer::pos::ByteIdx;
use crate::command::Command;
use crate::gui_native_chrome_tests::{TestFrame, test_frame};
use crate::layout::DropSide;
use crate::mouse_target::{DragPoint, MouseTarget};
use crate::tab_bar::Op;
use crate::{Loaded, splash};

/// A started scratch app with `names` open as tabs of one group (the first active last opened).
async fn app_with_tabs(names: &[&str]) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Vec::new();
    for name in names {
        let p = dir.path().join(name);
        std::fs::write(&p, format!("text of {name}\n")).unwrap();
        paths.push(p);
    }
    let mut app = Loaded::scratch(dir.path(), None).unwrap().into_app_gui();
    app.begin();
    // One at a time, so the tabs are in `names`' order (reads finish in any order).
    for (i, p) in paths.into_iter().enumerate() {
        app.test_open_file(p);
        assert!(app.settle(|a| a.groups.active_group().tabs.len() == i + 1).await);
    }
    (dir, app)
}

/// Every text the bar's operations draw, in order.
fn bar_texts(frame: &TestFrame, group: usize) -> Vec<String> {
    frame.groups[group]
        .tab_bar
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Text { text, .. } => Some(text.clone()),
            Op::Fill { .. } => None,
        })
        .collect()
}

/// A press and release over the content at window cell (`x`, `y`).
fn click(app: &mut App, frame: &TestFrame, x: u16, y: u16) {
    frame.click(app, i32::from(x), i32::from(y));
}

/// A drag event at window cell (`x`, `y`) carrying `point` (what the frontend resolved the drag
/// to), over the content target there.
fn drag_event(app: &mut App, frame: &TestFrame, kind: MouseEventKind, (x, y): (i32, i32), point: DragPoint) {
    let target = frame.content_target(app, x, y);
    frame.send(app, kind, (x, y), target, point);
}

/// A press and release on chrome the frontend resolved to `target` at window cell (`x`, `y`).
fn press(app: &mut App, frame: &TestFrame, target: MouseTarget, (x, y): (i32, i32)) {
    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    ] {
        frame.send(app, kind, (x, y), target.clone(), DragPoint::None);
    }
}

/// One group fills the area: a one-row bar over the editor, no dividers, no group number.
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_one_group_is_a_bar_over_its_editor() {
    let (_dir, mut app) = app_with_tabs(&["a.txt"]).await;
    let frame = test_frame(&mut app, 60, 20);
    assert!(frame.dividers.is_empty());
    let g = &frame.groups[0];
    assert_eq!((g.bar.y, g.bar.height, g.bar.width), (0, 1, 60));
    assert_eq!((g.editor.y, g.editor.height), (1, 19));
    assert!(g.active);
    assert_eq!(g.content, GroupContent::Text);
    assert_eq!(bar_texts(&frame, 0), ["a.txt", "×"], "the name and its close mark");
}

/// A split gives two groups side by side with a one-cell divider between and each bar numbered.
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_split_lays_out_two_groups_and_a_divider() {
    let (_dir, mut app) = app_with_tabs(&["a.txt", "b.txt"]).await;
    app.test_execute(Command::SplitRight);
    let frame = test_frame(&mut app, 81, 20);
    assert_eq!(frame.groups.len(), 2);
    assert_eq!(frame.dividers.len(), 1);
    let (left, right) = (&frame.groups[0], &frame.groups[1]);
    let d = frame.dividers[0].rect;
    assert_eq!(left.bar.x + left.bar.width, d.x, "the divider follows the left group");
    assert_eq!(d.x + d.width, right.bar.x, "and the right group follows it");
    assert_eq!(left.bar.width + d.width + right.bar.width, 81);
    assert!(bar_texts(&frame, 0).contains(&"1".to_string()));
    assert!(bar_texts(&frame, 1).contains(&"2".to_string()));
    assert_eq!(
        frame.groups.iter().filter(|g| g.active).count(),
        1,
        "one group has the focus"
    );
}

/// An unsaved buffer's tab shows `●` where a clean one shows `×`.
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_dirty_tabs_show_a_dot() {
    let (_dir, mut app) = app_with_tabs(&["a.txt", "b.txt"]).await;
    app.type_text("x");
    let frame = test_frame(&mut app, 60, 10);
    let texts = bar_texts(&frame, 0);
    assert!(texts.contains(&"●".to_string()), "the edited tab: {texts:?}");
    assert!(texts.contains(&"×".to_string()), "the other tab: {texts:?}");
}

/// Tabs wider than the bar scroll behind `‹` / `›` arrows, and the active tab is revealed.
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_overflowing_tabs_get_arrows_and_reveal_the_active_one() {
    let names: Vec<String> = (0..6).map(|i| format!("file-number-{i}.txt")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let (_dir, mut app) = app_with_tabs(&refs).await;
    let frame = test_frame(&mut app, 50, 10);
    let hit = &frame.groups[0].tab_bar.hit;
    assert!(hit.arrows.is_some(), "six long names overflow 50 cells");
    let texts = bar_texts(&frame, 0);
    assert!(texts.contains(&"‹".to_string()) && texts.contains(&"›".to_string()));
    assert!(
        hit.tabs.iter().any(|t| t.index == 5),
        "the last opened tab is active, so it is shown"
    );
    assert!(hit.tabs.iter().all(|t| t.x1 <= 50));
}

/// A click on `‹` scrolls the bar back to earlier tabs and one on `›` forward again.
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_clicking_the_arrows_scrolls_the_tabs() {
    let names: Vec<String> = (0..6).map(|i| format!("file-number-{i}.txt")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let (_dir, mut app) = app_with_tabs(&refs).await;
    let shown =
        |frame: &TestFrame| -> Vec<usize> { frame.groups[0].tab_bar.hit.tabs.iter().map(|t| t.index).collect() };
    let frame = test_frame(&mut app, 50, 10);
    let before = shown(&frame);
    let scroll = app.groups.active_group().scroll;
    assert!(scroll > 0, "the last tab is revealed, so the bar starts scrolled");
    let (id, back) = (
        frame.groups[0].id,
        frame.groups[0].tab_bar.hit.arrows.clone().unwrap().back,
    );
    press(
        &mut app,
        &frame,
        MouseTarget::TabArrow(id, false),
        (i32::from(back.start), 0),
    );
    assert_eq!(app.groups.active_group().scroll, scroll - 1, "‹ scrolled back one tab");
    let frame = test_frame(&mut app, 50, 10);
    let after_back = shown(&frame);
    assert_ne!(after_back, before, "other tabs are shown");
    assert!(
        after_back.iter().min() < before.iter().min(),
        "earlier ones: {after_back:?}"
    );
    let forward = frame.groups[0].tab_bar.hit.arrows.clone().unwrap().forward;
    press(
        &mut app,
        &frame,
        MouseTarget::TabArrow(id, true),
        (i32::from(forward.start), 0),
    );
    assert_eq!(app.groups.active_group().scroll, scroll, "› scrolled forward again");
    assert_eq!(shown(&test_frame(&mut app, 50, 10)), before);
}

/// Pressing a tab activates it; its `×` closes it; the pointer over the bar elsewhere focuses the
/// group.
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_clicking_a_tab_activates_it_and_its_x_closes_it() {
    let (_dir, mut app) = app_with_tabs(&["a.txt", "b.txt", "c.txt"]).await;
    let frame = test_frame(&mut app, 60, 10);
    assert_eq!(app.groups.active_group().active, 2);
    let (id, first) = (frame.groups[0].id, frame.groups[0].tab_bar.hit.tabs[0]);
    press(
        &mut app,
        &frame,
        MouseTarget::Tab(id, first.index),
        (i32::from(first.x0 + 1), 0),
    );
    assert_eq!(app.groups.active_group().active, 0, "the press activated the first tab");
    let frame = test_frame(&mut app, 60, 10);
    let second = frame.groups[0].tab_bar.hit.tabs[1];
    press(
        &mut app,
        &frame,
        MouseTarget::TabClose(id, second.index),
        (i32::from(second.close_x0), 0),
    );
    assert_eq!(app.groups.active_group().tabs.len(), 2, "the × closed b.txt");
}

/// A press on another group's editor focuses that group.
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_a_press_in_another_group_focuses_it() {
    let (_dir, mut app) = app_with_tabs(&["a.txt", "b.txt"]).await;
    app.test_execute(Command::SplitRight);
    let before = app.groups.active;
    let frame = test_frame(&mut app, 81, 20);
    let other = frame.groups.iter().find(|g| g.id != before).unwrap();
    click(&mut app, &frame, other.editor.x + 2, other.editor.y + 2);
    assert_eq!(app.groups.active, other.id);
}

/// A press in the second of two groups resolves that group's own grid, not the first's: the two
/// buffers' line-number gutters differ, so the click lands at its text column only when the
/// group's own `GroupHits` is used.
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_a_press_in_another_group_uses_its_own_grid() {
    let dir = tempfile::tempdir().unwrap();
    let one = dir.path().join("one.txt");
    std::fs::write(&one, "alpha\n").unwrap();
    let mut app = Loaded::scratch(dir.path(), None).unwrap().into_app_gui();
    app.begin();
    app.test_open_file(one);
    assert!(app.settle(|a| a.groups.active_group().tabs.len() == 1).await);
    app.test_execute(Command::SplitRight);
    // The new (focused) group opens a long file: four line-number digits widen its gutter past
    // the first group's one-line file (the digits have a minimum of three).
    let many = dir.path().join("many.txt");
    std::fs::write(&many, (0..2000).map(|i| format!("line {i}\n")).collect::<String>()).unwrap();
    app.test_open_file(many);
    assert!(app.settle(|a| a.groups.active_group().tabs.len() == 2).await);
    let frame = test_frame(&mut app, 81, 24);
    let (first, second) = (&frame.groups[0], &frame.groups[1]);
    let (g0, g1) = (
        frame
            .layouts
            .get(first.id)
            .expect("the first group's grid")
            .grid
            .gutter_cols,
        frame
            .layouts
            .get(second.id)
            .expect("the second group's grid")
            .grid
            .gutter_cols,
    );
    assert_ne!(g0, g1, "the two groups' grids differ");
    // Text column 2 of the second group's first line, through its own gutter.
    let at = (second.editor.x + g1 as u16 + 2, second.editor.y);
    frame.click(&mut app, i32::from(at.0), i32::from(at.1));
    assert_eq!(app.groups.active, second.id, "the press focused the second group");
    let tab = app.group().active_tab().expect("a text tab");
    assert_eq!(
        tab.view.selections.primary().head,
        ByteIdx(2),
        "the caret is at the clicked text column, not at the first group's grid's column"
    );
}

/// Dragging a divider sets the split's ratio from the pointer.
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_dragging_a_divider_moves_it() {
    let (_dir, mut app) = app_with_tabs(&["a.txt", "b.txt"]).await;
    app.test_execute(Command::SplitRight);
    let frame = test_frame(&mut app, 81, 20);
    let d = frame.dividers[0].rect;
    let divider = MouseTarget::Divider(frame.dividers[0].id.clone());
    let ratio = frame.dividers[0].ratio_at(20, 5);
    frame.send(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        (i32::from(d.x), 5),
        divider,
        DragPoint::None,
    );
    let over = frame.content_target(&mut app, 20, 5);
    frame.send(
        &mut app,
        MouseEventKind::Drag(MouseButton::Left),
        (20, 5),
        over.clone(),
        DragPoint::Divider(ratio),
    );
    frame.send(
        &mut app,
        MouseEventKind::Up(MouseButton::Left),
        (20, 5),
        over,
        DragPoint::Divider(ratio),
    );
    let after = test_frame(&mut app, 81, 20);
    let moved = after.dividers[0].rect;
    assert!(moved.x < d.x - 10, "the divider moved from {} to {}", d.x, moved.x);
    assert!((18..=22).contains(&moved.x), "and sits at the pointer: {}", moved.x);
}

/// A tab dropped on the right edge of its group's editor splits the group and takes the tab.
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_a_tab_dropped_on_an_editor_edge_splits() {
    let (_dir, mut app) = app_with_tabs(&["a.txt", "b.txt"]).await;
    let frame = test_frame(&mut app, 80, 20);
    let id = frame.groups[0].id;
    let tab = frame.groups[0].tab_bar.hit.tabs[1];
    let editor = frame.groups[0].editor;
    let drop = TabDrop::Editor {
        group: id,
        side: Some(DropSide::Right),
    };
    frame.send(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        (i32::from(tab.x0 + 1), 0),
        MouseTarget::Tab(frame.groups[0].id, tab.index),
        DragPoint::None,
    );
    drag_event(
        &mut app,
        &frame,
        MouseEventKind::Drag(MouseButton::Left),
        (i32::from(editor.x + editor.width - 2), 10),
        DragPoint::Tab(Some(drop)),
    );
    assert_eq!(
        app.tab_drop_zone(id),
        Some(Some(DropSide::Right)),
        "the right half is shaded"
    );
    drag_event(
        &mut app,
        &frame,
        MouseEventKind::Up(MouseButton::Left),
        (i32::from(editor.x + editor.width - 2), 10),
        DragPoint::Tab(Some(drop)),
    );
    let after = test_frame(&mut app, 81, 20);
    assert_eq!(after.groups.len(), 2, "the drop split the group");
    assert_eq!(app.groups.get(after.groups[0].id).unwrap().tabs.len(), 1);
    assert_eq!(app.groups.get(after.groups[1].id).unwrap().tabs.len(), 1);
}

/// A tab dropped in another group's bar moves there.
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_a_tab_dropped_on_another_bar_moves() {
    let (_dir, mut app) = app_with_tabs(&["a.txt", "b.txt"]).await;
    app.test_execute(Command::SplitRight);
    let frame = test_frame(&mut app, 81, 20);
    let (from, to) = (frame.groups[0].id, frame.groups[1].id);
    let tab = frame.groups[0].tab_bar.hit.tabs[0];
    let target = frame.groups[1].bar;
    let drop = TabDrop::TabBar { group: to, index: 0 };
    frame.send(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        (i32::from(tab.x0 + 1), 0),
        MouseTarget::Tab(frame.groups[0].id, tab.index),
        DragPoint::None,
    );
    drag_event(
        &mut app,
        &frame,
        MouseEventKind::Drag(MouseButton::Left),
        (i32::from(target.x + 1), 0),
        DragPoint::Tab(Some(drop)),
    );
    drag_event(
        &mut app,
        &frame,
        MouseEventKind::Up(MouseButton::Left),
        (i32::from(target.x + 1), 0),
        DragPoint::Tab(Some(drop)),
    );
    let n = |id| app.groups.get(id).map_or(0, |g| g.tabs.len());
    assert_eq!(n(from) + n(to), 3, "split copies the active tab; the drop moved one");
    assert!(n(to) >= 2, "the right group took the dragged tab");
}

/// A press on an empty group's splash focuses that group (there is no text to put a cursor in).
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_a_press_on_a_splash_focuses_its_group() {
    let (_dir, mut app) = app_with_tabs(&["a.txt"]).await;
    let first = app.groups.active;
    let empty = app.groups.split_empty(crate::layout::SplitDir::Right);
    app.groups.active = first;
    let frame = test_frame(&mut app, 81, 20);
    let g = frame.group(empty).expect("the empty group is laid out");
    assert_eq!(g.content, GroupContent::Splash);
    click(&mut app, &frame, g.editor.x + 3, g.editor.y + 3);
    assert_eq!(app.groups.active, empty);
}

/// A group with no tabs shows the splash.
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_an_empty_group_shows_the_splash() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = Loaded::scratch(dir.path(), None).unwrap().into_app_gui();
    app.begin();
    let frame = test_frame(&mut app, 80, 24);
    let g = &frame.groups[0];
    assert_eq!(g.content, GroupContent::Splash);
    let items = splash::items(g.editor.width, g.editor.height);
    assert!(items.iter().any(|i| i.text == splash::SUBTITLE));
    assert!(items.iter().all(|i| i.x < g.editor.width && i.y < g.editor.height));
    // Too small for the logo: just the subtitle; smaller than that, nothing.
    assert_eq!(splash::items(20, 3).len(), 1);
    assert!(splash::items(5, 3).is_empty());
}

/// Group editors lay out for any group, not just the focused one, and only the focused group
/// has a cursor.
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_every_group_has_rows_and_only_the_focused_one_a_cursor() {
    let (_dir, mut app) = app_with_tabs(&["a.txt", "b.txt"]).await;
    app.test_execute(Command::SplitRight);
    let frame = test_frame(&mut app, 81, 20);
    let rows = |i: usize| -> crate::editor_rows::EditorRows {
        frame.groups[i]
            .frame
            .as_ref()
            .and_then(|f| f.layout.as_ref())
            .expect("a text tab")
            .text_rows()
            .expect("a text tab")
            .clone()
    };
    let (a, b) = (rows(0), rows(1));
    let active = frame.groups.iter().position(|g| g.active).unwrap();
    let (focused, other) = if active == 0 { (&a, &b) } else { (&b, &a) };
    assert!(focused.cursor.is_some());
    assert!(other.cursor.is_none());
    let line: String = other.rows[0].runs.iter().map(|r| r.text.replace('·', " ")).collect();
    assert!(line.starts_with("text of "), "{line}");
}

/// A tab released above or left of the window (jed-gui forwards a release anywhere) is over
/// nothing: it neither moves within the bar nor splits a group.
#[tokio::test(flavor = "multi_thread")]
async fn gui_f_a_tab_released_outside_the_window_stays() {
    let (_dir, mut app) = app_with_tabs(&["a.txt", "b.txt"]).await;
    let before = bar_texts(&test_frame(&mut app, 80, 20), 0);
    for (x, y) in [(2, -3), (-3, 10)] {
        let frame = test_frame(&mut app, 80, 20);
        let tab = frame.groups[0].tab_bar.hit.tabs[1];
        frame.send(
            &mut app,
            MouseEventKind::Down(MouseButton::Left),
            (i32::from(tab.x0 + 1), 0),
            MouseTarget::Tab(frame.groups[0].id, tab.index),
            DragPoint::None,
        );
        drag_event(
            &mut app,
            &frame,
            MouseEventKind::Drag(MouseButton::Left),
            (x, y),
            DragPoint::Tab(None),
        );
        drag_event(
            &mut app,
            &frame,
            MouseEventKind::Up(MouseButton::Left),
            (x, y),
            DragPoint::Tab(None),
        );
        let after = test_frame(&mut app, 80, 20);
        assert_eq!(after.groups.len(), 1, "released at ({x}, {y}): no split");
        assert_eq!(
            bar_texts(&after, 0),
            before,
            "released at ({x}, {y}): the tabs kept their order"
        );
        assert!(after.groups[0].shade.is_none());
    }
}
