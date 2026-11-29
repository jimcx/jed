//! gui-e's "done when", on the gpui side: a window over a scratch `App` (`Loaded::scratch` in a
//! temp dir) takes typing, keymap keys, an input method's composition and commit, a click and a
//! drag, and lays out 60k selections, all through the real `Root` view, editor element and input
//! handler in gpui's test platform (a no-op text system with 8.4 px cells).

use gpui::{AppContext as _, Entity, Modifiers, Pixels, Point, TestAppContext, VisualTestContext, point};
use jed::gui::{Command, Loaded, Motion};

use crate::root::{Pointer, Root};

/// A tokio runtime held entered for a test: the app's timers and background work need one.
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap()
}

/// A window over a scratch app showing `text` (a file in a temp dir), drawn once.
fn open(cx: &mut TestAppContext, text: &str) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, text).unwrap();
    let mut app = Loaded::scratch(dir.path(), Some(&file)).unwrap().into_app(false);
    app.begin();
    let window = cx.update(|cx| {
        cx.open_window(Default::default(), |window, cx| {
            let root = cx.new(|cx| Root::new(app, None, cx));
            let focus = root.read(cx).focus.clone();
            window.focus(&focus, cx);
            root
        })
        .unwrap()
    });
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let root = window.root(&mut cx).unwrap();
    cx.run_until_parked();
    (root, cx, dir)
}

fn text(root: &Entity<Root>, cx: &VisualTestContext) -> String {
    root.read_with(cx, |r, _| r.app.active_buffer().unwrap().rope.to_string())
}

/// The primary selection's (anchor, head) bytes.
fn selection(root: &Entity<Root>, cx: &VisualTestContext) -> (usize, usize) {
    root.read_with(cx, |r, _| {
        let (a, h) = r.app.ime_selection().unwrap();
        (a.0, h.0)
    })
}

/// The window position of the middle of text cell (`col`, `row`) in the last frame.
fn cell_point(root: &Entity<Root>, cx: &VisualTestContext, col: usize, row: usize) -> Point<Pixels> {
    root.read_with(cx, |r, _| {
        let f = r.frame.as_ref().expect("the editor has painted");
        f.text_cell_origin(col, row) + point(f.metrics.advance * 0.5, f.metrics.line_height * 0.5)
    })
}

fn pointer(root: &Entity<Root>, cx: &mut VisualTestContext, what: Pointer, at: Point<Pixels>) {
    root.update_in(cx, |r, window, cx| {
        r.pointer(what, at, Modifiers::default(), window, cx)
    });
}

/// Typing arrives as text for the input handler and is typed like keys; named keys go through
/// jed's keymap.
#[gpui::test]
fn gui_e_typing_and_keys_edit_the_buffer(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "");
    cx.simulate_input("hi");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("ab");
    assert_eq!(text(&root, &cx), "hi\nab");
    cx.simulate_keystrokes("left delete");
    assert_eq!(text(&root, &cx), "hi\na", "Left then Delete removed the b");
    cx.simulate_keystrokes("backspace");
    assert_eq!(text(&root, &cx), "hi\n");
}

/// A command run through the app shows in the next frame: the cursor's cell moves.
#[gpui::test]
fn gui_e_the_editor_paints_the_cursor_cell(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\nworld\n");
    let frame = root.read_with(&cx, |r, _| r.frame.clone()).expect("painted");
    assert_eq!(frame.cursor, Some((0, 0)));
    assert_eq!(frame.grid.gutter_cols, 5);
    assert!(
        frame.grid.text_cols > 40 && frame.grid.rows > 10,
        "the window gives a real grid"
    );
    root.update_in(&mut cx, |r, _, cx| {
        r.app.run_command(Command::Move {
            motion: Motion::Down,
            select: false,
        });
        r.turn(cx);
    });
    cx.run_until_parked();
    assert_eq!(
        root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().cursor),
        Some((0, 1))
    );
}

/// The input method's flow: compose (marked), replace the composition, commit; the text is edited
/// through the buffer and the ranges are UTF-16.
#[gpui::test]
fn gui_e_ime_composition_replaces_the_marked_text_and_commits(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "ab");
    // The cursor goes between a and b.
    root.update_in(&mut cx, |r, _, cx| {
        r.app.run_command(Command::Move {
            motion: Motion::Right,
            select: false,
        });
        r.turn(cx);
    });
    let revision = root.read_with(&cx, |r, _| r.app.active_buffer().unwrap().revision());
    root.update_in(&mut cx, |r, window, cx| {
        r.replace_and_mark_text_in_range(None, "に", Some(1..1), window, cx);
    });
    assert_eq!(text(&root, &cx), "aにb");
    let marked = root.update_in(&mut cx, |r, window, cx| r.marked_text_range(window, cx));
    assert_eq!(marked, Some(1..2), "the composition is marked, in UTF-16");
    assert!(root.read_with(&cx, |r, _| r.app.active_buffer().unwrap().revision()) > revision);

    // The composition grows: the marked range is replaced, not appended to.
    root.update_in(&mut cx, |r, window, cx| {
        r.replace_and_mark_text_in_range(None, "日本", Some(2..2), window, cx);
    });
    assert_eq!(text(&root, &cx), "a日本b");
    let sel = root
        .update_in(&mut cx, |r, window, cx| r.selected_text_range(true, window, cx))
        .unwrap();
    assert_eq!(
        (sel.range, sel.reversed),
        (3..3, false),
        "the cursor is where the method put it"
    );

    // Commit: the marked text becomes the typed text.
    root.update_in(&mut cx, |r, window, cx| {
        r.replace_text_in_range(None, "日本語", window, cx);
    });
    assert_eq!(text(&root, &cx), "a日本語b");
    assert_eq!(
        root.update_in(&mut cx, |r, window, cx| r.marked_text_range(window, cx)),
        None
    );
    assert_eq!(selection(&root, &cx), ("a日本語".len(), "a日本語".len()));

    // An astral character is two UTF-16 units.
    root.update_in(&mut cx, |r, window, cx| r.replace_text_in_range(None, "𝄞", window, cx));
    let len = root.update_in(&mut cx, |r, window, cx| r.text_length_utf16(window, cx));
    assert_eq!(len, Some("a日本語𝄞b".encode_utf16().count()));
    let mut actual = None;
    let slice = root.update_in(&mut cx, |r, window, cx| r.text_for_range(4..7, &mut actual, window, cx));
    assert_eq!(slice.as_deref(), Some("𝄞b"));
    assert_eq!(actual, Some(4..7));
}

/// A range given by the method replaces that range, whatever is selected (a candidate picked from
/// an earlier word); the selection and cursor follow.
#[gpui::test]
fn gui_e_ime_replaces_a_given_range(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello world");
    root.update_in(&mut cx, |r, window, cx| {
        r.replace_text_in_range(Some(0..5), "HOWDY", window, cx)
    });
    assert_eq!(text(&root, &cx), "HOWDY world");
    // The cursor sits after the replacement.
    assert_eq!(selection(&root, &cx), (5, 5));
    // bounds_for_range gives a cell-sized box at the cursor for the method's popup.
    let b = root
        .update_in(&mut cx, |r, window, cx| {
            let bounds = r.frame.as_ref().unwrap().bounds;
            r.bounds_for_range(5..5, bounds, window, cx)
        })
        .expect("a box");
    let m = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().metrics.clone());
    assert_eq!((b.size.width, b.size.height), (m.advance, m.line_height));
    let want = cell_point(&root, &cx, 5, 0) - point(m.advance * 0.5, m.line_height * 0.5);
    assert_eq!(b.origin, want);
    // And a point maps back to a character index.
    let at = cell_point(&root, &cx, 3, 0);
    let index = root.update_in(&mut cx, |r, window, cx| r.character_index_for_point(at, window, cx));
    assert_eq!(index, Some(3));
}

/// The input method's popup box is as wide as the composition's cells: CJK is two per character.
#[gpui::test]
fn gui_e_ime_bounds_are_cells_wide_not_bytes(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "日本語x");
    let b = root
        .update_in(&mut cx, |r, window, cx| {
            let bounds = r.frame.as_ref().unwrap().bounds;
            r.bounds_for_range(0..2, bounds, window, cx)
        })
        .expect("a box");
    let m = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().metrics.clone());
    assert_eq!(b.size.width, m.advance * 4.0, "two wide characters are four cells");
}

/// A window narrower than the gutter has no text columns: the input method's query still answers
/// (a one-cell box) instead of panicking.
#[gpui::test]
fn gui_e_ime_bounds_survive_a_grid_with_no_text_columns(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello");
    let b = root.update_in(&mut cx, |r, window, cx| {
        r.frame.as_mut().unwrap().grid.text_cols = 0;
        let bounds = r.frame.as_ref().unwrap().bounds;
        r.bounds_for_range(0..3, bounds, window, cx)
    });
    let m = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().metrics.clone());
    assert_eq!(b.map(|b| b.size.width), Some(m.advance));
}

/// A key the keymap binds runs its command and does not also type: Shift+Alt+I (cursors at line
/// ends) with the character an Option key would make leaves the text alone.
#[gpui::test]
fn gui_e_a_bound_keystroke_runs_and_does_not_type(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "ab\ncd");
    root.update_in(&mut cx, |r, _, cx| {
        r.app.run_command(Command::SelectAll);
        r.turn(cx);
    });
    let keystroke = gpui::Keystroke {
        modifiers: Modifiers {
            alt: true,
            shift: true,
            ..Default::default()
        },
        key: "i".into(),
        key_char: Some("Ï".into()),
    };
    cx.update(|window, cx| window.dispatch_keystroke(keystroke, cx));
    cx.run_until_parked();
    assert_eq!(text(&root, &cx), "ab\ncd", "nothing typed");
    let count = root.update(&mut cx, |r, _| r.app.active_mut().map(|(_, v)| v.selections.len()));
    assert_eq!(count, Some(2), "the command ran: a cursor per line");
}

/// Text that doesn't fit a read-only or non-text view is dropped, not panicked on: the empty
/// workspace has no editor.
#[gpui::test]
fn gui_e_no_text_tab_takes_no_input_method_text(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let rt = runtime();
    let _entered = rt.enter();
    let dir = tempfile::tempdir().unwrap();
    let mut app = Loaded::scratch(dir.path(), None).unwrap().into_app(false);
    app.begin();
    let window = cx.update(|cx| {
        cx.open_window(Default::default(), |_, cx| cx.new(|cx| Root::new(app, None, cx)))
            .unwrap()
    });
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let root = window.root(&mut cx).unwrap();
    cx.run_until_parked();
    root.update_in(&mut cx, |r, window, cx| {
        r.replace_and_mark_text_in_range(None, "x", None, window, cx);
        assert!(r.marked_text_range(window, cx).is_none());
        assert!(r.selected_text_range(true, window, cx).is_none());
    });
}

/// A read-only buffer takes no input-method text: composing, replacing a range and typing all
/// leave it alone.
#[gpui::test]
fn gui_e_read_only_buffers_take_no_input_method_text(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "ab");
    root.update_in(&mut cx, |r, _, _| {
        r.app.active_mut().unwrap().0.read_only = Some("test".into());
    });
    root.update_in(&mut cx, |r, window, cx| {
        r.replace_and_mark_text_in_range(None, "に", None, window, cx);
        r.replace_text_in_range(Some(0..1), "z", window, cx);
        r.replace_text_in_range(None, "q", window, cx);
        assert!(r.marked_text_range(window, cx).is_none());
    });
    assert_eq!(text(&root, &cx), "ab");
}

/// Text an input method replaces a range with, while the palette has the keyboard, is typed into
/// the palette's field, not lost and not put in the buffer.
#[gpui::test]
fn gui_e_ranged_ime_text_reaches_an_open_palette(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "ab");
    root.update_in(&mut cx, |r, _, cx| {
        r.app.run_command(Command::ShowCommands);
        r.turn(cx);
    });
    root.update_in(&mut cx, |r, window, cx| {
        r.replace_text_in_range(Some(0..1), "sav", window, cx);
    });
    assert_eq!(text(&root, &cx), "ab");
    let query = root.read_with(&cx, |r, _| r.app.palette.as_ref().map(|p| p.query().to_string()));
    assert_eq!(query.as_deref(), Some("sav"), "the text reached the field");
}

/// A click puts the cursor at the cell; a drag selects from the press to the pointer, even past
/// the editor's edge; the release ends it.
#[gpui::test]
fn gui_e_click_and_drag_select(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\nworld\n");
    let at = cell_point(&root, &cx, 2, 0);
    pointer(&root, &mut cx, Pointer::Down, at);
    pointer(&root, &mut cx, Pointer::Up, at);
    assert_eq!(selection(&root, &cx), (2, 2), "the cursor is at column 2 of line 1");
    // The click repainted: the drawn cursor is where it was put.
    assert_eq!(
        root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().cursor),
        Some((2, 0))
    );
    let at = cell_point(&root, &cx, 4, 1);
    pointer(&root, &mut cx, Pointer::Down, at);
    pointer(&root, &mut cx, Pointer::Up, at);
    assert_eq!(
        root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().cursor),
        Some((4, 1))
    );

    let from = cell_point(&root, &cx, 1, 0);
    let to = cell_point(&root, &cx, 3, 1);
    pointer(&root, &mut cx, Pointer::Down, from);
    pointer(&root, &mut cx, Pointer::Drag, to);
    pointer(&root, &mut cx, Pointer::Up, to);
    assert_eq!(selection(&root, &cx), (1, 9), "from line 1 column 1 to line 2 column 3");

    // Dragging above the area clamps to its top row.
    let low = cell_point(&root, &cx, 4, 1);
    pointer(&root, &mut cx, Pointer::Down, low);
    pointer(&root, &mut cx, Pointer::Drag, point(low.x, gpui::px(-50.)));
    pointer(&root, &mut cx, Pointer::Up, point(low.x, gpui::px(-50.)));
    let (anchor, head) = selection(&root, &cx);
    assert_eq!((anchor, head), (10, 4), "from line 2 column 4 up to line 1 column 4");
}

/// 60k selections are laid out by the element within a frame: only the visible rows are built.
#[gpui::test]
fn gui_e_sixty_thousand_selections_lay_out(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let n = 60_000;
    let (root, mut cx, _dir) = open(cx, &"word\n".repeat(n));
    root.update_in(&mut cx, |r, _, cx| {
        r.app.run_command(Command::SelectAll);
        r.app.run_command(Command::CursorsAtLineEnds);
        r.turn(cx);
    });
    cx.run_until_parked();
    let count = root.update(&mut cx, |r, _| r.app.active_mut().map(|(_, v)| v.selections.len()));
    assert_eq!(count, Some(n), "a cursor at the end of each line");
    // Typing at all of them is one edit per cursor.
    cx.simulate_input("!");
    let t = text(&root, &cx);
    assert!(
        t.starts_with("word!\nword!\n") && t.len() == n * 6,
        "every line got the character"
    );
}

/// The wheel scrolls the editor by notches; fractions add up.
#[gpui::test]
fn gui_e_the_wheel_scrolls(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &"line\n".repeat(500));
    let top = |root: &Entity<Root>, cx: &mut VisualTestContext| {
        root.update(cx, |r, _| r.app.active_mut().map_or(0, |(_, v)| v.top_line()))
    };
    assert_eq!(top(&root, &mut cx), 0);
    let at = cell_point(&root, &cx, 1, 1);
    root.update_in(&mut cx, |r, _, cx| r.wheel(-2.0, at, Modifiers::default(), cx));
    cx.run_until_parked();
    assert!(top(&root, &mut cx) > 0, "two notches down scrolled");
    let before = top(&root, &mut cx);
    root.update_in(&mut cx, |r, _, cx| r.wheel(-0.4, at, Modifiers::default(), cx));
    assert_eq!(top(&root, &mut cx), before, "less than a notch does nothing yet");
}

// gui-f: tabs and groups. The window draws every group's tab bar and editor, takes the pointer on
// tabs, dividers and editors, and drops tabs on edges.

/// The window position of the middle of workspace cell (`x`, `y`) in the last frame.
fn workspace_cell(root: &Entity<Root>, cx: &VisualTestContext, x: u16, y: u16) -> Point<Pixels> {
    root.read_with(cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace has painted");
        f.origin
            + point(
                f.metrics.advance * (f32::from(x) + 0.5),
                f.metrics.line_height * (f32::from(y) + 0.5),
            )
    })
}

fn layout(root: &Entity<Root>, cx: &VisualTestContext) -> jed::gui::WorkspaceFrame {
    root.read_with(cx, |r, _| r.frame.as_ref().unwrap().layout.clone())
}

fn run(root: &Entity<Root>, cx: &mut VisualTestContext, cmd: Command) {
    root.update_in(cx, |r, _, cx| {
        r.app.run_command(cmd);
        r.turn(cx);
    });
    cx.run_until_parked();
}

/// A press on a tab activates it, and on its `×` closes it.
#[gpui::test]
fn gui_f_clicking_tabs_activates_and_closes(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    run(&root, &mut cx, Command::NewUntitledFile);
    assert_eq!(root.read_with(&cx, |r, _| r.app.groups.active_group().tabs.len()), 2);
    let tabs = layout(&root, &cx).groups[0].tab_bar.hit.tabs.clone();
    let at = workspace_cell(&root, &cx, tabs[0].x0 + 1, 0);
    pointer(&root, &mut cx, Pointer::Down, at);
    pointer(&root, &mut cx, Pointer::Up, at);
    cx.run_until_parked();
    assert_eq!(root.read_with(&cx, |r, _| r.app.groups.active_group().active), 0);
    let at = workspace_cell(&root, &cx, tabs[1].close_x0, 0);
    pointer(&root, &mut cx, Pointer::Down, at);
    pointer(&root, &mut cx, Pointer::Up, at);
    cx.run_until_parked();
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.groups.active_group().tabs.len()),
        1,
        "the × closed the untitled tab"
    );
}

/// After a split both groups are drawn, each with its bar, and a divider drag moves it.
#[gpui::test]
fn gui_f_two_groups_are_drawn_and_the_divider_drags(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello");
    run(&root, &mut cx, Command::SplitRight);
    let l = layout(&root, &cx);
    assert_eq!(l.groups.len(), 2);
    assert_eq!(l.dividers.len(), 1);
    let d = l.dividers[0].rect;
    let down = workspace_cell(&root, &cx, d.x, 5);
    let to = workspace_cell(&root, &cx, 20, 5);
    pointer(&root, &mut cx, Pointer::Down, down);
    pointer(&root, &mut cx, Pointer::Drag, to);
    pointer(&root, &mut cx, Pointer::Up, to);
    cx.run_until_parked();
    let moved = layout(&root, &cx).dividers[0].rect;
    assert!(
        (18..=22).contains(&moved.x),
        "the divider follows the pointer: {}",
        moved.x
    );
}

/// A tab dragged to an editor's edge splits its group.
#[gpui::test]
fn gui_f_dragging_a_tab_to_an_edge_splits(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    run(&root, &mut cx, Command::NewUntitledFile);
    let l = layout(&root, &cx);
    let (tab, editor) = (l.groups[0].tab_bar.hit.tabs[1], l.groups[0].editor);
    let down = workspace_cell(&root, &cx, tab.x0 + 1, 0);
    let edge = workspace_cell(&root, &cx, editor.x + editor.width - 2, 10);
    pointer(&root, &mut cx, Pointer::Down, down);
    pointer(&root, &mut cx, Pointer::Drag, edge);
    cx.run_until_parked();
    assert!(
        layout(&root, &cx).groups[0].shade.is_some(),
        "the drop zone is drawn while dragging"
    );
    pointer(&root, &mut cx, Pointer::Up, edge);
    cx.run_until_parked();
    assert_eq!(layout(&root, &cx).groups.len(), 2, "the drop split the group");
}

/// With no tabs the group shows the splash, and a press there is harmless.
#[gpui::test]
fn gui_f_an_empty_group_shows_the_splash(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    run(&root, &mut cx, Command::CloseAllTabs);
    let l = layout(&root, &cx);
    assert!(
        l.groups[0].content == jed::gui::GroupContent::Splash,
        "no tabs: the splash is drawn"
    );
    let at = workspace_cell(&root, &cx, 10, 10);
    pointer(&root, &mut cx, Pointer::Down, at);
    pointer(&root, &mut cx, Pointer::Up, at);
    assert!(root.read_with(&cx, |r, _| r.app.active_buffer().is_none()));
}
