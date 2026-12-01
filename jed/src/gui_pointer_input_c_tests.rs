//! gui_pointer_input-c ("fractional scrolling in the core"): a wheel event carries fractional
//! lines (`PointerKind::Wheel`), the core adds them up per scroll surface (`App::wheel_frac`)
//! and applies only the whole rows / columns, so a trackpad's small deltas cross a row when
//! together they add up to one, with no `ScrollUp` / `ScrollDown` event replayed inside the
//! core. These feed the same `MouseAction` a frontend builds (a pixel frontend divides its
//! pixels by its line height): the editor, an Explorer list, a diff tab, a horizontal wheel and
//! a scroll bar sharing its surface's fraction.

use crossterm::event::MouseEventKind;

use crate::app::App;
use crate::buffer::Buffer;
use crate::gui_c_tests::{text_app, text_target};
use crate::layout::{ScrollTarget, SidePanel};
use crate::milestone_tests::test_app;
use crate::mouse_target::{
    BarPoint, DiffPart, DiffPoint, EditorHit, MouseAction, MouseTarget, PointerKind, Special, ViewPoint, WheelUnit,
};

/// A wheel event of `dx` columns and `dy` rows, in fractional lines as a frontend measures them.
fn wheel(dx: f32, dy: f32) -> MouseAction {
    MouseAction {
        kind: PointerKind::Wheel {
            x: dx,
            y: dy,
            unit: WheelUnit::Lines,
        },
        ..MouseAction::new(MouseEventKind::Moved.into(), 0)
    }
}

fn top(app: &mut App) -> usize {
    app.active_mut().unwrap().1.top_line()
}

fn left(app: &App) -> usize {
    app.groups
        .get(app.groups.active)
        .unwrap()
        .active_tab()
        .unwrap()
        .view
        .left_col
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_c_the_editor_accumulates_fractional_rows() {
    let text: String = (0..200).map(|i| format!("line {i}\n")).collect();
    let (_d, mut app) = text_app(&text);
    crate::shell_tests::draw(&mut app, 100, 30);
    let t = text_target(&mut app, 0, 0);
    app.mouse_on(t.clone(), wheel(0.0, 0.4));
    app.mouse_on(t.clone(), wheel(0.0, 0.4));
    assert_eq!(top(&mut app), 0, "two 0.4-row wheels don't scroll a row yet");
    app.mouse_on(t.clone(), wheel(0.0, 0.4));
    assert_eq!(top(&mut app), 1, "the third crosses one row");
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_c_the_editor_scrolls_back_by_fractional_rows() {
    let text: String = (0..200).map(|i| format!("line {i}\n")).collect();
    let (_d, mut app) = text_app(&text);
    crate::shell_tests::draw(&mut app, 100, 30);
    let t = text_target(&mut app, 0, 0);
    app.mouse_on(t.clone(), wheel(0.0, 5.0));
    assert_eq!(top(&mut app), 5);
    app.mouse_on(t.clone(), wheel(0.0, -0.5));
    assert_eq!(top(&mut app), 5, "half a row up isn't a row");
    app.mouse_on(t, wheel(0.0, -0.6));
    assert_eq!(top(&mut app), 4, "and the two together scroll one back");
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_c_a_list_accumulates_fractional_rows() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..60 {
        std::fs::write(dir.path().join(format!("f{i:02}.txt")), "x\n").unwrap();
    }
    let mut app = test_app(dir.path(), Buffer::from_str("x\n"));
    app.test_start();
    assert!(
        app.settle(|a| a.explorer.row_count() >= 60).await,
        "the Explorer listed the files"
    );
    let target = MouseTarget::ExplorerRow(0);
    let bar = MouseTarget::ScrollBar(BarPoint {
        target: ScrollTarget::Side(SidePanel::Explorer),
        along: 4,
        len: 10,
        thumb: Some(true),
    });
    app.mouse_on(target.clone(), wheel(0.0, 0.4));
    app.mouse_on(bar, wheel(0.0, 0.4));
    assert_eq!(app.explorer.scroll, 0);
    app.mouse_on(target, wheel(0.0, 0.4));
    assert_eq!(app.explorer.scroll, 1, "the third 0.4 scrolls the list one row");
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_c_a_diff_tab_accumulates_fractional_rows() {
    let (_d, mut app) = crate::hscroll_tests::diff_app(200).await;
    let group = app.groups.active;
    let target = MouseTarget::Editor(EditorHit {
        group,
        view: ViewPoint::Diff(DiffPoint {
            part: DiffPart::None,
            button: None,
            revert: None,
            apply: None,
            cell: None,
        }),
        special: Special::None,
    });
    let top = |app: &App| app.group().active_diff().unwrap().top;
    app.mouse_on(target.clone(), wheel(0.0, 0.4));
    app.mouse_on(target.clone(), wheel(0.0, 0.4));
    assert_eq!(top(&app), 0);
    app.mouse_on(target, wheel(0.0, 0.4));
    assert_eq!(top(&app), 1, "the diff tab scrolls the same way");
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_c_a_horizontal_wheel_accumulates_fractional_columns() {
    let text = format!("{}\nshort\n", "x".repeat(200));
    let (_d, mut app) = text_app(&text);
    crate::shell_tests::draw(&mut app, 60, 20);
    let t = text_target(&mut app, 0, 0);
    app.mouse_on(t.clone(), wheel(0.5, 0.0));
    assert_eq!(left(&app), 0, "half a column doesn't move yet");
    app.mouse_on(t, wheel(0.5, 0.0));
    assert_eq!(left(&app), 1, "the second half moves one column");
    // The group's vertical bar scrolls the same tab, so a sideways wheel over it adds to the
    // same columns.
    let bar = MouseTarget::ScrollBar(BarPoint {
        target: ScrollTarget::Group(app.groups.active),
        along: 4,
        len: 10,
        thumb: Some(true),
    });
    app.mouse_on(bar.clone(), wheel(0.5, 0.0));
    assert_eq!(left(&app), 1, "half a column over the bar waits");
    app.mouse_on(bar, wheel(0.5, 0.0));
    assert_eq!(left(&app), 2, "the bar's columns add to the editor's");
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_c_a_preview_scroll_bar_accumulates_fractional_rows() {
    let (_d, _root, mut app) = crate::markdown_preview_tests::md_app().await;
    let source = crate::markdown_preview_tests::open_preview(&mut app).await;
    crate::markdown_preview_tests::draw(&mut app, 60, 10);
    let g = app
        .groups
        .ids()
        .into_iter()
        .find(|&id| id != source)
        .expect("the preview's group");
    let top = |app: &App| app.groups.get(g).unwrap().active_markdown().unwrap().top;
    let bar = MouseTarget::ScrollBar(BarPoint {
        target: ScrollTarget::Group(g),
        along: 4,
        len: 10,
        thumb: Some(true),
    });
    app.mouse_on(bar.clone(), wheel(0.0, 0.4));
    app.mouse_on(bar.clone(), wheel(0.0, 0.4));
    assert_eq!(top(&app), 0, "two 0.4-row wheels don't scroll the preview yet");
    app.mouse_on(bar, wheel(0.0, 0.4));
    assert_eq!(top(&app), 1, "the third crosses one row of the preview");
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_c_a_scroll_bar_shares_its_surfaces_fraction() {
    let text: String = (0..200).map(|i| format!("line {i}\n")).collect();
    let (_d, mut app) = text_app(&text);
    crate::shell_tests::draw(&mut app, 100, 30);
    let group = app.groups.active;
    let t = text_target(&mut app, 0, 0);
    let bar = MouseTarget::ScrollBar(BarPoint {
        target: ScrollTarget::Group(group),
        along: 4,
        len: 10,
        thumb: Some(true),
    });
    app.mouse_on(t, wheel(0.0, 0.6));
    assert_eq!(top(&mut app), 0);
    app.mouse_on(bar, wheel(0.0, 0.6));
    assert_eq!(top(&mut app), 1, "the bar adds to the editor's fraction, not its own");
}
