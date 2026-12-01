//! gui_pointer_input-a ("the vocabulary"): the shared `MouseAction` carries the frontend's own
//! click count (a pixel platform's double-click interval and distance) and a wheel's size in the
//! event, so the core counts clicks from the cell only when the frontend did not, and scrolls the
//! rows the event names rather than a constant. The terminal's mapping and its own counting are
//! unit-tested in `mouse_target.rs` and `app/mouse_hit.rs`; these drive the same core the way a
//! frontend that counted and measured itself builds an action.

use crossterm::event::{MouseButton, MouseEventKind};

use crate::app::App;
use crate::gui_c_tests::{selection, text_app, text_target};
use crate::mouse_target::{MouseAction, PointerKind, WheelUnit};

#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_a_a_frontends_click_count_selects_the_word_or_line() {
    let (_d, mut app) = text_app("alpha beta\ngamma delta\n");
    let t = text_target(&mut app, 0, 7);
    // A platform that counted the clicks itself says so. Counting this action's `at` instead
    // would make every press here a first click (one cell, no frontend interval).
    let counted = |count: u8| MouseAction {
        click_count: count,
        ..MouseAction::new(MouseEventKind::Down(MouseButton::Left), (10, 3))
    };
    app.mouse_on(t.clone(), counted(2));
    assert_eq!(
        selection(&mut app),
        (6, 10),
        "the frontend's double click selects the word"
    );
    app.mouse_on(t.clone(), counted(1));
    assert_eq!(
        selection(&mut app),
        (7, 7),
        "a single click of the frontend's places the caret"
    );
    app.mouse_on(t, counted(3));
    assert_eq!(selection(&mut app), (0, 11), "a triple click selects the line");
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_a_the_wheel_scrolls_the_rows_the_event_names() {
    let text: String = (0..200).map(|i| format!("line {i}\n")).collect();
    let (_d, mut app) = text_app(&text);
    crate::shell_tests::draw(&mut app, 100, 30);
    let t = text_target(&mut app, 0, 0);
    let top = |app: &mut App| app.active_mut().unwrap().1.top_line();
    let wheel = |y: f32| MouseAction {
        kind: PointerKind::Wheel {
            x: 0.0,
            y,
            unit: WheelUnit::Lines,
        },
        ..MouseAction::new(MouseEventKind::Moved, (0, 0))
    };
    app.mouse_on(t.clone(), wheel(5.0));
    assert_eq!(
        top(&mut app),
        5,
        "five rows, as the event says (not a terminal notch's three)"
    );
    app.mouse_on(t, wheel(-2.0));
    assert_eq!(top(&mut app), 3, "and back up by the two the event says");
}
