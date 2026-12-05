//! gui_smooth_scroll-a ("the model"): the part of the task's "done when" the core can show
//! headlessly. A pixel frontend (`App::gui`) hands the wheel's fractional rows to the view,
//! which keeps them as `top_frac` (carry, clamp, wrapped rows), `group_layout` lays out the
//! extra partly visible row, the TUI's wheel never sets an offset, and a text tab's vertical
//! scroll bar is measured and dragged in pixels. Editing while partly scrolled is
//! `view::tests::map_through_keeps_the_offset_so_the_text_stays_put`; the element's offset
//! drawing and clipping are `jed-gui`'s `gui_smooth_scroll_*` `#[gpui::test]`s.

use crossterm::event::{MouseButton, MouseEventKind};

use crate::app::App;
use crate::command::Command;
use crate::gui_c_tests::{text_app, text_target};
use crate::layout::ScrollTarget;
use crate::mouse_target::{BarPoint, DragPoint, MouseAction, MouseTarget, PointerKind};
use crate::scrollbar::MIN_THUMB_PX;

fn wheel(dx: f32, dy: f32) -> MouseAction {
    MouseAction {
        kind: PointerKind::Wheel { x: dx, y: dy },
        ..MouseAction::new(MouseEventKind::Moved.into(), 0)
    }
}

fn lines(n: usize) -> String {
    (0..n).map(|i| format!("line {i}\n")).collect()
}

/// (top line, top row, top fraction) of the active view.
fn top(app: &mut App) -> (usize, usize, f32) {
    let v = &app.active_mut().unwrap().1;
    (v.top_line(), v.top_row(), v.top_frac())
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_a_pixel_deltas_scroll_by_exactly_that_amount() {
    let (_d, mut app) = text_app(&lines(200));
    app.gui = true;
    crate::shell_tests::draw(&mut app, 100, 30);
    let t = text_target(&mut app, 0, 0);
    // A frontend divides pixels by its line height: 5 px of a 20 px row, then 55 more.
    app.mouse_on(t.clone(), wheel(0.0, 0.25));
    assert_eq!(top(&mut app), (0, 0, 0.25));
    app.mouse_on(t.clone(), wheel(0.0, 2.75));
    let (line, _, frac) = top(&mut app);
    assert_eq!(line, 3, "the carried row");
    assert!(frac.abs() < 1e-5, "exactly 3 rows: {frac}");
    app.mouse_on(t.clone(), wheel(0.0, -0.5));
    let (line, _, frac) = top(&mut app);
    assert_eq!(line, 2);
    assert!((frac - 0.5).abs() < 1e-5);
    app.mouse_on(t.clone(), wheel(0.0, -100.0));
    assert_eq!(top(&mut app), (0, 0, 0.0), "clamped at the first row");
    app.mouse_on(t, wheel(0.0, 5000.5));
    assert_eq!(top(&mut app), (200, 0, 0.0), "and at the last, with no partial row");
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_a_a_line_wheel_notch_is_the_settings_rows() {
    // gpui's `ScrollDelta::Lines` reaches the core as `mouse_wheel_scroll_lines` rows.
    let (_d, mut app) = text_app(&lines(200));
    app.gui = true;
    assert_eq!(app.settings.mouse_wheel_scroll_lines, 3, "the default");
    crate::shell_tests::draw(&mut app, 100, 30);
    let t = text_target(&mut app, 0, 0);
    let notch = app.settings.mouse_wheel_scroll_lines as f32;
    app.mouse_on(t, wheel(0.0, notch));
    assert_eq!(top(&mut app), (3, 0, 0.0));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_a_the_terminal_frontend_never_sets_an_offset() {
    let (_d, mut app) = text_app(&lines(200));
    crate::shell_tests::draw(&mut app, 100, 30);
    let t = text_target(&mut app, 0, 0);
    app.mouse_on(t.clone(), wheel(0.0, 2.6));
    assert_eq!(
        top(&mut app),
        (2, 0, 0.0),
        "whole rows only; the rest waits in `WheelFrac`"
    );
    app.mouse_on(t, wheel(0.0, 0.5));
    assert_eq!(top(&mut app), (3, 0, 0.0));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_a_wrapped_files_scroll_through_their_rows() {
    let long = format!("{}\nshort\n", "word ".repeat(60));
    let (_d, mut app) = text_app(&long);
    app.gui = true;
    app.test_execute(Command::ToggleWordWrap);
    crate::shell_tests::draw(&mut app, 40, 12);
    let t = text_target(&mut app, 0, 0);
    app.mouse_on(t.clone(), wheel(0.0, 2.5));
    assert_eq!(top(&mut app), (0, 2, 0.5), "two wrapped rows into the first line");
    app.mouse_on(t, wheel(0.0, 0.25));
    let (line, row, frac) = top(&mut app);
    assert_eq!((line, row), (0, 2));
    assert!((frac - 0.75).abs() < 1e-5);
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_a_a_partly_scrolled_view_lays_out_one_more_row() {
    let (_d, mut app) = text_app(&lines(200));
    app.gui = true;
    let group = app.groups.active;
    let rows_of = |app: &mut App| match app.group_layout(group, 80, 10).unwrap().rows {
        crate::app::GroupRows::Text(t) => (t.rows.len(), t.top_frac),
        _ => panic!("a text tab"),
    };
    assert_eq!(rows_of(&mut app), (10, 0.0));
    let t = text_target(&mut app, 0, 0);
    app.mouse_on(t, wheel(0.0, 3.4));
    let (n, frac) = rows_of(&mut app);
    assert_eq!(n, 11, "the partly visible bottom row");
    assert!((frac - 0.4).abs() < 1e-5);
    let crate::app::GroupRows::Text(t) = app.group_layout(group, 80, 10).unwrap().rows else {
        panic!("a text tab");
    };
    assert_eq!(
        t.rows[0].number.as_ref().unwrap().0.trim(),
        "4",
        "the first row is line 4 (1-based)"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_a_a_text_bar_is_pixel_precise() {
    let (_d, mut app) = text_app(&lines(200));
    app.gui = true;
    crate::shell_tests::draw(&mut app, 100, 30);
    let group = app.groups.active;
    let target = ScrollTarget::Group(group);
    assert!(app.bar_in_pixels(target));
    assert!(
        !app.bar_in_pixels(ScrollTarget::Columns(group)),
        "only the vertical bar"
    );
    // A 400 px track. Press on it at 200 px: the thumb centres there.
    let bar = |along| {
        MouseTarget::ScrollBar(BarPoint {
            target,
            along,
            len: 400,
            thumb: Some(false),
        })
    };
    app.mouse_on(
        bar(200),
        MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 1),
    );
    let max_top = app.target_scroll(target).unwrap().max_top;
    let thumb = |app: &mut App| {
        let frac = app.active_mut().unwrap().1.top_frac();
        app.target_scroll(target)
            .unwrap()
            .thumb_px(frac, 400.0, MIN_THUMB_PX)
            .unwrap()
    };
    let (start, len) = thumb(&mut app);
    assert!(
        (start + len / 2.0 - 200.0).abs() < 2.0,
        "centred on the pointer: {start} {len}"
    );
    // Drag 37 px further: the thumb follows the pointer exactly.
    let before = thumb(&mut app).0;
    let drag = MouseAction::new(MouseEventKind::Drag(MouseButton::Left).into(), 0);
    app.drag_move(
        &MouseTarget::Nothing,
        DragPoint::ScrollBar { along: 237, len: 400 },
        drag,
    );
    let after = thumb(&mut app).0;
    assert!((after - before - 37.0).abs() < 1.0, "moved {} px", after - before);
    // Past the end clamps at the last line, past the start at the first.
    app.drag_move(
        &MouseTarget::Nothing,
        DragPoint::ScrollBar { along: 9999, len: 400 },
        drag,
    );
    assert_eq!(top(&mut app).0, max_top);
    app.drag_move(
        &MouseTarget::Nothing,
        DragPoint::ScrollBar { along: -50, len: 400 },
        drag,
    );
    assert_eq!(top(&mut app), (0, 0, 0.0));
}
