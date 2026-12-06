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

// ---- gui_smooth_scroll-c: tab content and terminals ----

use crate::mouse_target::{EditorHit, Special, ViewPoint};

/// The pointer over group `group`'s content, as far as the wheel cares (the surface decides).
fn over_group(group: crate::layout::GroupId) -> MouseTarget {
    MouseTarget::Editor(EditorHit {
        group,
        view: ViewPoint::Text(None),
        special: Special::None,
    })
}

/// Opens the unstaged diff of a 100-line `f.txt` whose line 50 changed.
async fn big_diff(root: &std::path::Path, state: &std::path::Path) -> App {
    let original = crate::milestone10_tests::numbered(100);
    let changed = original.replace("line 50\n", "line FIFTY\n");
    crate::gui_i_tests::open(root, state, &original, &changed).await
}

fn diff_of(app: &App) -> (usize, f32) {
    let d = app.group().active_diff().expect("a diff tab");
    (d.top, d.top_frac)
}

/// The pointer over the open diff's rows.
fn over_diff(app: &mut App) -> MouseTarget {
    let f = crate::gui_native_chrome_tests::test_frame(app, 120, 24);
    let g = f
        .groups
        .iter()
        .find(|g| g.content == crate::app::GroupContent::Diff)
        .unwrap();
    f.content_target(app, i32::from(g.editor.x) + 8, i32::from(g.editor.y) + 5)
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_c_a_diff_scrolls_both_sides_by_fractions_in_lock_step() {
    let (_d, root, state) = crate::milestone10_tests::dirs();
    let mut app = big_diff(&root, &state).await;
    app.gui = true;
    let t = over_diff(&mut app);
    // Opening revealed the first change: scroll from where it landed.
    let (t0, f0) = diff_of(&app);
    assert!(t0 > 0 && f0 == 0.0);
    app.mouse_on(t.clone(), wheel(0.0, 0.25));
    assert_eq!(diff_of(&app), (t0, 0.25));
    app.mouse_on(t.clone(), wheel(0.0, 2.75));
    let (top, frac) = diff_of(&app);
    assert_eq!(top, t0 + 3, "the carried rows");
    assert!(frac.abs() < 1e-5, "exactly 3 rows: {frac}");
    app.mouse_on(t.clone(), wheel(0.0, -0.5));
    let (top, frac) = diff_of(&app);
    assert!(top == t0 + 2 && (frac - 0.5).abs() < 1e-5, "{top} {frac}");
    // One more body row is laid out while partly scrolled; both sides share the one offset.
    let layout = app.group_diff(app.groups.active, 120, 24).unwrap();
    let crate::app::GroupRows::Diff(rows) = layout.rows else {
        panic!("a diff layout")
    };
    assert_eq!(rows.rows.len(), 25, "the 24 rows and the partly visible one");
    assert!((rows.top_frac - 0.5).abs() < 1e-5);
    assert!((layout.hit.top_frac - 0.5).abs() < 1e-5, "the pointer's shift");
    // A bounded wheel: clamped at the first row, and at the last page with no offset.
    app.mouse_on(t.clone(), wheel(0.0, -100.0));
    assert_eq!(diff_of(&app), (0, 0.0));
    app.mouse_on(t.clone(), wheel(0.0, 5000.5));
    let (top, frac) = diff_of(&app);
    assert!(top > 50 && frac == 0.0, "{top} {frac}");
    // A whole-row scroll leaves no offset.
    app.mouse_on(t.clone(), wheel(0.0, -10.25));
    assert!(diff_of(&app).1 > 0.0);
    // So does a reveal that moves the top: the cursor's row is off screen above.
    let before = diff_of(&app).0;
    let d = app.group_mut().active_diff_mut().unwrap();
    d.cursor = 0;
    d.reveal = true;
    d.scroll_to_cursor(24);
    assert!(d.top < before, "the reveal scrolled up");
    assert_eq!(d.top_frac, 0.0, "a reveal leaves no offset");
    app.mouse_on(t, wheel(0.0, 0.5));
    assert!(diff_of(&app).1 > 0.0);
    app.group_mut().active_diff_mut().unwrap().scroll_by(1);
    assert_eq!(diff_of(&app).1, 0.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_c_the_terminal_frontends_diff_wheel_keeps_whole_rows() {
    let (_d, root, state) = crate::milestone10_tests::dirs();
    let mut app = big_diff(&root, &state).await;
    let t = over_diff(&mut app);
    let t0 = diff_of(&app).0;
    app.mouse_on(t, wheel(0.0, 2.6));
    assert_eq!(diff_of(&app), (t0 + 2, 0.0));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_c_a_hex_tab_scrolls_by_fractions() {
    let (_d, _root, mut app) = crate::hex_tests::hex_app().await;
    crate::hex_tests::quick_open(&mut app, "bin.dat").await;
    app.gui = true;
    crate::hex_tests::draw(&mut app, 100, 12);
    let group = app.groups.active;
    let t = over_group(group);
    let state = |app: &App| {
        let h = app.active_hex().unwrap();
        (h.top_row(), h.top_frac)
    };
    app.mouse_on(t.clone(), wheel(0.0, 0.5));
    assert_eq!(state(&app), (0, 0.5));
    app.mouse_on(t.clone(), wheel(0.0, 3.0));
    assert_eq!(state(&app), (3, 0.5));
    let crate::app::GroupRows::Hex(rows) = app.group_hex(group, 100, 10).unwrap().rows else {
        panic!("a hex layout")
    };
    assert!((rows.top_frac - 0.5).abs() < 1e-5);
    assert_eq!(rows.rows.len(), usize::from(rows.text.height) + 1, "one more row");
    app.mouse_on(t.clone(), wheel(0.0, -50.0));
    assert_eq!(state(&app), (0, 0.0));
    app.mouse_on(t.clone(), wheel(0.0, 5000.5));
    let (top, frac) = state(&app);
    assert!(top > 10 && frac == 0.0, "{top} {frac}");
    // A cursor move that scrolls the tab leaves no offset.
    app.mouse_on(t.clone(), wheel(0.0, -5000.0));
    app.mouse_on(t.clone(), wheel(0.0, 3.5));
    assert_eq!(state(&app), (3, 0.5));
    app.group_mut().active_hex_mut().unwrap().move_to(0, false);
    crate::hex_tests::draw(&mut app, 100, 12);
    assert_eq!(state(&app), (0, 0.0));
    // The terminal frontend: whole rows only.
    app.gui = false;
    app.mouse_on(t, wheel(0.0, -2.6));
    assert_eq!(app.active_hex().unwrap().top_frac, 0.0);
}

/// A shell whose output went well past the screen.
async fn full_shell(root: &std::path::Path, state: &std::path::Path) -> App {
    use crate::shell_tests::*;
    let mut app = shell_app(root, state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    app.group()
        .active_shell()
        .unwrap()
        .run
        .write(format!("{COUNT_TO_200}\n").as_bytes());
    assert!(
        app.settle(|a| screen_text(a).lines().any(|l| l.trim_end() == "199"))
            .await
    );
    app
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_c_a_shell_scrolls_back_from_the_bottom_rows_edge() {
    let (_d, root, state) = crate::shell_tests::dirs();
    let mut app = full_shell(&root, &state).await;
    app.gui = true;
    crate::shell_tests::draw(&mut app, 100, 30);
    let group = app.groups.active;
    let t = over_group(group);
    let run = |app: &App| {
        let r = &app.group().active_shell().unwrap().run;
        let back = r.screen().screen().scrollback();
        (back, r.scroll_frac())
    };
    assert_eq!(run(&app), (0, 0.0), "the live screen is row-aligned");
    app.group_shell(group, 100, 20).unwrap(); // fits the run to the size once
    // 0.25 of a row up from live: the first older row shows its bottom quarter at the top.
    app.mouse_on(t.clone(), wheel(0.0, -0.25));
    let (back, frac) = run(&app);
    assert_eq!(back, 1);
    assert!((frac - 0.75).abs() < 1e-5, "{frac}");
    let layout = app.group_shell(group, 100, 20).unwrap();
    let crate::app::GroupRows::Shell(rows) = layout.rows else {
        panic!("a shell layout")
    };
    assert_eq!(rows.rows.len(), 21, "one more row, the next newer one");
    assert!((rows.top_frac - 0.75).abs() < 1e-5);
    // Back down onto the live screen: the offset is gone.
    app.mouse_on(t.clone(), wheel(0.0, 0.25));
    assert_eq!(run(&app), (0, 0.0));
    app.mouse_on(t.clone(), wheel(0.0, -4.75));
    let (back, frac) = run(&app);
    assert_eq!(back, 5);
    assert!((frac - 0.25).abs() < 1e-5);
    // Output arriving while scrolled back keeps the position.
    let len = |app: &App| {
        app.group()
            .active_shell()
            .unwrap()
            .run
            .screen()
            .screen()
            .scrollback_len()
    };
    let kept = len(&app);
    app.group().active_shell().unwrap().run.write(b"seq 0 19\n");
    assert!(
        app.settle(|a| len(a) > kept).await,
        "more lines went into the scrollback"
    );
    let (now, frac) = run(&app);
    assert!(now >= back, "still scrolled back, further as the output grew");
    assert!((frac - 0.25).abs() < 1e-5, "the fraction is kept: {frac}");
    // The terminal frontend never sets one.
    app.gui = false;
    app.mouse_on(t, wheel(0.0, 3.5));
    assert_eq!(run(&app).1, 0.0, "whole rows only without a pixel frontend");
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_c_a_whole_row_move_of_a_shell_leaves_no_offset() {
    use crate::tasks::search::{self, Match};
    let (_d, root, state) = crate::shell_tests::dirs();
    let app = full_shell(&root, &state).await;
    let run = &app.group().active_shell().unwrap().run;
    let partly = || {
        run.scroll(0);
        run.scroll_to(false);
        run.scroll_by_frac(-2.5);
        assert!(run.scroll_frac() > 0.0);
    };
    // Scroll to Top: the oldest row, with no partial row.
    partly();
    run.scroll_to(true);
    assert_eq!(run.scroll_frac(), 0.0);
    // The terminal area's cell bar.
    partly();
    run.set_scrollback_from_top(5);
    assert_eq!(run.scroll_frac(), 0.0);
    // A search revealing a match off screen.
    partly();
    search::reveal(
        run,
        Match {
            line: -100,
            start: 0,
            end: 1,
        },
    );
    assert!(run.screen().screen().scrollback() > 0);
    assert_eq!(run.scroll_frac(), 0.0);
}

// ---- d: lists and the remaining pixel scroll bars -------------------------------------------

use crate::app::ListSurface;

/// An app in the GUI whose Explorer lists 60 files, fitted to `rows` rows.
async fn explorer_app(rows: usize) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..60 {
        std::fs::write(dir.path().join(format!("f{i:02}.txt")), "x\n").unwrap();
    }
    let mut app = crate::milestone_tests::test_app(dir.path(), crate::buffer::Buffer::from_str("x\n"));
    app.test_start();
    assert!(app.settle(|a| a.explorer.row_count() >= 60).await);
    app.gui = true;
    app.side_explorer(rows);
    (dir, app)
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_d_a_pixel_wheel_keeps_a_fraction_on_the_explorer() {
    let (_d, mut app) = explorer_app(10).await;
    let tree = app.side_explorer(10).tree_rows;
    let last = app.explorer.row_count() - tree;
    let t = MouseTarget::ExplorerRow(0);
    app.mouse_on(t.clone(), wheel(0.0, 0.4));
    assert_eq!((app.explorer.scroll, app.list_frac(ListSurface::Side)), (0, 0.4));
    app.mouse_on(t.clone(), wheel(0.0, 2.8));
    let f = app.list_frac(ListSurface::Side);
    assert_eq!(app.explorer.scroll, 3);
    assert!((f - 0.2).abs() < 1e-5, "{f}");
    app.mouse_on(t.clone(), wheel(0.0, -0.5));
    let f = app.list_frac(ListSurface::Side);
    assert_eq!(app.explorer.scroll, 2);
    assert!((f - 0.7).abs() < 1e-5, "{f}");
    // The row model draws one more row while partly scrolled.
    assert_eq!(app.side_explorer(10).rows.len(), tree + 1);
    // A key move (the whole-row path) drops the offset.
    app.explorer.scroll_by(1);
    assert_eq!(app.list_frac(ListSurface::Side), 0.0);
    // The ends: no offset at the first row, or on the last page.
    app.mouse_on(t.clone(), wheel(0.0, -500.0));
    assert_eq!((app.explorer.scroll, app.list_frac(ListSurface::Side)), (0, 0.0));
    app.mouse_on(t.clone(), wheel(0.0, 5000.5));
    assert_eq!(app.explorer.scroll, last);
    assert_eq!(app.list_frac(ListSurface::Side), 0.0);
    assert_eq!(app.side_explorer(10).rows.len(), tree);
    // A wheel over the scroll bar keeps the same offset.
    app.mouse_on(t, wheel(0.0, -20.0));
    let bar = MouseTarget::ScrollBar(BarPoint {
        target: ScrollTarget::Side(crate::layout::SidePanel::Explorer),
        along: 4,
        len: 10,
        thumb: Some(true),
    });
    app.mouse_on(bar, wheel(0.0, 0.25));
    assert_eq!(app.list_frac(ListSurface::Side), 0.25);
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_d_the_terminal_frontend_never_sets_a_list_fraction() {
    let (_d, mut app) = explorer_app(10).await;
    app.gui = false;
    app.mouse_on(MouseTarget::ExplorerRow(0), wheel(0.0, 2.6));
    assert_eq!(app.explorer.scroll, 2);
    assert_eq!(app.list_frac(ListSurface::Side), 0.0);
    app.gui = true;
    assert_eq!(app.list_frac(ListSurface::Side), 0.0, "nothing was stored");
    // The overlays call `list_wheel` directly: without a pixel frontend it carries whole rows
    // (WheelFrac) and stores no offset, so a later GUI read sees none.
    app.gui = false;
    let mut p = crate::palette::Palette::new(crate::palette::Picker::LogLevel, "");
    p.set_rows(crate::palette::log_level_rows("", None));
    p.height = 2;
    app.palette = Some(p);
    let over = MouseTarget::Palette(crate::mouse_target::PalettePart::Inside);
    app.mouse_on(over, wheel(0.0, 1.5));
    assert_eq!(app.palette.as_ref().unwrap().scroll, 1);
    app.gui = true;
    assert_eq!(app.list_frac(ListSurface::Palette), 0.0, "nothing was stored");
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_d_the_palette_and_the_cheat_sheet_scroll_by_fractions() {
    let over_again = || MouseTarget::Palette(crate::mouse_target::PalettePart::Inside);
    let (_d, mut app) = explorer_app(10).await;
    let mut p = crate::palette::Palette::new(crate::palette::Picker::LogLevel, "");
    p.set_rows(crate::palette::log_level_rows("", None));
    p.height = 2;
    app.palette = Some(p);
    let over = MouseTarget::Palette(crate::mouse_target::PalettePart::Inside);
    app.mouse_on(over.clone(), wheel(0.0, 1.5));
    assert_eq!(app.palette.as_ref().unwrap().scroll, 1);
    assert_eq!(app.list_frac(ListSurface::Palette), 0.5);
    // Moving the top another way drops it.
    app.palette.as_mut().unwrap().scroll_by(1);
    assert_eq!(app.list_frac(ListSurface::Palette), 0.0);
    // The last page has none.
    app.mouse_on(over, wheel(0.0, 100.25));
    assert_eq!(app.palette.as_ref().unwrap().scroll, 4);
    assert_eq!(app.list_frac(ListSurface::Palette), 0.0);
    // A frame with room for every row (a resize) draws none of the stored offset, no extra row.
    app.palette.as_mut().unwrap().scroll = 0;
    app.mouse_on(over_again(), wheel(0.0, 0.5));
    assert_eq!(app.list_frac(ListSurface::Palette), 0.5);
    let all = app.palette.as_ref().unwrap().rows.len();
    let view = app.palette_view(all as u16).unwrap();
    assert_eq!((view.frac, view.rows.len()), (0.0, all));
    app.palette = None;
    assert_eq!(app.list_frac(ListSurface::Palette), 0.0, "no palette");

    app.test_execute(Command::CheatSheet);
    app.cheat_sheet.as_mut().unwrap().fit(5, 40);
    let over = MouseTarget::CheatSheet(crate::mouse_target::OverlayPart::Inside);
    app.mouse_on(over, wheel(0.0, 2.25));
    assert_eq!(app.cheat_sheet.as_ref().unwrap().top, 2);
    assert_eq!(app.list_frac(ListSurface::CheatSheet), 0.25);
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_d_a_diff_or_hex_bar_is_in_pixels_and_drags_fractionally() {
    use crate::scrollbar::{Scroll, Scrollable};
    let (_d, root, state) = crate::milestone10_tests::dirs();
    let mut app = big_diff(&root, &state).await;
    app.gui = true;
    let target = ScrollTarget::Group(app.groups.active);
    assert!(app.bar_in_pixels(target));
    app.gui = false;
    assert!(!app.bar_in_pixels(target), "the terminal UI's bar is in cells");
    app.gui = true;
    // A press on the track centres the thumb on the pointer, then a drag follows it exactly.
    let scroll = app.group_mut().active_diff_mut().unwrap().scroll();
    let len = 240.0f32;
    let bar = BarPoint {
        target,
        along: 100,
        len: len as u16,
        thumb: Some(false),
    };
    app.mouse_on(MouseTarget::ScrollBar(bar), action_down());
    let (top, frac) = diff_of(&app);
    let thumb = Scroll { shown: true, ..scroll }
        .thumb_px(0.0, len, MIN_THUMB_PX)
        .unwrap()
        .1;
    let want = scroll.top_at_px(len, MIN_THUMB_PX, 100.0 - thumb / 2.0);
    assert!((top as f32 + frac - want).abs() < 1e-3, "{top} {frac} {want}");
    app.drag_move(
        &MouseTarget::Nothing,
        DragPoint::ScrollBar {
            along: 131,
            len: len as u16,
        },
        wheel(0.0, 0.0),
    );
    let (top, frac) = diff_of(&app);
    let want = scroll.top_at_px(len, MIN_THUMB_PX, 131.0 - thumb / 2.0);
    assert!((top as f32 + frac - want).abs() < 1e-3, "{top} {frac} {want}");
    assert_eq!(
        app.group_mut().active_diff_mut().unwrap().frac(),
        frac,
        "the thumb reads the offset"
    );
    app.drag_end(&MouseTarget::Nothing, DragPoint::None, wheel(0.0, 0.0));

    // A hex tab.
    let (_d, _root, mut app) = crate::hex_tests::hex_app().await;
    crate::hex_tests::quick_open(&mut app, "bin.dat").await;
    app.gui = true;
    crate::hex_tests::draw(&mut app, 100, 12);
    let target = ScrollTarget::Group(app.groups.active);
    assert!(app.bar_in_pixels(target));
    app.group_mut().active_hex_mut().unwrap().set_top_f(2.5);
    let h = app.active_hex().unwrap();
    assert_eq!((h.top_row(), h.top_frac), (2, 0.5));
}

fn action_down() -> MouseAction {
    MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 0)
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_d_the_completion_list_keeps_a_fraction_until_it_is_filtered() {
    use crate::milestone9_tests::{lsp_project, put_cursor};
    use serde_json::{Value, json};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, fake, _root) = lsp_project(dir.path(), &[("a.cpp", "int main() {\n    \n}\n")], false).await;
    let items: Vec<Value> = (0..30)
        .map(|i| json!({ "label": format!("item{i:02}"), "kind": 6, "sortText": format!("{i:02}") }))
        .collect();
    fake.respond(
        "textDocument/completion",
        json!({ "isIncomplete": false, "items": Value::Array(items) }),
    );
    app.gui = true;
    put_cursor(&mut app, 17);
    app.test_execute(Command::TriggerSuggest);
    assert!(
        app.settle(|a| a.completion.popup.as_ref().is_some_and(|p| !p.shown.is_empty()))
            .await
    );
    let over = MouseTarget::Completion { row: None };
    app.mouse_on(over.clone(), wheel(0.0, 2.5));
    let top = app.completion.popup.as_ref().unwrap().top;
    assert_eq!(top, 2);
    assert_eq!(app.list_frac(ListSurface::Completion), 0.5);
    // The popup draws one more row while partly scrolled.
    let mut f = crate::gui_native_chrome_tests::test_frame(&mut app, 100, 30);
    f.fill_popups(&mut app);
    let pop = f.popups.completion.clone().unwrap();
    assert_eq!((pop.content.frac, pop.content.rows.len()), (0.5, 13));
    // A new filter (the list's top goes back to the first row) drops the offset.
    let rope = app.active_buffer().unwrap().rope.clone();
    app.completion.popup.as_mut().unwrap().refilter(
        &rope,
        crate::buffer::pos::ByteIdx(17),
        &mut app.completion.filter,
        true,
    );
    assert_eq!(app.completion.popup.as_ref().unwrap().top, 0);
    assert_eq!(app.list_frac(ListSurface::Completion), 0.0);
    // The terminal frontend never stores one.
    app.gui = false;
    app.mouse_on(over, wheel(0.0, 2.5));
    app.gui = true;
    assert_eq!(app.list_frac(ListSurface::Completion), 0.0);
}

/// The side panel's history list is the Explorer's Git History or Source Control's COMMITS: an
/// offset set in one is not drawn on the other.
#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_d_a_history_fraction_stays_with_the_side_view_it_was_set_in() {
    use crate::git_history_tests::{draw, fast_commits, settle_history};
    let (_d, root, state) = crate::milestone10_tests::dirs();
    crate::git::test_repo::init(&root);
    fast_commits(&root, 30);
    let mut app = crate::milestone10_tests::open_file_app(&root, &state, "a.txt");
    assert!(settle_history(&mut app, &root.join("a.txt"), 30).await);
    draw(&mut app);
    app.gui = true;
    app.mouse_on(MouseTarget::HistoryRow(0), wheel(0.0, 0.5));
    assert_eq!(app.list_frac(ListSurface::History), 0.5);
    app.mouse_on(
        MouseTarget::Icon(crate::layout::SidePanel::SourceControl),
        action_down(),
    );
    assert_eq!(app.ui.side_panel, crate::layout::SidePanel::SourceControl);
    assert!(
        app.settle(|a| !a.git.running() && !a.branch_history.loading && a.branch_history.commits.len() == 30)
            .await
    );
    draw(&mut app);
    assert_eq!(app.branch_history.scroll(), 0, "COMMITS at the same top");
    assert_eq!(app.list_frac(ListSurface::History), 0.0, "COMMITS was never scrolled");
}

/// A palette with its rows over the 2 it shows, in a GUI app, wheeled by 0.5 at its first row.
async fn palette_at_top_with_frac() -> (tempfile::TempDir, App) {
    let (d, mut app) = explorer_app(10).await;
    let mut p = crate::palette::Palette::new(crate::palette::Picker::LogLevel, "");
    p.set_rows(crate::palette::log_level_rows("", None));
    p.height = 2;
    app.palette = Some(p);
    app.mouse_on(
        MouseTarget::Palette(crate::mouse_target::PalettePart::Inside),
        wheel(0.0, 0.5),
    );
    assert_eq!(app.list_frac(ListSurface::Palette), 0.5);
    (d, app)
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_d_a_key_or_filter_drops_a_list_fraction_stored_at_the_first_row() {
    use crossterm::event::{KeyCode, KeyModifiers};
    // Arrow keys: the half-hidden first row is revealed whole.
    let (_d, mut app) = palette_at_top_with_frac().await;
    app.press(KeyCode::Down, KeyModifiers::NONE);
    assert_eq!(app.list_frac(ListSurface::Palette), 0.0);
    // A filter typed.
    let (_d, mut app) = palette_at_top_with_frac().await;
    app.press(KeyCode::Char('e'), KeyModifiers::NONE);
    assert_eq!(app.list_frac(ListSurface::Palette), 0.0);
    // Closing and reopening a palette.
    let (_d, mut app) = palette_at_top_with_frac().await;
    app.palette = None;
    assert_eq!(app.list_frac(ListSurface::Palette), 0.0);
    app.test_execute(Command::ShowCommands);
    assert_eq!(app.list_frac(ListSurface::Palette), 0.0, "a new palette starts whole");
    // A command run from a list at its first row.
    let (_d, mut app) = explorer_app(10).await;
    app.mouse_on(MouseTarget::ExplorerRow(0), wheel(0.0, 0.4));
    assert_eq!(app.list_frac(ListSurface::Side), 0.4);
    app.test_execute(Command::CheatSheet);
    assert_eq!(app.list_frac(ListSurface::Side), 0.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_d_a_completion_fraction_at_the_first_row_drops_on_a_key() {
    use crate::milestone9_tests::{lsp_project, put_cursor};
    use crossterm::event::{KeyCode, KeyModifiers};
    use serde_json::{Value, json};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, fake, _root) = lsp_project(dir.path(), &[("a.cpp", "int main() {\n    \n}\n")], false).await;
    let items: Vec<Value> = (0..30)
        .map(|i| json!({ "label": format!("item{i:02}"), "kind": 6, "sortText": format!("{i:02}") }))
        .collect();
    fake.respond(
        "textDocument/completion",
        json!({ "isIncomplete": false, "items": Value::Array(items) }),
    );
    app.gui = true;
    put_cursor(&mut app, 17);
    app.test_execute(Command::TriggerSuggest);
    assert!(
        app.settle(|a| a.completion.popup.as_ref().is_some_and(|p| !p.shown.is_empty()))
            .await
    );
    app.mouse_on(MouseTarget::Completion { row: None }, wheel(0.0, 0.5));
    assert_eq!(app.completion.popup.as_ref().unwrap().top, 0);
    assert_eq!(app.list_frac(ListSurface::Completion), 0.5);
    app.press(KeyCode::Down, KeyModifiers::NONE);
    assert_eq!(app.list_frac(ListSurface::Completion), 0.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_a_shift_wheel_columns_follow_the_notch_setting() {
    use crossterm::event::KeyModifiers;
    let long: String = (0..100).map(|_| format!("{}\n", "x".repeat(400))).collect();
    let (_d, mut app) = text_app(&long);
    app.gui = true;
    app.settings.mouse_wheel_scroll_lines = 6;
    crate::shell_tests::draw(&mut app, 100, 30);
    let t = text_target(&mut app, 0, 0);
    let shift = |dy: f32| MouseAction {
        modifiers: KeyModifiers::SHIFT,
        ..wheel(0.0, dy)
    };
    // One notch is the setting's six rows: one sideways step, not two.
    app.mouse_on(t, shift(6.0));
    let step = crate::mouse_target::SIDE_STEP as usize;
    assert_eq!(app.active_mut().unwrap().1.left_col, step);
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_a_a_programs_wheel_event_is_one_notch_of_the_setting() {
    use crate::shell_tests::{dirs, screen_text, shell_app};
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    app.group()
        .active_shell()
        .unwrap()
        .run
        .write(b"printf '\\033[?1000h\\033[?1006h'; cat\n");
    assert!(
        app.settle(|a| {
            let run = &a.group().active_shell().unwrap().run;
            run.screen().screen().mouse_protocol_mode() != vt100::MouseProtocolMode::None
        })
        .await,
        "the program asked for the mouse:\n{}",
        screen_text(&app)
    );
    app.gui = true;
    app.settings.mouse_wheel_scroll_lines = 6;
    let group = app.groups.active;
    let layout = app.group_shell(group, 100, 20).unwrap();
    let t = app.group_content_target(group, Some(&layout.hit), 2, 2);
    let wheels = |app: &App| screen_text(app).matches("<64;").count();
    let mark = |app: &App, text: &[u8]| {
        app.group().active_shell().unwrap().run.write(text);
    };
    // Half a notch (three of six lines): nothing; the marker proves the program saw nothing.
    app.mouse_on(t.clone(), wheel(0.0, -3.0));
    mark(&app, b"MARK1\n");
    assert!(
        app.settle(|a| screen_text(a).contains("MARK1")).await,
        "{}",
        screen_text(&app)
    );
    assert_eq!(wheels(&app), 0, "{}", screen_text(&app));
    // The rest of the notch: one event.
    app.mouse_on(t, wheel(0.0, -3.0));
    mark(&app, b"MARK2\n");
    assert!(
        app.settle(|a| screen_text(a).contains("MARK2")).await,
        "{}",
        screen_text(&app)
    );
    assert_eq!(wheels(&app), 1, "{}", screen_text(&app));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_c_a_hex_tab_with_the_inspector_below_adds_up_small_steps_to_whole_rows() {
    let (_d, _root, mut app) = crate::hex_tests::hex_app().await;
    crate::hex_tests::quick_open(&mut app, "bin.dat").await;
    app.gui = true;
    // Too narrow for the inspector beside the rows: it goes below them.
    app.hex_inspector = true;
    crate::hex_tests::draw(&mut app, 50, 30);
    assert!(app.active_hex().unwrap().whole_rows, "the inspector is below");
    let t = over_group(app.groups.active);
    for _ in 0..8 {
        app.mouse_on(t.clone(), wheel(0.0, 0.25));
        crate::hex_tests::draw(&mut app, 50, 30);
    }
    let h = app.active_hex().unwrap();
    assert_eq!((h.top_row(), h.top_frac), (2, 0.0), "eight quarter rows are two rows");
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_c_a_click_on_a_hex_tabs_partly_shown_bottom_row_hits_it() {
    use crate::mouse_target::ViewPoint;
    let (_d, _root, mut app) = crate::hex_tests::hex_app().await;
    crate::hex_tests::quick_open(&mut app, "bin.dat").await;
    app.gui = true;
    crate::hex_tests::draw(&mut app, 100, 12);
    let group = app.groups.active;
    app.mouse_on(over_group(group), wheel(0.0, 3.5));
    let layout = app.group_hex(group, 100, 10).unwrap();
    let crate::app::GroupRows::Hex(rows) = &layout.rows else {
        panic!("a hex layout")
    };
    let area = rows.text;
    assert_eq!(
        layout.hit.hex.as_ref().unwrap().0.height,
        area.height + 1,
        "the partly shown row is hit"
    );
    // The first byte column, on the partly shown row below the area's rows.
    let h = app.active_hex().unwrap();
    let rel = (0..usize::from(area.width))
        .find(|&c| h.offset_at(0, c, false).is_some())
        .unwrap();
    let per_row = h.offset_at(1, rel, false).unwrap().0 - h.offset_at(0, rel, false).unwrap().0;
    let (col, bottom) = (rel as i32 + i32::from(area.x), i32::from(area.y + area.height));
    let target = app.group_content_target(group, Some(&layout.hit), col, bottom);
    let MouseTarget::Editor(hit) = &target else {
        panic!("{target:?}")
    };
    let ViewPoint::Hex(p) = &hit.view else {
        panic!("{target:?}")
    };
    assert_eq!(p.cell.map(|c| c.row), Some(usize::from(area.height)));
    app.mouse_on(target, action_down());
    let h = app.active_hex().unwrap();
    assert_eq!(
        h.cursor / per_row,
        3 + usize::from(area.height),
        "the drawn row, not the one above"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_smooth_scroll_c_a_press_or_drag_on_a_shells_partly_shown_bottom_row_selects_there() {
    use crate::mouse_target::ViewPoint;
    let (_d, root, state) = crate::shell_tests::dirs();
    let mut app = full_shell(&root, &state).await;
    app.gui = true;
    crate::shell_tests::draw(&mut app, 100, 30);
    let group = app.groups.active;
    app.group_shell(group, 100, 20).unwrap();
    app.mouse_on(over_group(group), wheel(0.0, -0.25));
    let layout = app.group_shell(group, 100, 20).unwrap();
    let selection = |app: &App| app.group().active_shell().unwrap().run.selection().unwrap();
    let press = |app: &mut App, row: i32| {
        let target = app.group_content_target(group, Some(&layout.hit), 3, row);
        let MouseTarget::Editor(hit) = &target else {
            panic!("{target:?}")
        };
        assert!(matches!(&hit.view, ViewPoint::Terminal(tp) if tp.inside), "{target:?}");
        app.workspace_mouse(target, DragPoint::None, action_down(), Some(group));
    };
    let release = |app: &mut App| {
        let up = MouseAction::new(MouseEventKind::Up(MouseButton::Left).into(), 0);
        app.workspace_mouse(MouseTarget::Nothing, DragPoint::None, up, Some(group));
    };
    // Scrolled back one row: viewport row 19 is the live screen's row 18, the partly shown
    // row below it (20) the live screen's last row.
    press(&mut app, 19);
    assert_eq!(selection(&app).anchor, (18, 3));
    release(&mut app);
    press(&mut app, 20);
    assert_eq!(selection(&app).anchor, (19, 3), "the drawn row, not the one above");
    release(&mut app);
    // A drag onto it.
    press(&mut app, 18);
    let point = app.content_drag_point(group, Some(&layout.hit), 5, 20);
    let drag = MouseAction::new(MouseEventKind::Drag(MouseButton::Left).into(), 0);
    let target = app.group_content_target(group, Some(&layout.hit), 5, 20);
    app.workspace_mouse(target, point, drag, Some(group));
    assert_eq!(selection(&app).head, (19, 5));
}
