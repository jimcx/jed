//! gui_pointer_input-d ("jed-gui's pointer input"): a terminal program's wheel still gets whole
//! notches. The frontend hands the core fractional lines, the core keeps the fraction per
//! program (`ScrollKey::Terminal`), and only a whole notch becomes one xterm wheel event (or one
//! cursor key per line with `alternate_scroll`). The frontend half (gpui's click counts and
//! pixel deltas) is in `jed-gui/src/gui_tests.rs`.

use crate::app::{App, GroupLayouts};
use crate::mouse_target::{DiffPart, DiffPoint, EditorHit, MouseAction, MouseTarget, PointerKind, Special, ViewPoint};
use crate::shell_tests::{dirs, screen_text, shell_app};

/// A wheel action of `x` columns and `y` rows in fractional lines (negative up / left).
fn wheel_xy(x: f32, y: f32) -> MouseAction {
    MouseAction {
        kind: PointerKind::Wheel { x, y },
        ..MouseAction::new(PointerKind::Move { button: None }, 0)
    }
}

/// A vertical wheel action of `y` lines (negative up).
fn wheel(y: f32) -> MouseAction {
    wheel_xy(0.0, y)
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_d_a_programs_wheel_accumulates_whole_notches() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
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
    let frame = app.workspace_frame(100, 30);
    let ed = frame.groups[0].editor;
    let mut layouts = GroupLayouts::default();
    if let Some(l) = app.group_shell(frame.groups[0].id, ed.width, ed.height) {
        layouts.push(l.hit);
    }
    let (x, y) = (i32::from(ed.x) + 2, i32::from(ed.y) + 2);
    // SGR wheel-up is button 64; `cat` echoes each report the program receives.
    let wheels = |app: &App| screen_text(app).matches("<64;").count();
    let mark = |app: &App, text: &[u8]| {
        app.group().active_shell().unwrap().run.write(text);
    };
    // Two lines are no notch. The marker printed after them proves the program saw nothing.
    app.workspace_mouse(&frame, &layouts, None, x, y, wheel(-1.0));
    app.workspace_mouse(&frame, &layouts, None, x, y, wheel(-1.0));
    mark(&app, b"MARK1\n");
    assert!(
        app.settle(|a| screen_text(a).contains("MARK1")).await,
        "{}",
        screen_text(&app)
    );
    assert_eq!(wheels(&app), 0, "{}", screen_text(&app));
    // The third line makes a whole notch: exactly one wheel event.
    app.workspace_mouse(&frame, &layouts, None, x, y, wheel(-1.0));
    mark(&app, b"MARK2\n");
    assert!(
        app.settle(|a| screen_text(a).contains("MARK2")).await,
        "{}",
        screen_text(&app)
    );
    assert_eq!(wheels(&app), 1, "{}", screen_text(&app));
    // The terminal frontend's own notch (`WHEEL_LINES` lines in one event) is still one event.
    app.workspace_mouse(&frame, &layouts, None, x, y, wheel(-3.0));
    mark(&app, b"MARK3\n");
    assert!(
        app.settle(|a| screen_text(a).contains("MARK3")).await,
        "{}",
        screen_text(&app)
    );
    assert_eq!(wheels(&app), 2, "{}", screen_text(&app));
    // A larger delta is one event per whole notch: nine lines are three.
    app.workspace_mouse(&frame, &layouts, None, x, y, wheel(-9.0));
    mark(&app, b"MARK4\n");
    assert!(
        app.settle(|a| screen_text(a).contains("MARK4")).await,
        "{}",
        screen_text(&app)
    );
    assert_eq!(wheels(&app), 5, "{}", screen_text(&app));
}

/// A GUI trackpad usually sends both axes at once: a diagonal wheel over a diff scrolls its rows
/// and its columns, neither dropped.
#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_d_a_diagonal_wheel_over_a_diff_scrolls_both_ways() {
    let (_d, mut app) = crate::hscroll_tests::diff_app(200).await;
    // The draw measures the diff's widest line, which bounds its sideways scroll.
    crate::shell_tests::draw(&mut app, 100, 24);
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
    app.mouse_on(target, wheel_xy(2.0, 2.0));
    let d = app.group().active_diff().unwrap();
    assert_eq!(d.top, 2, "the vertical axis scrolls its rows");
    assert_eq!(d.left_col, 2, "the sideways axis scrolls its columns");
}
