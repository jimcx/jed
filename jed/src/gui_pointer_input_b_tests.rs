//! gui_pointer_input-b ("dropping `MouseAction.at`"): the shared action carries no cell. The
//! terminal resolver keeps the raw cell itself and hands it to the few places that need one (a
//! menu's anchor, a touch press); a pixel frontend builds an action without one and places its
//! own menus. The core neither invents a cell nor counts clicks from one. The touch gestures are
//! covered unchanged in `jed_touch_tests`; these check the resolver's cell and the cell-less GUI.

use crossterm::event::{KeyModifiers, MouseButton, MouseEventKind};

use crate::command::Command;
use crate::mouse_target::{MouseAction, MouseTarget, OverlayPart};

const DOWN: MouseEventKind = MouseEventKind::Down(MouseButton::Left);
const RIGHT: MouseEventKind = MouseEventKind::Down(MouseButton::Right);

/// The terminal route still anchors a context menu at the pressed cell: the resolver keeps the
/// cell outside the action and supplies it to `right_click`.
#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_b_the_terminal_right_click_anchors_at_its_cell() {
    let (_d, mut app) = crate::gui_c_tests::text_app("alpha beta\n");
    crate::shell_tests::draw(&mut app, 100, 30);
    let g = app.hits.group(app.groups.active).expect("a drawn group");
    let at = (g.tabs[0].x0 + 1, g.tab_bar.y);
    app.mouse(RIGHT, at.0, at.1);
    let menu = app.context_menu_view().expect("the tab's menu");
    assert_eq!(
        menu.anchor,
        (at.0, at.1 + 1),
        "the row below the tab, from the press's cell"
    );
}

/// A cell-less action (the GUI's seam: `MouseAction::new(kind, 0)`, no cell) still reaches an
/// overlay row: the press path needs no cell (the count is the one-click test below).
#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_b_a_cell_less_action_clicks_an_overlay_row() {
    let (_d, mut app) = crate::gui_c_tests::text_app("one two\n");
    app.test_execute(Command::KeyboardShortcuts);
    let row = app.keys.as_ref().expect("the view").rows.len() / 2;
    app.mouse_on(MouseTarget::Keys(OverlayPart::Row(row)), MouseAction::new(DOWN, 0));
    assert_eq!(
        app.keys.as_ref().unwrap().selected,
        row,
        "the press selected the row with no cell and no count"
    );
}

/// A cell-less left press with no count is one click where the count picks the behaviour: Shift
/// extends from the existing anchor (an uncounted 0 would place a new one). This is the GUI's
/// seam until `gui_pointer_input-d` passes the platform's count.
#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_b_a_cell_less_shift_press_extends_as_one_click() {
    let (_d, mut app) = crate::gui_c_tests::text_app("alpha beta\n");
    let from = crate::gui_c_tests::text_target(&mut app, 0, 0);
    app.mouse_on(from, MouseAction::new(DOWN, 1));
    let mut shift = MouseAction::new(DOWN, 0);
    shift.modifiers = KeyModifiers::SHIFT;
    let to = crate::gui_c_tests::text_target(&mut app, 0, 7);
    app.mouse_on(to, shift);
    assert_eq!(
        crate::gui_c_tests::selection(&mut app),
        (0, 7),
        "the anchor stays, the head extends: a press with no count is one click"
    );
}

/// A cell-less right press on a text tab opens its menu at the origin: only the terminal resolver
/// supplies a cell, and a pixel frontend places the menu itself.
#[tokio::test(flavor = "multi_thread")]
async fn gui_pointer_input_b_a_cell_less_right_press_has_no_invented_anchor() {
    let (_d, mut app) = crate::gui_c_tests::text_app("alpha beta\n");
    let target = crate::gui_c_tests::text_target(&mut app, 0, 7);
    app.mouse_on(target, MouseAction::new(RIGHT, 0));
    let menu = app.context_menu_view().expect("the editor's menu");
    assert_eq!(menu.anchor, (0, 0));
}
