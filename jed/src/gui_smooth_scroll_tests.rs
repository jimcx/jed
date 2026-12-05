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

// gui_smooth_scroll-b ("the animation"): the model's half. A scroll a command causes is at its
// target at once; the frontend animates by laying the rows out at the row it draws
// (`App::draw_scroll_at`), which leaves the model alone. jed-gui's `gui_smooth_scroll_b_*`
// `#[gpui::test]`s show the easing, the setting and the popups.

fn text_of(app: &mut App, group: crate::layout::GroupId) -> crate::editor_rows::EditorRows {
    match app.group_layout(group, 80, 10).unwrap().rows {
        crate::app::GroupRows::Text(t) => t,
        _ => panic!("a text tab"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_b_smooth_scrolling_is_on_by_default() {
    let (_d, app) = text_app("x\n");
    assert!(app.settings.smooth_scrolling);
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_b_page_down_is_at_its_target_while_rows_lay_out_at_the_drawn_row() {
    let (_d, mut app) = text_app(&lines(200));
    app.gui = true;
    let group = app.groups.active;
    let first = text_of(&mut app, group);
    assert_eq!((first.target_rows, first.top_frac), (0.0, 0.0));
    app.test_execute(Command::Move {
        motion: crate::command::Motion::PageDown,
        select: false,
    });
    // The model is at the target at once, and the layout reports it.
    let t = text_of(&mut app, group);
    let target = app.active_mut().unwrap().1.top_line();
    assert!(target >= 8, "a page down moved {target}");
    assert_eq!(t.target_rows, target as f64);
    // A frontend animating lays the rows out part way: the model keeps its target.
    app.draw_scroll_at(group, Some(target as f64 / 2.0 + 0.25));
    let mid = text_of(&mut app, group);
    app.draw_scroll_at(group, None);
    assert_eq!(mid.target_rows, target as f64, "the target is still reported");
    assert!((mid.top_frac - 0.25).abs() < 1e-5);
    assert_eq!(mid.rows.len(), 11, "the partly visible row");
    assert_eq!(mid.rows[0].line, target / 2);
    assert_eq!(top(&mut app), (target, 0, 0.0), "the model is untouched");
    let after = text_of(&mut app, group);
    assert_eq!((after.rows[0].line, after.top_frac), (target, 0.0));
    assert_eq!(after.scroll_key, t.scroll_key);
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_b_wrapped_rows_count_in_the_drawn_row() {
    let (_d, mut app) = text_app(&format!("{}\n{}", "word ".repeat(100), lines(50)));
    app.gui = true;
    app.test_execute(Command::ToggleWordWrap);
    let group = app.groups.active;
    let base = text_of(&mut app, group);
    assert!(base.rows[0].wrap_rows > 3, "the first line wraps");
    app.draw_scroll_at(group, Some(2.5));
    let t = text_of(&mut app, group);
    app.draw_scroll_at(group, None);
    assert_eq!((t.rows[0].line, t.rows[0].sub), (0, 2));
    assert!((t.top_frac - 0.5).abs() < 1e-5);
    assert_eq!(top(&mut app), (0, 0, 0.0));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_b_the_pointer_marks_its_scrolls() {
    let (_d, mut app) = text_app(&lines(200));
    app.gui = true;
    crate::shell_tests::draw(&mut app, 100, 30);
    let group = app.groups.active;
    app.test_execute(Command::Move {
        motion: crate::command::Motion::PageDown,
        select: false,
    });
    assert!(!text_of(&mut app, group).target_by_pointer, "a command");
    let t = text_target(&mut app, 0, 0);
    app.mouse_on(t, wheel(0.0, 5.0));
    assert!(text_of(&mut app, group).target_by_pointer, "the wheel");
    assert!(!text_of(&mut app, group).target_by_pointer, "reported once");
    // A track click is a jump the GUI animates; dragging the thumb is not.
    let target = ScrollTarget::Group(group);
    let bar = |along| {
        MouseTarget::ScrollBar(BarPoint {
            target,
            along,
            len: 400,
            thumb: Some(false),
        })
    };
    app.mouse_on(
        bar(300),
        MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 1),
    );
    assert!(!text_of(&mut app, group).target_by_pointer, "a track click");
    app.drag_move(
        &MouseTarget::Nothing,
        DragPoint::ScrollBar { along: 100, len: 400 },
        MouseAction::new(MouseEventKind::Drag(MouseButton::Left).into(), 0),
    );
    assert!(text_of(&mut app, group).target_by_pointer, "a thumb drag");
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_b_the_terminal_does_not_compute_the_target() {
    let (_d, mut app) = text_app(&lines(200));
    app.test_execute(Command::Move {
        motion: crate::command::Motion::PageDown,
        select: false,
    });
    crate::shell_tests::draw(&mut app, 100, 30);
    let target = |app: &mut App| app.active_mut().unwrap().1.target_rows();
    assert_eq!(target(&mut app), 0.0, "the terminal's frames leave it alone");
    let group = app.groups.active;
    let t = text_of(&mut app, group);
    assert!(t.target_rows > 0.0, "the GUI's layout records it");
}

/// The whole-row wheel (`wheel_group`: what a terminal-area text tab and a non-GUI app take
/// instead of `scroll_rows_frac`) marks the scroll as the pointer's too.
#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_b_a_whole_row_wheel_marks_the_pointer() {
    let (_d, mut app) = text_app(&lines(200));
    app.gui = false;
    crate::shell_tests::draw(&mut app, 100, 30);
    let group = app.groups.active;
    assert!(!text_of(&mut app, group).target_by_pointer);
    let t = text_target(&mut app, 0, 0);
    app.mouse_on(t, wheel(0.0, 5.0));
    assert!(top(&mut app).0 > 0, "the wheel scrolled");
    assert!(text_of(&mut app, group).target_by_pointer);
}
