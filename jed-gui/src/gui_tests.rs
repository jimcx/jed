//! Every GUI subtask's "done when" on the gpui side: each test runs the real `Root`, elements and
//! handlers in gpui's test platform (a no-op text system with 8.4 px cells) over a scratch `App`
//! (`Loaded::scratch` in a temp dir), driving commands, keys, the input method and the mouse.
//! `docs/dev/testing.md#the-gpui-window-harness-jed-gui` has the helpers; `docs/dev/gui.md` the
//! elements they drive.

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
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/x.txt"), "x").unwrap();
    let (root, cx) = open_dir(cx, dir.path(), &file);
    (root, cx, dir)
}

/// A window over a scratch app on `dir` with `file` open, drawn once.
fn open_dir(
    cx: &mut TestAppContext,
    dir: &std::path::Path,
    file: &std::path::Path,
) -> (Entity<Root>, VisualTestContext) {
    open_dir_with(cx, dir, file, false)
}

/// `open_dir`, with the file watcher on before `App::begin` (`watch`) when the test writes files
/// after the start.
fn open_dir_with(
    cx: &mut TestAppContext,
    dir: &std::path::Path,
    file: &std::path::Path,
    watch: bool,
) -> (Entity<Root>, VisualTestContext) {
    let mut app = Loaded::scratch(dir, Some(file)).unwrap().into_app_gui();
    if watch {
        app.enable_file_watching();
    }
    app.begin();
    if watch {
        app.wait_for_watcher();
    }
    let opening = cx.update(|cx| {
        cx.open_window(Default::default(), |window, cx| {
            let root = cx.new(|cx| Root::new(app, None, cx));
            let focus = root.read(cx).focus.clone();
            window.focus(&focus, cx);
            root
        })
    });
    let window = cx.foreground_executor().block_test(opening).unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let root = window.root(&mut cx).unwrap();
    cx.run_until_parked();
    (root, cx)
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
    // A press is one click here; the platform's own counts arrive through `press`.
    let clicks = u8::from(matches!(what, Pointer::Down | Pointer::Right | Pointer::Middle));
    root.update_in(cx, |r, window, cx| {
        r.pointer(what, at, Modifiers::default(), clicks, window, cx)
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
    let mut app = Loaded::scratch(dir.path(), None).unwrap().into_app_gui();
    app.begin();
    let opening = cx.update(|cx| cx.open_window(Default::default(), |_, cx| cx.new(|cx| Root::new(app, None, cx))));
    let window = cx.foreground_executor().block_test(opening).unwrap();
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
    root.update_in(&mut cx, |r, _, cx| r.wheel(0., -6.0, at, Modifiers::default(), cx));
    cx.run_until_parked();
    assert!(top(&root, &mut cx) > 0, "two notches down scrolled");
    let before = top(&root, &mut cx);
    root.update_in(&mut cx, |r, _, cx| r.wheel(0., -0.4, at, Modifiers::default(), cx));
    root.update_in(&mut cx, |r, _, cx| r.wheel(0., -0.4, at, Modifiers::default(), cx));
    assert_eq!(top(&root, &mut cx), before, "less than a line does nothing yet");
    root.update_in(&mut cx, |r, _, cx| r.wheel(0., -0.4, at, Modifiers::default(), cx));
    assert_eq!(top(&root, &mut cx), before + 1, "the fractions add up to a row");
}

/// The platform's click count is what the core reads: a double click selects the word, a triple
/// click the line (fed through real gpui `MouseDownEvent`s).
#[gpui::test]
fn gui_pointer_input_d_platform_click_counts_select_the_word_and_line(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "alpha beta\ngamma delta\n");
    let at = cell_point(&root, &cx, 7, 0);
    press(&mut cx, at, 2);
    cx.run_until_parked();
    assert_eq!(
        selection(&root, &cx),
        (6, 10),
        "the platform's double click selects the word"
    );
    press(&mut cx, at, 3);
    release(&mut cx, at);
    cx.run_until_parked();
    assert_eq!(selection(&root, &cx), (0, 11), "a triple click selects the line");
}

/// A trackpad's pixel deltas arrive as fractional lines and add up in the core: three 0.4-line
/// events cross one row; a line delta is still a whole notch (`mouse_wheel_scroll_lines` rows).
#[gpui::test]
fn gui_pointer_input_d_fractional_wheel_deltas_accumulate_in_the_core(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &"line\n".repeat(200));
    let top = |root: &Entity<Root>, cx: &mut VisualTestContext| {
        root.update(cx, |r, _| r.app.active_mut().map_or(0, |(_, v)| v.top_line()))
    };
    let at = cell_point(&root, &cx, 1, 1);
    let line_height = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().metrics.line_height);
    let pixels = |cx: &mut VisualTestContext, p: gpui::Pixels| {
        cx.simulate_event(gpui::ScrollEvent {
            position: at,
            delta: gpui::ScrollDelta::Pixels(point(gpui::px(0.), p)),
            ..Default::default()
        });
        cx.run_until_parked();
    };
    assert_eq!(top(&root, &mut cx), 0);
    pixels(&mut cx, -line_height * 0.4);
    pixels(&mut cx, -line_height * 0.4);
    assert_eq!(top(&root, &mut cx), 0, "two 0.4-line events are no whole row");
    pixels(&mut cx, -line_height * 0.4);
    assert_eq!(top(&root, &mut cx), 1, "a third crosses it");
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Lines(point(0., -1.)),
        ..Default::default()
    });
    cx.run_until_parked();
    assert_eq!(top(&root, &mut cx), 4, "a line delta is one notch of three rows");
}

/// A sideways pixel delta is columns: gpui's x scrolls the content the same way as its y, so the
/// GUI negates it and the core reads it as scrolling right.
#[gpui::test]
fn gui_pointer_input_d_a_sideways_pixel_wheel_scrolls_the_text_right(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &format!("{}\n", "x".repeat(400)));
    let left = |root: &Entity<Root>, cx: &mut VisualTestContext| {
        root.update(cx, |r, _| r.app.active_mut().map_or(0, |(_, v)| v.left_col))
    };
    let at = cell_point(&root, &cx, 1, 0);
    let advance = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().metrics.advance);
    assert_eq!(left(&root, &mut cx), 0);
    // Content moving left (negative gpui x) is scrolling right: the columns grow.
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(point(-advance * 2., gpui::px(0.))),
        ..Default::default()
    });
    cx.run_until_parked();
    assert_eq!(left(&root, &mut cx), 2, "two columns right");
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

/// The middle of the first split divider's grab band, at workspace row `y`'s middle: the band is
/// a few px of the 1 px line, so the middle of its cell column can miss it.
fn split_grip_point(root: &Entity<Root>, cx: &VisualTestContext, y: u16) -> Point<Pixels> {
    let row = workspace_cell(root, cx, 0, y).y;
    root.read_with(cx, |r, _| {
        let grip = r.frame.as_ref().expect("the workspace has painted").area.dividers[0].grip;
        point(grip.origin.x + grip.size.width / 2., row)
    })
}

/// A tab as the layout helper reports it, in window cells clipped from its pixels.
#[derive(Clone, Copy)]
struct TabCell {
    x0: u16,
    close_x0: u16,
}

/// A group as the layout helper reports it, in window cells.
#[derive(Clone)]
struct LayoutGroup {
    id: jed::gui::GroupId,
    active: bool,
    bar: jed::gui::CellRect,
    /// The whole content area (before the banner / find pad).
    rect: jed::gui::CellRect,
    editor: jed::gui::CellRect,
    content: jed::gui::GroupContent,
    tabs: Vec<TabCell>,
    shade: Option<jed::gui::CellRect>,
    banner: Option<jed::gui::BannerView>,
}

struct TestDivider {
    rect: jed::gui::CellRect,
}

/// The pixel layout the last frame drew, in window cells (what these tests' cell math uses). The
/// pixel geometry itself is checked by `gui_native_chrome_b_*`.
struct TestLayout {
    groups: Vec<LayoutGroup>,
    dividers: Vec<TestDivider>,
    popups: jed::gui::EditorPopups,
    size: (u16, u16),
}

/// The window position of the middle of the active group's editor cell (`x`, `y`), counted from
/// where its rows start (below the banner and the find widget's pad; the tab bar is pixels).
fn editor_cell(root: &Entity<Root>, cx: &VisualTestContext, x: u16, y: u16) -> Point<Pixels> {
    root.read_with(cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace has painted");
        let g = f
            .area
            .groups
            .iter()
            .find(|g| g.model.active_group)
            .expect("a focused group");
        g.editor_origin
            + point(
                f.metrics.advance * (f32::from(x) + 0.5),
                f.metrics.line_height * (f32::from(y) + 0.5),
            )
    })
}

/// Where the last frame painted `piece` (an overlay's, the dialog's, the find widget's or a
/// popup's own element recorded it), if it did.
fn painted_piece(
    root: &Entity<Root>,
    cx: &VisualTestContext,
    piece: crate::overlay::Piece,
) -> Option<gpui::Bounds<Pixels>> {
    root.read_with(cx, |r, _| {
        r.pieces
            .borrow()
            .iter()
            .rev()
            .find(|(p, _)| *p == piece)
            .map(|(_, b)| *b)
    })
}

/// Where the last frame painted `piece`.
fn piece_bounds(root: &Entity<Root>, cx: &VisualTestContext, piece: crate::overlay::Piece) -> gpui::Bounds<Pixels> {
    painted_piece(root, cx, piece).unwrap_or_else(|| panic!("{piece:?} was painted"))
}

/// The middle of where the last frame painted `piece`.
fn piece_point(root: &Entity<Root>, cx: &VisualTestContext, piece: crate::overlay::Piece) -> Point<Pixels> {
    piece_bounds(root, cx, piece).center()
}

fn layout(root: &Entity<Root>, cx: &VisualTestContext) -> TestLayout {
    root.read_with(cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace has painted");
        let m = &f.metrics;
        let origin = f.origin;
        let cx_of = |x: Pixels| ((x - origin.x) / m.advance).floor().max(0.) as u16;
        let cy_of = |y: Pixels| ((y - origin.y) / m.line_height).floor().max(0.) as u16;
        let cell = |b: gpui::Bounds<Pixels>| {
            jed::gui::CellRect::new(
                cx_of(b.origin.x),
                cy_of(b.origin.y),
                (b.size.width / m.advance).floor().max(0.) as u16,
                (b.size.height / m.line_height).floor().max(0.) as u16,
            )
        };
        let rounded = |b: gpui::Bounds<Pixels>| {
            jed::gui::CellRect::new(
                ((b.origin.x - origin.x) / m.advance).round().max(0.) as u16,
                ((b.origin.y - origin.y) / m.line_height).round().max(0.) as u16,
                (b.size.width / m.advance).floor().max(0.) as u16,
                (b.size.height / m.line_height).floor().max(0.) as u16,
            )
        };
        let groups: Vec<LayoutGroup> = f
            .area
            .groups
            .iter()
            .map(|g| {
                let tabs = g
                    .tabs
                    .iter()
                    .map(|t| {
                        let b = cell(t.bounds);
                        let c = t.close.map(cell);
                        TabCell {
                            x0: b.x,
                            close_x0: c.map_or(0, |c| c.x),
                        }
                    })
                    .collect();
                LayoutGroup {
                    id: g.id,
                    active: g.model.active_group,
                    bar: cell(g.bar),
                    rect: rounded(g.rect),
                    editor: g.editor,
                    content: g.content,
                    tabs,
                    shade: g.shade.map(cell),
                    banner: g.banner_view.clone(),
                }
            })
            .collect();
        let dividers = f
            .area
            .dividers
            .iter()
            .map(|d| TestDivider { rect: cell(d.line) })
            .collect();
        TestLayout {
            groups,
            dividers,
            popups: f.popups.clone(),
            size: f.window_cells,
        }
    })
}

/// The hit data the last frame's `group_*` calls gave.
fn layouts(root: &Entity<Root>, cx: &VisualTestContext) -> jed::gui::GroupLayouts {
    root.read_with(cx, |r, _| r.frame.as_ref().unwrap().layouts.clone())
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
    let tabs = layout(&root, &cx).groups[0].tabs.clone();
    let at = workspace_cell(&root, &cx, tabs[0].x0 + 1, 0);
    pointer(&root, &mut cx, Pointer::Down, at);
    pointer(&root, &mut cx, Pointer::Up, at);
    cx.run_until_parked();
    assert_eq!(root.read_with(&cx, |r, _| r.app.groups.active_group().active), 0);
    // The close button shows on the hovered tab: move over the second one, then press its `×`.
    let over = workspace_cell(&root, &cx, tabs[1].x0 + 1, 0);
    pointer(&root, &mut cx, Pointer::Moved, over);
    cx.run_until_parked();
    let tabs = layout(&root, &cx).groups[0].tabs.clone();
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
    let down = split_grip_point(&root, &cx, 5);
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
    let (tab, editor) = (l.groups[0].tabs[1], l.groups[0].editor);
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

// gui-g1: the activity bar, the side panel and the Explorer. Native elements take the pointer
// through their own handlers (a press on an icon, a row, the sash) and Root resolves drags and
// the wheel against the last layout.

use crate::side::{self, ROW_H};

/// Waits (pumping the app's background results) until `done` holds.
fn until(root: &Entity<Root>, cx: &mut VisualTestContext, done: impl Fn(&jed::gui::App) -> bool) {
    // No wall-clock upper bound worth the name: only a real hang (minutes) fails.
    for _ in 0..30_000 {
        if root.read_with(cx, |r, _| done(&r.app)) {
            // `done` can turn true off-thread (a run's status is shared with its waiter) with no
            // frame since: one more turn paints it, so callers reading painted state see it.
            pump_and_paint(root, cx);
            return;
        }
        pump_and_paint(root, cx);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the app never reached the state waited for");
}

fn pump_and_paint(root: &Entity<Root>, cx: &mut VisualTestContext) {
    root.update(cx, |r, cx| {
        r.app.pump_app_events();
        r.app.fire_due_timers();
        r.turn(cx);
    });
    cx.run_until_parked();
}

fn side_state(root: &Entity<Root>, cx: &VisualTestContext) -> side::SideState {
    root.read_with(cx, |r, _| r.side.expect("the side panel is shown"))
}

/// The window point of the middle of Explorer row `n` (counted from the first visible one).
fn row_point(root: &Entity<Root>, cx: &VisualTestContext, n: usize) -> Point<Pixels> {
    let s = side_state(root, cx);
    point(
        s.layout.left + gpui::px(40.),
        s.layout.body_top + gpui::px(ROW_H * (n as f32 + 0.5)),
    )
}

/// The window point of the line on the top edge of body row `n` (a history section's divider).
fn divider_point(root: &Entity<Root>, cx: &VisualTestContext, n: usize) -> Point<Pixels> {
    let s = side_state(root, cx);
    point(
        s.layout.left + gpui::px(40.),
        s.layout.body_top + gpui::px(ROW_H * n as f32),
    )
}

fn press(cx: &mut VisualTestContext, at: Point<Pixels>, count: usize) {
    cx.simulate_event(gpui::MouseDownEvent {
        position: at,
        modifiers: Modifiers::default(),
        button: gpui::MouseButton::Left,
        click_count: count,
        first_mouse: false,
    });
}

fn release(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_up(at, gpui::MouseButton::Left, Modifiers::default());
}

fn click_at(cx: &mut VisualTestContext, at: Point<Pixels>) {
    press(cx, at, 1);
    release(cx, at);
    cx.run_until_parked();
}

/// A press on an activity icon switches the view; on the shown view's icon it hides the panel and
/// the editor moves left; editor clicks still land on the right cell either way.
#[gpui::test]
fn gui_g_activity_icons_switch_and_hide_the_panel(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello");
    let origin =
        |root: &Entity<Root>, cx: &VisualTestContext| root.read_with(cx, |r, _| r.frame.as_ref().unwrap().origin.x);
    let shown = origin(&root, &cx);
    assert!(
        shown > gpui::px(side::ACTIVITY_W),
        "the editor sits right of the activity bar and the panel"
    );

    click_at(&mut cx, side::icon_point(1));
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.ui.side_panel),
        jed::gui::SidePanel::Search
    );
    click_at(&mut cx, side::icon_point(1));
    assert!(!root.read_with(&cx, |r, _| r.app.ui.side_visible));
    assert_eq!(
        origin(&root, &cx),
        gpui::px(side::ACTIVITY_W),
        "the editor takes the panel's room"
    );

    click_at(&mut cx, side::icon_point(0));
    assert_eq!(origin(&root, &cx), shown);
    let at = cell_point(&root, &cx, 3, 0);
    click_at(&mut cx, at);
    assert_eq!(selection(&root, &cx), (3, 3));
}

/// The Explorer lists the workspace; a press on a folder row expands it and focuses the panel, a
/// double click on a file row opens the file.
#[gpui::test]
fn gui_g_explorer_rows_take_clicks(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello");
    until(&root, &mut cx, |a| a.explorer.row_count() == 2);

    // Row 0 is the folder (folders first): a click expands it.
    let at = row_point(&root, &cx, 0);
    click_at(&mut cx, at);
    until(&root, &mut cx, |a| a.explorer.row_count() == 3);
    assert_eq!(root.read_with(&cx, |r, _| r.app.ui.focus), jed::gui::Focus::SidePanel);

    // a.txt is row 2 now: one press selects it, a double click opens it (in its tab already:
    // focus goes to the editor).
    let at = row_point(&root, &cx, 2);
    click_at(&mut cx, at);
    let selected = root.read_with(&cx, |r, _| r.app.explorer.selected.clone().unwrap());
    assert!(selected.ends_with("a.txt"), "{selected:?}");
    // gpui reports the second press's platform count (`press` sends 2): the GUI hands it on and
    // the core reads it as the double click.
    press(&mut cx, at, 2);
    release(&mut cx, at);
    cx.run_until_parked();
    assert_eq!(root.read_with(&cx, |r, _| r.app.ui.focus), jed::gui::Focus::Editor);
}

/// Dragging the sash sets the GUI's panel width in pixels (the session's `gui_width`), not the
/// editor-font cells the TUI uses; the editor follows the pixels.
#[gpui::test]
fn gui_g_sash_drag_resizes_the_panel(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello");
    let s = side_state(&root, &cx);
    let edge = point(s.layout.left + s.layout.width - gpui::px(2.), gpui::px(300.));
    press(&mut cx, edge, 1);
    assert!(root.read_with(&cx, |r, _| r.app.side_dragging()));
    let to = point(s.layout.left + gpui::px(335.), gpui::px(300.));
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, to);
    cx.run_until_parked();
    assert_eq!(root.read_with(&cx, |r, _| r.app.ui.side_gui_width), Some(335));
    assert_eq!(root.read_with(&cx, |r, _| r.app.ui.side_width), 30, "cells untouched");
    let after = side_state(&root, &cx);
    assert_eq!(after.layout.width, gpui::px(335.));
}

/// A row dragged onto a folder moves its file there: the drag leaves the row's element, so Root
/// resolves the pointer against the layout (`SideLayout::target_at`).
#[gpui::test]
fn gui_g_dragging_a_row_onto_a_folder_moves_the_file(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, dir) = open(cx, "hello");
    until(&root, &mut cx, |a| a.explorer.row_count() == 2);
    let from = row_point(&root, &cx, 1);
    let onto = row_point(&root, &cx, 0);
    press(&mut cx, from, 1);
    assert!(root.read_with(&cx, |r, _| r.app.side_dragging()));
    cx.simulate_mouse_move(onto, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, onto);
    until(&root, &mut cx, |_| dir.path().join("sub/a.txt").exists());
    assert!(!dir.path().join("a.txt").exists());
}

/// Runs `git args` in `dir` as a fixed author (no global git identity is needed) and returns
/// whether it succeeded.
fn git_try(dir: &std::path::Path, args: &[&str]) -> bool {
    let out = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    out.status.success()
}

/// `git_try` that must succeed.
fn git(dir: &std::path::Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A window over a repository whose `a.txt` has a commit, then an edit and an untracked file;
/// Source Control shown and its status read.
fn open_repo(cx: &mut TestAppContext) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    std::fs::write(root.join("a.txt"), "one\n").unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "first"]);
    std::fs::write(root.join("a.txt"), "two\n").unwrap();
    std::fs::write(root.join("new.txt"), "n\n").unwrap();
    let (root, cx) = open_dir(cx, dir.path(), &dir.path().join("a.txt"));
    (root, cx, dir)
}

/// The window point `dx` pixels left of the panel's right edge, in body row `n`.
fn row_edge(root: &Entity<Root>, cx: &VisualTestContext, n: usize, dx: f32) -> Point<Pixels> {
    let s = side_state(root, cx);
    point(
        s.layout.left + s.layout.width - gpui::px(dx),
        s.layout.body_top + gpui::px(ROW_H * (n as f32 + 0.5)),
    )
}

/// Source Control's rows take presses (a header collapses its files), hovering a row shows its
/// buttons and a press on the `+` stages the file.
#[gpui::test]
fn gui_g_scm_rows_collapse_hover_and_stage(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_repo(cx);
    run(&root, &mut cx, Command::FocusScm);
    until(&root, &mut cx, |a| {
        !a.git.running() && a.git.status.as_ref().is_some_and(|s| s.entries.len() == 2)
    });
    cx.run_until_parked();
    let rows = |root: &Entity<Root>, cx: &VisualTestContext| root.read_with(cx, |r, _| r.app.scm.height);
    assert!(rows(&root, &cx) > 0, "the list was fitted to the body");

    // Row 0 is the Changes header: a press collapses it, another expands it.
    let header = row_point(&root, &cx, 0);
    click_at(&mut cx, header);
    let shown = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| {
            let status = r.app.git.status.as_ref().unwrap();
            r.app.scm.rows(status).len()
        })
    };
    assert_eq!(shown(&root, &cx), 1);
    click_at(&mut cx, header);
    assert_eq!(shown(&root, &cx), 3);

    // Hovering the untracked file's row (body row 2) gives it a button, leaving the panel takes
    // it away.
    let over = row_point(&root, &cx, 2);
    cx.simulate_mouse_move(over, None, Modifiers::default());
    cx.run_until_parked();
    let hover = |root: &Entity<Root>, cx: &VisualTestContext| root.read_with(cx, |r, _| r.app.scm.hover.clone());
    assert!(hover(&root, &cx).is_some(), "the row under the pointer is hovered");
    // The `+` sits left of the letter: 8px padding, a 12px letter, a 6px gap, a 16px button.
    let plus = row_edge(&root, &cx, 2, 8. + 12. + 6. + 8.);
    click_at(&mut cx, plus);
    until(&root, &mut cx, |a| {
        a.git.status.as_ref().is_some_and(|s| {
            s.entries
                .iter()
                .any(|e| e.staged.is_some() && e.path.to_string_lossy().ends_with("new.txt"))
        })
    });
    // Moving over the panel's blank space (the branch line is no row) takes the hover away.
    cx.simulate_mouse_move(over, None, Modifiers::default());
    cx.run_until_parked();
    assert!(hover(&root, &cx).is_some());
    let branch = point(
        over.x,
        side_state(&root, &cx).layout.body_top - gpui::px(side::HEADER_H / 2.),
    );
    cx.simulate_mouse_move(branch, None, Modifiers::default());
    cx.run_until_parked();
    assert!(hover(&root, &cx).is_none(), "the branch line has no row to hover");
    // Hover again, then leave the panel for the activity bar, which has no move handler: only
    // the panel's own hover end can clear it.
    cx.simulate_mouse_move(over, None, Modifiers::default());
    cx.run_until_parked();
    assert!(hover(&root, &cx).is_some());
    cx.simulate_mouse_move(point(gpui::px(10.), over.y), None, Modifiers::default());
    cx.run_until_parked();
    assert!(hover(&root, &cx).is_none(), "leaving the panel clears the hover");
    // The same into the editor.
    cx.simulate_mouse_move(over, None, Modifiers::default());
    cx.run_until_parked();
    assert!(hover(&root, &cx).is_some());
    cx.simulate_mouse_move(point(gpui::px(900.), gpui::px(300.)), None, Modifiers::default());
    cx.run_until_parked();
    assert!(hover(&root, &cx).is_none(), "leaving the panel clears the hover");
}

/// A history header press collapses its section, and dragging a divider resizes it (the drag
/// leaves the divider's element, so `Root` resolves the pointer against the layout).
#[gpui::test]
fn gui_g_history_sections_collapse_and_resize(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_repo(cx);
    until(&root, &mut cx, |a| !a.git.running() && a.git.status.is_some());
    cx.run_until_parked();
    let region = |root: &Entity<Root>, cx: &VisualTestContext| {
        side_state(root, cx)
            .regions
            .into_iter()
            .flatten()
            .find(|r| matches!(r.kind, side::RegionKind::GitHistory { .. }))
            .expect("the Git History section shows")
    };
    let g = region(&root, &cx);
    // The header is the section's first row.
    let at = row_point(&root, &cx, g.first);
    click_at(&mut cx, at);
    assert!(root.read_with(&cx, |r, _| r.app.git_history.collapsed()));
    let at = row_point(&root, &cx, region(&root, &cx).first);
    click_at(&mut cx, at);
    assert!(!root.read_with(&cx, |r, _| r.app.git_history.collapsed()));

    // Drag the divider (the line on the header's top edge) up four rows.
    let g = region(&root, &cx);
    let from = divider_point(&root, &cx, g.first);
    press(&mut cx, from, 1);
    assert!(root.read_with(&cx, |r, _| r.app.side_dragging()));
    let to = divider_point(&root, &cx, g.first - 4);
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, to);
    cx.run_until_parked();
    let after = region(&root, &cx);
    assert_eq!(after.rows, g.rows + 4, "the section grew by the dragged rows");
}

/// How many files the current search found.
fn search_rows(root: &Entity<Root>, cx: &VisualTestContext) -> usize {
    root.read_with(cx, |r, _| r.app.search.as_ref().map_or(0, |s| s.files.len()))
}

/// The search for "foo" run through the view with keys, to the end.
fn searched(cx: &mut TestAppContext) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let (root, mut cx, dir) = open(cx, "foo\nbar foo\n");
    run(&root, &mut cx, Command::FindInFiles);
    cx.simulate_input("foo");
    until(&root, &mut cx, |a| {
        a.search.as_ref().is_some_and(|r| r.done && r.total == 2) && a.search_view.deadline().is_none()
    });
    cx.run_until_parked();
    (root, cx, dir)
}

/// The text field element registers where it painted: a press puts the caret at the offset
/// under the pointer and a drag selects to the offset under it.
#[gpui::test]
fn gui_g_search_field_press_and_drag_map_the_pointer_to_offsets(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = searched(cx);
    let left = root.read_with(&cx, |r, _| r.fields.borrow().iter().next().map(|g| g.left));
    let left = left.expect("the query field registered its text");
    let y = side_state(&root, &cx).layout.body_top + gpui::px(ROW_H * 0.5);
    let cursor =
        |root: &Entity<Root>, cx: &VisualTestContext| root.read_with(cx, |r, _| r.app.search_view.query.cursor);
    // Left of the first glyph: offset 0; far past the text: its end.
    press(&mut cx, point(left + gpui::px(0.5), y), 1);
    assert_eq!(cursor(&root, &cx), 0);
    assert!(root.read_with(&cx, |r, _| r.app.side_dragging()));
    let to = point(left + gpui::px(60.), y);
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, to);
    cx.run_until_parked();
    let sel = root.read_with(&cx, |r, _| r.app.search_view.query.selection());
    assert_eq!(sel, Some(0..3), "the drag selected the whole query");
    assert!(!root.read_with(&cx, |r, _| r.app.side_dragging()));
    click_at(&mut cx, to);
    assert_eq!(cursor(&root, &cx), 3);
}

/// Typing a query lists its results; a toggle's press re-runs the search; a press on a line
/// opens the match; the details button shows the two filter inputs.
#[gpui::test]
fn gui_g_search_toggle_details_and_result_rows_take_presses(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = searched(cx);
    assert_eq!(search_rows(&root, &cx), 1);
    // The toggles' block is the query row's right end: the case toggle is its first 22px.
    let case = row_edge(&root, &cx, 0, 8. + 108. - 11.);
    click_at(&mut cx, case);
    assert!(root.read_with(&cx, |r, _| r.app.search_view.options.case_sensitive));
    until(&root, &mut cx, |a| {
        a.search.as_ref().is_some_and(|r| r.done && r.total == 2) && a.search_view.deadline().is_none()
    });
    // The details button is the last 20px of the block: two inputs appear under the query.
    let details = row_edge(&root, &cx, 0, 8. + 10.);
    click_at(&mut cx, details);
    assert!(root.read_with(&cx, |r, _| r.app.search_view.details));
    cx.run_until_parked();
    assert_eq!(
        root.read_with(&cx, |r, _| r.fields.borrow().len()),
        1,
        "empty inputs paint no text"
    );
    // Query, include, exclude, summary, then the file row and its two lines: press the second line.
    let line = row_point(&root, &cx, 6);
    click_at(&mut cx, line);
    // The match opened: its text is selected in the editor, which the list's focus leaves alone.
    let sel = root.update(&mut cx, |r, _| {
        let (_, view) = r.app.active_mut().unwrap();
        let p = view.selections.primary();
        (p.anchor.0, p.head.0, r.app.ui.focus)
    });
    assert_eq!((sel.0, sel.1), (8, 11));
    assert_eq!(sel.2, jed::gui::Focus::SidePanel);
}

/// A Tools row takes a press and is selected.
#[gpui::test]
fn gui_g_tools_rows_take_presses(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello");
    run(&root, &mut cx, Command::ShowTools);
    cx.run_until_parked();
    let jed = root.update(&mut cx, |r, _| {
        r.app.side_tools(20).rows.iter().position(|row| row.name == "jed")
    });
    let jed = jed.expect("jed's own log row is always listed");
    let at = row_point(&root, &cx, jed);
    click_at(&mut cx, at);
    let selected = root.read_with(&cx, |r, _| {
        let rows = r.app.tools_rows();
        r.app.tools_view.selected_row(&rows)
    });
    assert_eq!(selected, Some(jed));
}

/// A query longer than its input scrolls sideways to keep the caret in view, and a press at the
/// input's left edge maps through that scroll to a byte offset past the start of the text.
#[gpui::test]
fn gui_g_search_field_press_maps_through_the_scroll(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = searched(cx);
    cx.simulate_input(&"x".repeat(80));
    cx.run_until_parked();
    let (left, scroll) = root.read_with(&cx, |r, _| {
        let fields = r.fields.borrow();
        let g = fields.iter().next().expect("the query field registered its text");
        (g.left, g.scroll)
    });
    assert!(scroll > gpui::px(0.), "the caret at the end scrolled the text");
    let y = side_state(&root, &cx).layout.body_top + gpui::px(ROW_H * 0.5);
    press(&mut cx, point(left + gpui::px(0.5), y), 1);
    release(&mut cx, point(left + gpui::px(0.5), y));
    let cursor = root.read_with(&cx, |r, _| r.app.search_view.query.cursor);
    assert!(
        cursor > 10 && cursor < 83,
        "the left edge shows text past the start, got {cursor}"
    );
}

// gui-g4: Code Review, the side views' context menus and scroll bars, and the gaps of g1-g3.

fn right_click_at(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_down(at, gpui::MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
}

/// Waits for the Code Review panel's own lookup (it finds no repository in a temp dir) to be over.
fn review_looked_up(root: &Entity<Root>, cx: &mut VisualTestContext) {
    until(root, cx, |a| {
        a.review.error.is_some() || !a.review.loading && a.review.review().is_none()
    });
    cx.run_until_parked();
}

/// A window on the Code Review panel with `files` files, `threads` threads and `drafts` drafts
/// from `jed::gui::demo_review`, put in once the real lookup is over.
fn reviewed(
    cx: &mut TestAppContext,
    files: usize,
    threads: usize,
    drafts: usize,
) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let (root, mut cx, dir) = open(cx, "hello");
    run(&root, &mut cx, Command::ShowReview);
    review_looked_up(&root, &mut cx);
    root.update(&mut cx, |r, cx| {
        jed::gui::demo_review(&mut r.app.review, files, threads, drafts);
        cx.notify();
    });
    cx.run_until_parked();
    (root, cx, dir)
}

/// The region of the last frame whose kind `want` accepts.
fn region_of(root: &Entity<Root>, cx: &VisualTestContext, want: fn(&side::RegionKind) -> bool) -> side::Region {
    side_state(root, cx)
        .regions
        .into_iter()
        .flatten()
        .find(|r| want(&r.kind))
        .expect("the region is drawn")
}

fn is_conv(k: &side::RegionKind) -> bool {
    matches!(k, side::RegionKind::ReviewConv { .. })
}

/// Code Review's empty state says why there is no merge request.
#[gpui::test]
fn gui_g_review_empty_state_gives_the_reason(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello");
    run(&root, &mut cx, Command::ShowReview);
    review_looked_up(&root, &mut cx);
    let model = root.update(&mut cx, |r, _| r.app.side_review(20, 1));
    assert!(model.files.is_none(), "no merge request, no sections");
    assert!(!model.top.is_empty(), "the reason is shown: {model:?}");
    assert_eq!(
        side_state(&root, &cx).panel,
        jed::gui::SidePanel::Review,
        "the panel draws it"
    );
}

/// A loaded review's summary, FILES, CONVERSATIONS and PENDING take presses as their parts: a
/// file row selects, a header collapses its section, the summary is selected, a divider drags.
#[gpui::test]
fn gui_g_review_loaded_sections_collapse_select_and_resize(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = reviewed(cx, 3, 2, 1);
    let m = root.update(&mut cx, |r, _| r.app.side_review(30, 1));
    let top = m.top.len();
    assert!(top >= 3, "title, branches and counts: {:?}", m.top);
    assert_eq!(m.files.as_ref().unwrap().rows.len(), 3);
    assert_eq!(
        m.conv.as_ref().unwrap().len,
        3,
        "two threads and the merge request's comment"
    );
    assert_eq!(m.pending.as_ref().unwrap().len, 1);

    // A file row selects it.
    let p = row_point(&root, &cx, top + 1 + 1);
    click_at(&mut cx, p);
    let selected = root.read_with(&cx, |r, _| {
        let files = r.app.review.review().unwrap().files.clone();
        r.app.review.view.selected_row(&files)
    });
    assert_eq!(selected, Some(1));
    assert_eq!(root.read_with(&cx, |r, _| r.app.ui.focus), jed::gui::Focus::SidePanel);

    // The FILES header collapses the list.
    let header = row_point(&root, &cx, top);
    click_at(&mut cx, header);
    assert!(root.read_with(&cx, |r, _| r.app.review.view.files_collapsed));
    click_at(&mut cx, header);
    assert!(!root.read_with(&cx, |r, _| r.app.review.view.files_collapsed));

    // The summary row is selected by a press.
    let p = row_point(&root, &cx, 0);
    click_at(&mut cx, p);
    assert!(root.read_with(&cx, |r, _| r.app.review.view.summary));

    // The CONVERSATIONS header toggles; its divider drags.
    let conv = region_of(&root, &cx, is_conv);
    let conv_header = |root: &Entity<Root>, cx: &mut VisualTestContext| {
        let rows = side_state(root, cx).layout.rows;
        let first = root.update(cx, |r, _| r.app.side_review(rows, 1).conv_first());
        row_point(root, cx, first + 1)
    };
    let p = conv_header(&root, &mut cx);
    click_at(&mut cx, p);
    assert!(root.read_with(&cx, |r, _| r.app.review.view.conv.collapsed));
    // The collapsed section moved down to the bottom.
    let p = conv_header(&root, &mut cx);
    click_at(&mut cx, p);
    assert!(!root.read_with(&cx, |r, _| r.app.review.view.conv.collapsed));
    let height =
        |root: &Entity<Root>, cx: &VisualTestContext| root.read_with(cx, |r, _| r.app.review.view.conv.section_height);
    let before = height(&root, &cx);
    let p = row_point(&root, &cx, conv.first - 2);
    press(&mut cx, p, 1);
    assert!(
        root.read_with(&cx, |r, _| r.app.side_dragging()),
        "the divider arms a drag"
    );
    let to = row_point(&root, &cx, conv.first - 2 - 3);
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, to);
    cx.run_until_parked();
    assert_eq!(height(&root, &cx), before + 3, "the section grew by the dragged rows");

    // PENDING's header toggles too.
    let conv = region_of(&root, &cx, is_conv);
    let p = row_point(&root, &cx, conv.first + conv.rows + 1);
    click_at(&mut cx, p);
    assert!(root.read_with(&cx, |r, _| r.app.review.view.pending.collapsed));
}

/// A conversation item is two lines: a press on either line selects that item.
#[gpui::test]
fn gui_g_review_conversation_items_take_a_press_on_either_line(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = reviewed(cx, 2, 3, 0);
    let conv = region_of(&root, &cx, is_conv);
    let selected =
        |root: &Entity<Root>, cx: &VisualTestContext| root.read_with(cx, |r, _| r.app.review.view.conv.selected(4));
    // Item 1 is lines 2 and 3 of the list; item 2 starts at line 4.
    for (line, item) in [(2, 1), (3, 1), (4, 2), (5, 2), (0, 0), (1, 0)] {
        let p = row_point(&root, &cx, conv.first + line);
        click_at(&mut cx, p);
        assert_eq!(selected(&root, &cx), Some(item), "line {line} of the list");
    }
}

/// A right press on an Explorer row opens the app's context menu natively at the pointer:
/// moving over an item selects it, a press runs it and closes the menu, a press elsewhere only
/// closes it.
#[gpui::test]
fn gui_g_explorer_row_opens_a_native_context_menu(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello");
    until(&root, &mut cx, |a| a.explorer.row_count() == 2);
    let at = row_point(&root, &cx, 0);
    right_click_at(&mut cx, at);
    let (view, menu_at) = root.read_with(&cx, |r, _| (r.app.context_menu_view(), r.menu_at));
    let view = view.expect("the Explorer row's menu opened");
    assert_eq!(menu_at, Some(at), "the pixel the press was at places the popup");

    // Moving over the second enabled item selects it.
    let enabled: Vec<usize> = view
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| matches!(r, jed::gui::MenuRowView::Item { enabled: true, .. }))
        .map(|(i, _)| i)
        .collect();
    let target = enabled[1];
    let over = point(
        at.x + gpui::px(20.),
        at.y + gpui::px(crate::menu::item_offset(&view.rows, target) + crate::menu::ITEM_H / 2.),
    );
    cx.simulate_mouse_move(over, None, Modifiers::default());
    cx.run_until_parked();
    let selected = root.read_with(&cx, |r, _| r.app.context_menu.as_ref().map(|m| m.selected));
    assert_eq!(selected, Some(target), "the pointer selects the item under it");

    // A press on the item runs it ("New Folder…" on the folder row: its prompt opens) and the
    // menu is gone.
    assert!(root.read_with(&cx, |r, _| r.app.prompt.is_none()));
    click_at(&mut cx, over);
    assert!(
        root.read_with(&cx, |r, _| r.app.context_menu.is_none()),
        "running an item closes the menu"
    );
    assert!(
        root.read_with(&cx, |r, _| r.app.prompt.is_some()),
        "the item's command ran: New Folder asks for a name"
    );
    root.update(&mut cx, |r, _| r.app.prompt = None);

    // A press elsewhere closes a menu.
    right_click_at(&mut cx, at);
    assert!(root.read_with(&cx, |r, _| r.app.context_menu.is_some()));
    let p = cell_point(&root, &cx, 3, 1);
    click_at(&mut cx, p);
    assert!(root.read_with(&cx, |r, _| r.app.context_menu.is_none()));
}

/// A right press on a Source Control merge conflict's row opens its menu; on an ordinary file's
/// row nothing opens (the app has no menu for it).
#[gpui::test]
fn gui_g_scm_conflict_rows_open_a_menu(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let dir = tempfile::tempdir().unwrap();
    let root_dir = dir.path();
    git(root_dir, &["init", "-q", "-b", "main"]);
    std::fs::write(root_dir.join("a.txt"), "base\n").unwrap();
    git(root_dir, &["add", "-A"]);
    git(root_dir, &["commit", "-qm", "base"]);
    git(root_dir, &["checkout", "-qb", "side"]);
    std::fs::write(root_dir.join("a.txt"), "side\n").unwrap();
    git(root_dir, &["commit", "-qam", "side"]);
    git(root_dir, &["checkout", "-q", "main"]);
    std::fs::write(root_dir.join("a.txt"), "main\n").unwrap();
    git(root_dir, &["commit", "-qam", "main"]);
    assert!(!git_try(root_dir, &["merge", "side"]), "the merge conflicts");
    std::fs::write(root_dir.join("n.txt"), "n\n").unwrap();
    let (root, mut cx) = open_dir(cx, root_dir, &root_dir.join("a.txt"));
    run(&root, &mut cx, Command::FocusScm);
    until(&root, &mut cx, |a| {
        !a.git.running() && a.git.status.as_ref().is_some_and(|s| s.entries.len() == 2)
    });
    cx.run_until_parked();
    // Rows: Merge Changes header, a.txt, Changes header, n.txt.
    let at = row_point(&root, &cx, 3);
    right_click_at(&mut cx, at);
    assert!(
        root.read_with(&cx, |r, _| r.app.context_menu.is_none()),
        "an ordinary file row has no menu"
    );
    let at = row_point(&root, &cx, 1);
    right_click_at(&mut cx, at);
    assert!(
        root.read_with(&cx, |r, _| r.app.context_menu.is_some()),
        "the conflicted file's menu"
    );
}

#[gpui::test]
fn gui_g_review_rows_open_a_menu(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = reviewed(cx, 3, 1, 1);
    let top = root.update(&mut cx, |r, _| r.app.side_review(30, 1)).top.len();
    let p = row_point(&root, &cx, top + 1);
    right_click_at(&mut cx, p);
    assert!(
        root.read_with(&cx, |r, _| r.app.context_menu.is_some()),
        "a file row's menu"
    );
    // Any press elsewhere closes it; then the blank space under the lists has the panel's.
    let p = cell_point(&root, &cx, 3, 1);
    click_at(&mut cx, p);
    assert!(root.read_with(&cx, |r, _| r.app.context_menu.is_none()));
    let p = row_point(&root, &cx, 0);
    right_click_at(&mut cx, p);
    assert!(
        root.read_with(&cx, |r, _| r.app.context_menu.is_some()),
        "the summary's menu"
    );
}

/// A workspace with `n` files (`f000.txt` …), the first open, drawn.
fn many_files(cx: &mut TestAppContext, n: usize) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..n {
        std::fs::write(dir.path().join(format!("f{i:03}.txt")), "line\n".repeat(500)).unwrap();
    }
    let (root, cx) = open_dir(cx, dir.path(), &dir.path().join("f000.txt"));
    (root, cx, dir)
}

/// The Explorer's tree has a scroll bar: its thumb shows once the list is taller than the body, a
/// press on the track below the thumb pages there, and dragging the thumb scrolls with the pointer.
#[gpui::test]
fn gui_g_explorer_scroll_bar_clicks_and_drags(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = many_files(cx, 120);
    until(&root, &mut cx, |a| a.explorer.row_count() == 120);
    cx.run_until_parked();
    let geom = side_state(&root, &cx)
        .bars()
        .into_iter()
        .next()
        .expect("the tree has a bar");
    let scroll = |root: &Entity<Root>, cx: &VisualTestContext| root.read_with(cx, |r, _| r.app.explorer.scroll);
    assert_eq!(scroll(&root, &cx), 0);
    let s = side_state(&root, &cx);
    let x = s.layout.left + s.layout.width - gpui::px(10.);
    let bar = root
        .update(&mut cx, |r, _| r.app.side_bar(geom.target, geom.len))
        .expect("a thumb");
    // A press below the thumb jumps there.
    let below = point(x, geom.top + gpui::px(f32::from(bar.start + bar.len + 40)));
    click_at(&mut cx, below);
    let jumped = scroll(&root, &cx);
    assert!(jumped > 0, "the track press scrolled");

    // Dragging the thumb down moves the list further.
    let bar = root
        .update(&mut cx, |r, _| r.app.side_bar(geom.target, geom.len))
        .unwrap();
    let on_thumb = point(x, geom.top + gpui::px(f32::from(bar.start + bar.len / 2)));
    press(&mut cx, on_thumb, 1);
    assert!(
        root.read_with(&cx, |r, _| r.app.side_dragging()),
        "the thumb arms a drag"
    );
    let to = on_thumb + point(gpui::px(0.), gpui::px(30.));
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, to);
    cx.run_until_parked();
    assert!(scroll(&root, &cx) > jumped, "the drag scrolled further");
}

/// A list that fits has no scroll bar.
#[gpui::test]
fn gui_g_short_lists_have_no_scroll_bar(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello");
    until(&root, &mut cx, |a| a.explorer.row_count() == 2);
    let geom = side_state(&root, &cx).bars().into_iter().next().expect("a tree region");
    assert!(
        root.update(&mut cx, |r, _| r.app.side_bar(geom.target, geom.len))
            .is_none()
    );
}

/// The wheel over the Explorer's tree scrolls it; over the editor it scrolls the editor and
/// leaves the tree alone.
#[gpui::test]
fn gui_g_wheel_scrolls_the_tree_and_falls_through_to_the_editor(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = many_files(cx, 120);
    until(&root, &mut cx, |a| a.explorer.row_count() == 120);
    let tree = |root: &Entity<Root>, cx: &VisualTestContext| root.read_with(cx, |r, _| r.app.explorer.scroll);
    let list = row_point(&root, &cx, 2);
    root.update_in(&mut cx, |r, _, cx| r.side_wheel(0., -9., list, cx));
    cx.run_until_parked();
    assert!(tree(&root, &cx) > 0, "the wheel over the tree scrolled it");
    let editor_top = |root: &Entity<Root>, cx: &mut VisualTestContext| {
        root.update(cx, |r, _| r.app.active_mut().map_or(0, |(_, v)| v.top_line()))
    };
    assert_eq!(editor_top(&root, &mut cx), 0, "the side wheel left the editor");
    let (before, editor) = (tree(&root, &cx), cell_point(&root, &cx, 1, 1));
    root.update_in(&mut cx, |r, _, cx| r.wheel(0., -9., editor, Modifiers::default(), cx));
    cx.run_until_parked();
    assert_eq!(tree(&root, &cx), before, "the wheel over the editor leaves the tree");
    assert!(editor_top(&root, &mut cx) > 0, "the wheel over the editor scrolled it");
    let up = root.update_in(&mut cx, |r, _, cx| {
        r.side_wheel(0., 9., list, cx);
        r.app.explorer.scroll
    });
    assert!(up < before, "a notch up scrolls back");
}

/// The wheel over Search's results scrolls them, and a long list has a scroll bar.
#[gpui::test]
fn gui_g_wheel_scrolls_search_results_and_the_bar_drags(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let dir = tempfile::tempdir().unwrap();
    for i in 0..80 {
        std::fs::write(dir.path().join(format!("m{i:02}.txt")), "foo\n").unwrap();
    }
    let (root, mut cx) = open_dir(cx, dir.path(), &dir.path().join("m00.txt"));
    run(&root, &mut cx, Command::FindInFiles);
    cx.simulate_input("foo");
    until(&root, &mut cx, |a| {
        a.search.as_ref().is_some_and(|r| r.done && r.total == 80) && a.search_view.deadline().is_none()
    });
    cx.run_until_parked();
    let top = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| {
            r.app.search.as_ref().map_or(0, |s| r.app.search_view.scroll(s))
        })
    };
    assert_eq!(top(&root, &cx), 0);
    let region = region_of(&root, &cx, |k| matches!(k, side::RegionKind::SearchList { .. }));
    let list = row_point(&root, &cx, region.first + 2);
    root.update_in(&mut cx, |r, _, cx| r.side_wheel(0., -12., list, cx));
    cx.run_until_parked();
    let wheeled = top(&root, &cx);
    assert!(wheeled > 0, "the wheel scrolled the results");

    let s = side_state(&root, &cx);
    let geom = s.bars().into_iter().next().expect("the results have a bar");
    assert_eq!(geom.target, jed::gui::ScrollTarget::Side(jed::gui::SidePanel::Search));
    let bar = root
        .update(&mut cx, |r, _| r.app.side_bar(geom.target, geom.len))
        .expect("a thumb");
    let x = s.layout.left + s.layout.width - gpui::px(10.);
    let on_thumb = point(x, geom.top + gpui::px(f32::from(bar.start + bar.len / 2)));
    press(&mut cx, on_thumb, 1);
    let to = on_thumb + point(gpui::px(0.), gpui::px(40.));
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, to);
    cx.run_until_parked();
    assert!(top(&root, &cx) > wheeled, "the thumb drag scrolled the results further");
}

/// The wheel over a history section scrolls that list only.
#[gpui::test]
fn gui_g_wheel_scrolls_a_history_section(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let dir = tempfile::tempdir().unwrap();
    let root_dir = dir.path();
    git(root_dir, &["init", "-q", "-b", "main"]);
    std::fs::write(root_dir.join("a.txt"), "0\n").unwrap();
    git(root_dir, &["add", "-A"]);
    for i in 0..60 {
        std::fs::write(root_dir.join("a.txt"), format!("{i}\n")).unwrap();
        git(
            root_dir,
            &["commit", "-qa", "-m", &format!("commit {i}"), "--allow-empty"],
        );
    }
    let (root, mut cx) = open_dir(cx, root_dir, &root_dir.join("a.txt"));
    until(&root, &mut cx, |a| {
        !a.git.running() && a.git.status.is_some() && a.git_history.commits.len() >= 60
    });
    cx.run_until_parked();
    let g = region_of(&root, &cx, |k| matches!(k, side::RegionKind::GitHistory { .. }));
    let top = |root: &Entity<Root>, cx: &mut VisualTestContext| {
        root.update(cx, |r, _| r.app.side_explorer(20).history.map_or(0, |h| h.top))
    };
    assert_eq!(top(&root, &mut cx), 0);
    let at = row_point(&root, &cx, g.first + 3);
    root.update_in(&mut cx, |r, _, cx| r.side_wheel(0., -9., at, cx));
    cx.run_until_parked();
    assert!(top(&root, &mut cx) > 0, "the wheel over the history rows scrolled them");
    assert_eq!(root.read_with(&cx, |r, _| r.app.explorer.scroll), 0, "and not the tree");
}

/// Hovering the Source Control row it already hovers runs no turn and asks for no frame.
#[gpui::test]
fn gui_g_side_move_over_the_same_row_asks_for_no_frame(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_repo(cx);
    run(&root, &mut cx, Command::FocusScm);
    until(&root, &mut cx, |a| {
        !a.git.running() && a.git.status.as_ref().is_some_and(|s| s.entries.len() == 2)
    });
    cx.run_until_parked();
    // A move over row 1 (a file) hovers it: a frame is wanted.
    cx.simulate_mouse_move(row_point(&root, &cx, 1), None, Modifiers::default());
    cx.run_until_parked();
    let hovered = root.read_with(&cx, |r, _| r.app.scm.hover.clone());
    assert!(hovered.is_some(), "the row is hovered");
    // The same row again: nothing changes, no turn runs and nothing asks for a frame.
    let turns = root.read_with(&cx, |r, _| r.turns);
    cx.simulate_mouse_move(
        row_point(&root, &cx, 1) + point(gpui::px(3.), gpui::px(0.)),
        None,
        Modifiers::default(),
    );
    assert!(
        !root.read_with(&cx, |r, _| r.app.redraw_pending()),
        "a move that changed nothing asks for no redraw"
    );
    assert_eq!(root.read_with(&cx, |r, _| r.turns), turns, "and runs no turn");
    // A move to another row does run one.
    cx.simulate_mouse_move(row_point(&root, &cx, 2), None, Modifiers::default());
    assert!(root.read_with(&cx, |r, _| r.turns) > turns, "a new row runs a turn");
}

/// A drag that began in a Search input ends with any release, outside the window too, and
/// can't outlive the app's drag.
#[gpui::test]
fn gui_g_a_release_outside_the_window_ends_a_field_drag(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = searched(cx);
    let s = side_state(&root, &cx);
    let at = point(s.layout.left + gpui::px(60.), s.layout.body_top + gpui::px(ROW_H * 0.5));
    press(&mut cx, at, 1);
    assert!(
        root.read_with(&cx, |r, _| r.field_drag.is_some()),
        "the press began a field drag"
    );
    cx.simulate_mouse_up(
        point(gpui::px(-300.), gpui::px(-300.)),
        gpui::MouseButton::Left,
        Modifiers::default(),
    );
    cx.run_until_parked();
    assert!(root.read_with(&cx, |r, _| r.field_drag.is_none() && !r.app.side_dragging()));

    // A stale one (the app's drag already ended) is cleared by the next pointer event.
    root.update(&mut cx, |r, _| r.field_drag = Some(jed::gui::SearchInput::Query));
    cx.simulate_mouse_move(cell_point(&root, &cx, 2, 2), None, Modifiers::default());
    cx.run_until_parked();
    assert!(root.read_with(&cx, |r, _| r.field_drag.is_none()));
}

/// The wheel over the Tools view stays in the panel: its rows fit, so nothing moves, and the
/// editor does not scroll.
#[gpui::test]
fn gui_g_wheel_over_tools_stays_in_the_panel(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &"line\n".repeat(500));
    run(&root, &mut cx, Command::ShowTools);
    cx.run_until_parked();
    let at = row_point(&root, &cx, 0);
    root.update_in(&mut cx, |r, _, cx| r.side_wheel(0., -9., at, cx));
    cx.run_until_parked();
    let (top, tools) = root.update(&mut cx, |r, _| {
        (
            r.app.active_mut().map_or(0, |(_, v)| v.top_line()),
            r.app.side_tools(20).scroll,
        )
    });
    assert_eq!((top, tools), (0, 0));
}

/// Shift-click picks a range of Source Control files and Ctrl-click toggles one: the modifiers of
/// the press reach the app through every native row's handler.
#[gpui::test]
fn gui_g_scm_modifier_clicks_pick_files(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_repo(cx);
    run(&root, &mut cx, Command::FocusScm);
    until(&root, &mut cx, |a| {
        !a.git.running() && a.git.status.as_ref().is_some_and(|s| s.entries.len() == 2)
    });
    cx.run_until_parked();
    let picked = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| {
            let status = r.app.git.status.as_ref().unwrap();
            let rows = r.app.scm.rows(status);
            r.app.scm.picked(&rows).len()
        })
    };
    let press_mod = |cx: &mut VisualTestContext, at: Point<Pixels>, modifiers: Modifiers| {
        cx.simulate_event(gpui::MouseDownEvent {
            position: at,
            modifiers,
            button: gpui::MouseButton::Left,
            click_count: 1,
            first_mouse: false,
        });
        cx.simulate_mouse_up(at, gpui::MouseButton::Left, modifiers);
        cx.run_until_parked();
    };
    // Row 0 is the Changes header, rows 1 and 2 its files.
    let (first, second) = (row_point(&root, &cx, 1), row_point(&root, &cx, 2));
    click_at(&mut cx, first);
    assert_eq!(picked(&root, &cx), 0, "a plain click picks nothing");
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    press_mod(&mut cx, second, shift);
    assert_eq!(picked(&root, &cx), 2, "shift-click picks the range");
    let ctrl = Modifiers {
        control: true,
        ..Modifiers::default()
    };
    press_mod(&mut cx, first, ctrl);
    assert_eq!(picked(&root, &cx), 0, "ctrl-click takes a file out of the picked ones");
    press_mod(&mut cx, first, ctrl);
    assert_eq!(picked(&root, &cx), 2, "ctrl-click adds a file to the selected one");
}

// gui-h1: the editor popups. The hover, the completion list and the code action list are painted
// natively over the groups from the app's neutral views, placed from the editor font's cell
// metrics; presses and the wheel on them go through `workspace_mouse` like any editor pointer.

/// A window on `a.txt` with a few words and `al` typed at the end, the cursor after it and word
/// completion asked for (no server: the buffer's words).
fn completing(cx: &mut TestAppContext) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let mut text = String::from("alpha\nalphabet\nalpine\n");
    for i in 0..20 {
        text.push_str(&format!("alx{i:02}\n"));
    }
    text.push_str("al");
    let (root, mut cx, dir) = open(cx, &text);
    run(
        &root,
        &mut cx,
        Command::Move {
            motion: Motion::DocEnd,
            select: false,
        },
    );
    run(&root, &mut cx, Command::TriggerSuggest);
    until(&root, &mut cx, |a| {
        a.completion.popup.as_ref().is_some_and(|p| !p.shown.is_empty())
    });
    cx.run_until_parked();
    (root, cx, dir)
}

#[gpui::test]
fn gui_h_completion_list_is_placed_from_the_cursor_cell_and_a_click_accepts(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = completing(cx);
    let f = layout(&root, &cx);
    let v = f.popups.completion.clone().expect("the list is laid out");
    let g = f.groups.iter().find(|g| g.active).unwrap();
    let hit = layouts(&root, &cx).get(g.id).expect("the group's grid").grid;
    // The word `al` starts at the text area's left on the last line.
    assert_eq!(v.cell.0, hit.gutter_cols as u16);
    let len = root.read_with(&cx, |r, _| r.app.active_buffer().unwrap().rope.len());
    assert_eq!(v.at.0, len - 2, "the word's first byte");
    let label: String = v.content.rows[1].runs.iter().map(|r| r.text.as_str()).collect();
    // A real press on the second row's painted pixels accepts it.
    let at = piece_point(&root, &cx, crate::overlay::Piece::CompletionRow(v.content.top + 1));
    click_at(&mut cx, at);
    cx.run_until_parked();
    assert!(root.read_with(&cx, |r, _| r.app.completion.popup.is_none()));
    assert!(text(&root, &cx).ends_with(&format!("\n{label}")), "{label} inserted");
}

/// A completion label split into runs by the filter's highlighted match is laid out as one line
/// of text in its row, not a run per line stacked past the row's height.
#[gpui::test]
fn gui_h_a_completion_labels_runs_stay_on_one_line(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, cx, _dir) = completing(cx);
    let v = layout(&root, &cx).popups.completion.clone().unwrap();
    let row = &v.content.rows[0];
    assert!(
        row.runs.len() > 1,
        "the typed `al` is highlighted apart from the rest: {row:?}"
    );
    let label = piece_bounds(&root, &cx, crate::overlay::Piece::CompletionLabel(v.content.top));
    let line = piece_bounds(&root, &cx, crate::overlay::Piece::CompletionRow(v.content.top));
    assert!(
        label.size.height <= line.size.height,
        "the label ({label:?}) fits its row ({line:?})"
    );
}

#[gpui::test]
fn gui_h_the_wheel_scrolls_the_completion_list_and_not_the_editor(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = completing(cx);
    let v = layout(&root, &cx).popups.completion.clone().unwrap();
    assert_eq!(v.content.top, 0);
    let top = |root: &Entity<Root>, cx: &mut VisualTestContext| {
        root.update(cx, |r, _| r.app.active_mut().map_or(0, |(_, v)| v.top_line()))
    };
    let before = top(&root, &mut cx);
    let at = piece_point(&root, &cx, crate::overlay::Piece::CompletionRow(v.content.top));
    wheel_at(&mut cx, at, true);
    let after = layout(&root, &cx).popups.completion.clone().expect("still open");
    assert!(after.content.top > 0, "the list scrolled");
    assert_eq!(top(&root, &mut cx), before, "the editor did not");
}

#[gpui::test]
fn gui_h_hover_is_laid_out_above_its_anchor_and_scrolls_with_the_wheel(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &"word\n".repeat(30));
    for _ in 0..20 {
        run(
            &root,
            &mut cx,
            Command::Move {
                motion: Motion::Down,
                select: false,
            },
        );
    }
    root.update(&mut cx, |r, cx| {
        r.app.demo_hover(40);
        r.turn(cx);
    });
    cx.run_until_parked();
    let f = layout(&root, &cx);
    let v = f.popups.hover.clone().expect("the hover is laid out");
    assert!(v.content.more_below && !v.content.more_above);
    // The anchor is the cursor's byte and its row in the group's text area.
    assert_eq!(v.cell.1, 20, "the cursor's row");
    let at = root.update(&mut cx, |r, _| r.app.active_mut().unwrap().1.selections.primary().head);
    assert_eq!(v.at, at);
    let over = piece_point(&root, &cx, crate::overlay::Piece::Hover);
    wheel_at(&mut cx, over, true);
    let v = layout(&root, &cx).popups.hover.clone().unwrap();
    let (top, rows, shown) = root.read_with(&cx, |r, _| {
        let p = r.app.hover.popup.as_ref().expect("still open");
        (p.top, p.rows, p.shown)
    });
    assert!(top > 0, "scrolled: top {top} of {rows}, {shown} shown");
    assert!(v.content.more_above, "scrolled");
    assert!(
        v.content.lines[0]
            .runs
            .iter()
            .map(|r| r.text.as_str())
            .collect::<String>()
            != "hover row 0"
    );
}

// gui-h2: the editor's context menu at the press pixel, the quick diff peek, the tab tooltip and
// the find widget.

#[gpui::test]
fn gui_h_a_right_press_in_the_editor_opens_the_menu_at_the_pixel(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "alpha beta\n");
    let at = cell_point(&root, &cx, 3, 0);
    right_click_at(&mut cx, at);
    let (view, menu_at) = root.read_with(&cx, |r, _| (r.app.context_menu_view(), r.menu_at));
    assert!(view.is_some_and(|m| !m.rows.is_empty()), "the editor's menu opened");
    assert_eq!(menu_at, Some(at), "at the pixel the press was at");
    // A press elsewhere closes it and forgets the place.
    let away = cell_point(&root, &cx, 8, 0);
    click_at(&mut cx, away);
    assert!(root.read_with(&cx, |r, _| r.app.context_menu.is_none() && r.menu_at.is_none()));
}

#[gpui::test]
fn gui_h_the_find_widget_pads_the_editor_and_takes_toggle_and_input_presses(cx: &mut TestAppContext) {
    use jed::gui::FindField;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "alpha beta alpha\n");
    // The text's origin with no find widget (the layout to compare the padded one against).
    let closed = root.read_with(&cx, |r, _| {
        r.frame
            .as_ref()
            .expect("the workspace has painted")
            .area
            .groups
            .iter()
            .find(|g| g.model.active_group)
            .expect("a focused group")
            .editor_origin
            .y
    });
    run(&root, &mut cx, Command::OpenFind);
    cx.simulate_keystrokes("a l p h a");
    cx.run_until_parked();
    let v = root.read_with(&cx, |r, _| r.app.find_view().expect("the widget is open"));
    assert_eq!(v.query_text.text, "alpha");
    // The widget's pixel height (in the UI font) decides the rows the text gives up: the
    // padded text origin is the find-closed one, pushed down by that many editor rows.
    let (open, line_height) = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace has painted");
        let g = f
            .area
            .groups
            .iter()
            .find(|g| g.model.active_group)
            .expect("a focused group");
        (g.editor_origin.y, f.metrics.line_height)
    });
    // The painted box's height, which is what `find::height` gives the pad.
    let height = piece_bounds(&root, &cx, crate::overlay::Piece::Find).size.height;
    assert_eq!(height, crate::find::height(&v), "the box is as tall as the pad counts");
    let pad = (height / line_height).ceil() as u32;
    assert!(pad >= 1, "the widget's rows push the text down");
    assert_eq!(
        open,
        closed + line_height * pad as f32,
        "the rows start below the find-closed layout by the widget's pixel height"
    );
    // The frame's bounds are those rows (the input method's popup and `cell_at` use them), not
    // the whole content above the find pad.
    let (frame_bounds, rows_origin, cells, advance, line) = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace has painted");
        let g = f
            .area
            .groups
            .iter()
            .find(|g| g.model.active_group)
            .expect("a focused group");
        (
            f.bounds,
            g.editor_origin,
            g.editor,
            f.metrics.advance,
            f.metrics.line_height,
        )
    });
    assert_eq!(frame_bounds.origin, rows_origin);
    assert_eq!(
        frame_bounds.size,
        gpui::size(advance * f32::from(cells.width), line * f32::from(cells.height))
    );

    // A real press on the first toggle's painted pixels flips the option.
    use crate::overlay::Piece;
    let toggle = piece_point(&root, &cx, Piece::FindToggle(0));
    click_at(&mut cx, toggle);
    assert!(root.read_with(&cx, |r, _| r.app.find_options.case_sensitive));

    // A press at the query's left edge puts the caret at 0, past its text at the right edge at
    // 5; the fields registered where the text painted, so the offsets come from the shaped line.
    let q = piece_bounds(&root, &cx, Piece::FindInput(FindField::Find));
    let left = point(q.origin.x + gpui::px(1.), q.center().y);
    let right = point(q.origin.x + q.size.width - gpui::px(2.), q.center().y);
    let caret = |root: &Entity<Root>, cx: &VisualTestContext| root.read_with(cx, |r, _| r.app.find.query.cursor);
    click_at(&mut cx, left);
    assert_eq!(caret(&root, &cx), 0);
    click_at(&mut cx, right);
    assert_eq!(caret(&root, &cx), 5);
    // A drag from the left edge to a point past the text selects it all.
    press(&mut cx, left, 1);
    cx.simulate_mouse_move(right, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, right);
    cx.run_until_parked();
    let selection = root.read_with(&cx, |r, _| r.app.find.query.selection());
    assert_eq!(selection, Some(0..5));
}

#[gpui::test]
fn gui_h_the_peek_closes_with_its_x_and_the_tab_tooltip_shows_after_the_rest(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_repo(cx);
    until(&root, &mut cx, |a| {
        a.active_buffer()
            .is_some_and(|b| b.quick_diff.at_line(&b.rope, 0).is_some())
    });
    cx.run_until_parked();
    let f = layout(&root, &cx);
    let g = f.groups.iter().find(|g| g.active).unwrap();
    let gutter = layouts(&root, &cx)
        .get(g.id)
        .expect("the group's grid")
        .grid
        .gutter_cols;
    let marker = editor_cell(&root, &cx, gutter as u16 - 1, 0);
    click_at(&mut cx, marker);
    let v = layout(&root, &cx)
        .popups
        .peek
        .expect("the peek opened below the change");
    assert_eq!(v.content.rows.len(), 2, "one removed line, one added");
    assert_eq!(v.line, 0, "anchored on the change's line");
    // A real press on the close button's painted pixels.
    let at = piece_point(&root, &cx, crate::overlay::Piece::PeekClose);
    click_at(&mut cx, at);
    assert!(root.read_with(&cx, |r, _| r.app.quick_diff.peek.is_none()));
    assert!(layout(&root, &cx).popups.peek.is_none());

    // The tab tooltip: a move over the tab arms it, the rest shows it under the bar.
    let (bar, x0) = (g.bar, g.tabs[0].x0);
    let over = workspace_cell(&root, &cx, x0 + 1, bar.y);
    cx.simulate_mouse_move(over, None, Modifiers::default());
    cx.run_until_parked();
    until(&root, &mut cx, |a| a.tab_tip.shown.is_some());
    cx.run_until_parked();
    let tip = layout(&root, &cx).popups.tab_tip.expect("the tooltip");
    assert_eq!((tip.text.as_str(), tip.index), ("a.txt", 0));
}

/// Typed text reaches the find widget through the input handler (what a real window sends for
/// printable characters), with and without a range, like the palette.
#[gpui::test]
fn gui_h_ranged_ime_text_reaches_the_find_field(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "ab alpha\n");
    run(&root, &mut cx, Command::OpenFind);
    root.update_in(&mut cx, |r, window, cx| {
        r.replace_text_in_range(None, "al", window, cx);
        r.replace_text_in_range(Some(0..1), "p", window, cx);
    });
    assert_eq!(text(&root, &cx), "ab alpha\n", "the buffer is untouched");
    let q = root.read_with(&cx, |r, _| r.app.find.query.text.clone());
    assert_eq!(q, "alp", "both commits reached the field");
}

/// The window pixel at the middle of window cell (`x`, `y`) (the dialog is laid over the whole
/// window, whose cells start at its origin).
fn window_cell(root: &Entity<Root>, cx: &VisualTestContext, x: u16, y: u16) -> Point<Pixels> {
    root.read_with(cx, |r, _| {
        let m = &r.frame.as_ref().expect("the workspace has painted").metrics;
        point(m.advance * (f32::from(x) + 0.5), m.line_height * (f32::from(y) + 0.5))
    })
}

/// The prompt's content for this window.
fn dialog_view(root: &Entity<Root>, cx: &mut VisualTestContext) -> jed::gui::DialogView {
    root.read_with(cx, |r, _| r.app.dialog_view().expect("a prompt is open"))
}

/// The dialog box's painted pixels.
fn dialog_bounds(root: &Entity<Root>, cx: &VisualTestContext) -> gpui::Bounds<Pixels> {
    piece_bounds(root, cx, crate::overlay::Piece::Dialog)
}

/// A prompt is drawn over the window: a button press answers it through the key path and a
/// click on the editor under it does nothing.
#[gpui::test]
fn gui_h_a_dialog_takes_button_presses_and_swallows_the_mouse(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    root.update_in(&mut cx, |r, window, cx| r.replace_text_in_range(None, "X", window, cx));
    run(&root, &mut cx, Command::CloseTab);
    let v = dialog_view(&root, &mut cx);
    assert!(v.lines.iter().any(|l| l.text().contains("Save changes to")));

    // A click on the editor under the dialog (outside its box) does nothing.
    let before = text(&root, &cx);
    let b = dialog_bounds(&root, &cx);
    let outside = b.origin + point(b.size.width + gpui::px(4.), gpui::px(4.));
    click_at(&mut cx, outside);
    assert!(root.read_with(&cx, |r, _| r.app.prompt.is_some()));
    assert_eq!(text(&root, &cx), before);

    // A real press on the Cancel button's painted pixels sends its key (the same path as
    // typing it).
    let cancel = jed::gui::crossterm::event::KeyCode::Char('C');
    let (line, piece) = v
        .lines
        .iter()
        .enumerate()
        .find_map(|(n, l)| l.pieces.iter().position(|p| p.press == Some(cancel)).map(|i| (n, i)))
        .expect("a Cancel button");
    let at = piece_point(&root, &cx, crate::overlay::Piece::DialogButton(line, piece));
    click_at(&mut cx, at);
    assert!(root.read_with(&cx, |r, _| r.app.prompt.is_none()));
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.group().tabs.len()),
        1,
        "Cancel keeps the tab"
    );
}

/// A name prompt: typed text (through the input method) reaches its field, and a press in it
/// places the caret.
#[gpui::test]
fn gui_h_the_name_prompt_field_takes_typing_and_a_press(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    run(&root, &mut cx, Command::SaveAs);
    root.update_in(&mut cx, |r, window, cx| r.replace_text_in_range(None, "zz", window, cx));
    cx.run_until_parked();
    let v = dialog_view(&root, &mut cx);
    let input = v.input.clone().expect("the field is laid out");
    assert!(input.field.text.contains("zz"), "{:?}", input.field.text);
    // A press at the field's left edge puts the caret at 0.
    let field = piece_bounds(&root, &cx, crate::overlay::Piece::DialogField);
    click_at(&mut cx, point(field.origin.x + gpui::px(1.), field.center().y));
    let v = dialog_view(&root, &mut cx);
    assert_eq!(v.input.unwrap().field.cursor, 0);
}

/// A press in the name prompt's field and a drag select the text between them, also when the
/// pointer leaves the field; the release ends it.
#[gpui::test]
fn gui_h_dragging_in_the_name_prompt_field_selects(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    run(&root, &mut cx, Command::SaveAs);
    root.update_in(&mut cx, |r, window, cx| r.replace_text_in_range(None, "zz", window, cx));
    cx.run_until_parked();
    let v = dialog_view(&root, &mut cx);
    assert!(v.input.is_some(), "the field is laid out");
    let field = piece_bounds(&root, &cx, crate::overlay::Piece::DialogField);
    let left = point(field.origin.x + gpui::px(1.), field.center().y);
    press(&mut cx, left, 1);
    assert!(root.read_with(&cx, |r, _| r.dialog_drag));
    // Far right and below the field: the end of the text.
    let far = point(
        field.origin.x + field.size.width - gpui::px(1.),
        field.origin.y + field.size.height * 2.,
    );
    pointer(&root, &mut cx, Pointer::Drag, far);
    let f = dialog_view(&root, &mut cx).input.unwrap().field;
    assert_eq!(f.selection, Some(0..f.text.len()), "{f:?}");
    release(&mut cx, far);
    cx.run_until_parked();
    assert!(root.read_with(&cx, |r, _| !r.dialog_drag), "the release ended the drag");
    // A further move changes nothing.
    pointer(&root, &mut cx, Pointer::Drag, left);
    let f2 = dialog_view(&root, &mut cx).input.unwrap().field;
    assert_eq!(f2.selection, f.selection);
}

// ---- gui-h4: the palette, the cheat sheet and the Keyboard Shortcuts view ----

/// The editor element's painted bounds: the area the cheat sheet and the Keyboard Shortcuts
/// view sit over.
fn editor_area(root: &Entity<Root>, cx: &VisualTestContext) -> gpui::Bounds<Pixels> {
    root.read_with(cx, |r, _| r.frame.as_ref().expect("the editor painted").workspace)
}

/// The palette's content, as `Root::render` asks for it (as many rows as the window holds).
fn palette_view(root: &Entity<Root>, cx: &mut VisualTestContext) -> jed::gui::PaletteView {
    let size = cx.update(|window, _| window.viewport_size());
    root.update(cx, |r, _| {
        let hint = r.app.palette.as_ref().is_some_and(|p| p.hint.is_some());
        r.app
            .palette_view(crate::overlay::palette_rows(size.height, hint))
            .expect("the palette is open")
    })
}

/// The Keyboard Shortcuts view's content, as `Root::render` asks for it.
fn keys_pane(root: &Entity<Root>, cx: &mut VisualTestContext) -> jed::gui::KeysPane {
    let rows = crate::overlay::keys_rows(editor_area(root, cx).size.height);
    root.update(cx, |r, _| r.app.keys_pane(rows).expect("the view is open"))
}

fn cheat_view(root: &Entity<Root>, cx: &mut VisualTestContext) -> jed::gui::CheatView {
    let editor = editor_area(root, cx);
    let columns = crate::overlay::cheat_columns(editor.size.width);
    let rows = crate::overlay::cheat_rows(editor.size.height);
    root.update(cx, |r, _| {
        r.app.cheat_sheet_view(columns, rows).expect("the sheet is open")
    })
}

/// One wheel step at `at`: `down` scrolls the content up.
fn wheel_at(cx: &mut VisualTestContext, at: Point<Pixels>, down: bool) {
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Lines(point(0., if down { -1. } else { 1. })),
        ..Default::default()
    });
    cx.run_until_parked();
}

fn type_in(root: &Entity<Root>, cx: &mut VisualTestContext, text: &str) {
    use gpui::EntityInputHandler;
    root.update_in(cx, |r, window, cx| r.replace_text_in_range(None, text, window, cx));
    cx.run_until_parked();
}

/// The palette is drawn over the window: typed text (through the input method) filters it, a
/// click on a row runs that command, a click outside closes it, the wheel scrolls its list.
#[gpui::test]
fn gui_h_the_palette_takes_typing_row_clicks_and_the_wheel(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    run(&root, &mut cx, Command::ShowCommands);
    let v = palette_view(&root, &mut cx);
    assert_eq!(v.rows.len(), 14);
    // The wheel over the box scrolls the list (the backdrop's own handler, reached through the
    // box's children).
    let boxed = piece_bounds(&root, &cx, crate::overlay::Piece::Palette);
    wheel_at(&mut cx, boxed.origin + point(gpui::px(10.), gpui::px(10.)), true);
    assert!(root.read_with(&cx, |r, _| r.app.palette.as_ref().unwrap().scroll) > 0);
    // So does the wheel outside the box (the palette has every event).
    wheel_at(&mut cx, point(gpui::px(1.), gpui::px(20.)), false);
    assert_eq!(root.read_with(&cx, |r, _| r.app.palette.as_ref().unwrap().scroll), 0);

    type_in(&root, &mut cx, "Keyboard Cheat");
    let v = palette_view(&root, &mut cx);
    let (_, row) = v
        .rows
        .iter()
        .enumerate()
        .find(|(_, r)| r.label.iter().any(|x| x.text.contains("Cheat")) || r.label.iter().any(|x| x.hit))
        .expect("the command is listed");
    assert!(row.label.iter().any(|r| r.hit));
    // A real press on the row's painted pixels runs it (its own element sends its index).
    let at = piece_point(&root, &cx, crate::overlay::Piece::PaletteRow(row.index));
    click_at(&mut cx, at);
    assert!(
        root.read_with(&cx, |r, _| r.app.palette.is_none()),
        "the row was accepted"
    );
    assert!(
        root.read_with(&cx, |r, _| r.app.cheat_sheet.is_some()),
        "its command ran"
    );

    // A click outside closes a palette (and does nothing else).
    root.update(&mut cx, |r, _| r.app.cheat_sheet = None);
    run(&root, &mut cx, Command::ShowCommands);
    let before = text(&root, &cx);
    let spot = window_cell(&root, &cx, 2, 25);
    click_at(&mut cx, spot);
    assert!(root.read_with(&cx, |r, _| r.app.palette.is_none()));
    assert_eq!(text(&root, &cx), before);
}

/// A press in the palette's input places the caret and a drag selects, also off the box.
#[gpui::test]
fn gui_h_the_palette_input_takes_a_press_and_a_drag(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    run(&root, &mut cx, Command::ShowCommands);
    type_in(&root, &mut cx, "hello");
    let v = palette_view(&root, &mut cx);
    assert!(v.field.text.ends_with("hello") && v.placeholder.is_empty());
    let input = piece_bounds(&root, &cx, crate::overlay::Piece::PaletteInput);
    let left = point(input.origin.x + gpui::px(1.), input.center().y);
    press(&mut cx, left, 1);
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.palette.as_ref().unwrap().field.cursor),
        0
    );
    assert!(root.read_with(&cx, |r, _| r.app.overlay_dragging()));
    // Right of the text and below the input (over a row).
    let far = point(
        input.origin.x + input.size.width - gpui::px(2.),
        input.origin.y + input.size.height * 2.,
    );
    pointer(&root, &mut cx, Pointer::Drag, far);
    let f = root.read_with(&cx, |r, _| r.app.palette.as_ref().unwrap().field.selection());
    assert_eq!(f.map(|s| s.start), Some(0), "the drag selected to the end");
    release(&mut cx, far);
    cx.run_until_parked();
    assert!(root.read_with(&cx, |r, _| !r.app.overlay_dragging()));
    // A release outside the window is never seen: the next plain move drops the drag.
    press(&mut cx, left, 1);
    assert!(root.read_with(&cx, |r, _| r.app.overlay_dragging()));
    pointer(&root, &mut cx, Pointer::Moved, far);
    assert!(root.read_with(&cx, |r, _| !r.app.overlay_dragging()));
}

/// The cheat sheet is drawn over the editor area: the wheel scrolls it, its scroll bar pages
/// it, a click inside does nothing and a click outside closes it.
#[gpui::test]
fn gui_h_the_cheat_sheet_scrolls_and_closes(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(260.)));
    cx.run_until_parked();
    run(&root, &mut cx, Command::CheatSheet);
    let v = cheat_view(&root, &mut cx);
    assert!(!v.columns.is_empty() && root.read_with(&cx, |r, _| r.app.cheat_sheet.is_some()));
    // The box is centred over the editor area: the wheel over it scrolls the sheet.
    let size = cx.update(|window, _| window.viewport_size());
    let inside = point(size.width / 2., size.height / 2.);
    wheel_at(&mut cx, inside, true);
    let top = root.read_with(&cx, |r, _| r.app.cheat_sheet.as_ref().unwrap().top);
    assert!(top > 0, "the wheel scrolled the sheet");
    // A real press on the track below the thumb pages it further.
    let geom = root.read_with(&cx, |r, _| r.overlay_bar.expect("the sheet's track"));
    let bar = root
        .update(&mut cx, |r, _| r.app.side_bar(geom.target, geom.len))
        .expect("a thumb");
    let below = geom.top + gpui::px(f32::from(bar.start + bar.len) + 4.);
    click_at(&mut cx, point(geom.x + gpui::px(5.), below));
    let paged = root.read_with(&cx, |r, _| r.app.cheat_sheet.as_ref().unwrap().top);
    assert!(paged > top, "a press below the thumb paged the sheet: {paged} > {top}");
    // A click inside the centred box keeps it.
    click_at(&mut cx, inside);
    assert!(root.read_with(&cx, |r, _| r.app.cheat_sheet.is_some()));
    // Outside it (the activity bar, left of the editor area) closes it.
    let spot = window_cell(&root, &cx, 0, 0);
    click_at(&mut cx, spot);
    assert!(root.read_with(&cx, |r, _| r.app.cheat_sheet.is_none()));
}

/// The Keyboard Shortcuts view: shown with its rows, a row click selects it, the wheel scrolls
/// it, the record hint replaces the search text, a click outside closes it.
#[gpui::test]
fn gui_h_the_keyboard_shortcuts_view_selects_scrolls_and_closes(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    run(&root, &mut cx, Command::KeyboardShortcuts);
    let v = keys_pane(&root, &mut cx);
    assert!(v.rows.len() > 5);
    let row = v.rows[2].clone();
    // A real press on the row's painted pixels.
    let at = piece_point(&root, &cx, crate::overlay::Piece::KeysRow(row.index));
    click_at(&mut cx, at);
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.keys.as_ref().unwrap().selected),
        row.index
    );
    let at = editor_area(&root, &cx).center();
    wheel_at(&mut cx, at, true);
    let top = root.read_with(&cx, |r, _| r.app.keys.as_ref().unwrap().top);
    assert!(top > 0, "the wheel scrolled the list");
    // A real press on the track below the thumb pages it further.
    let geom = root.read_with(&cx, |r, _| r.overlay_bar.expect("the view's track"));
    let bar = root
        .update(&mut cx, |r, _| r.app.side_bar(geom.target, geom.len))
        .expect("a thumb");
    let below = geom.top + gpui::px(f32::from(bar.start + bar.len) + 4.);
    click_at(&mut cx, point(geom.x + gpui::px(5.), below));
    let paged = root.read_with(&cx, |r, _| r.app.keys.as_ref().unwrap().top);
    assert!(paged > top, "a press below the thumb paged the list: {paged} > {top}");
    root.update(&mut cx, |r, _| r.app.keys.as_mut().unwrap().record = true);
    assert!(keys_pane(&root, &mut cx).record);
    // The side panel's activity bar is under the overlay's backdrop: a click there closes the
    // view and does not switch the side view.
    let panel = root.read_with(&cx, |r, _| r.app.ui.side_panel);
    let spot = window_cell(&root, &cx, 0, 0);
    click_at(&mut cx, spot);
    assert!(root.read_with(&cx, |r, _| r.app.keys.is_none()));
    assert_eq!(root.read_with(&cx, |r, _| r.app.ui.side_panel), panel);
}

/// A tab's menu opens a row below the tab, as in the TUI, not at the pointer.
#[gpui::test]
fn gui_h_a_tab_menu_opens_below_the_tab(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    let tabs = layout(&root, &cx).groups[0].tabs.clone();
    let tab = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().area.groups[0].tabs[0].bounds);
    let at = workspace_cell(&root, &cx, tabs[0].x0 + 1, 0);
    pointer(&root, &mut cx, Pointer::Right, at);
    cx.run_until_parked();
    let (menu, menu_at) = root.read_with(&cx, |r, _| (r.app.context_menu_view(), r.menu_at));
    assert!(menu.is_some(), "the tab menu opened");
    assert_eq!(
        menu_at,
        Some(point(tab.origin.x, tab.origin.y + tab.size.height)),
        "the GUI places it at the pixel below the tab"
    );
}

/// The hover's "Quick Fix…" link opens the code action list when pressed.
#[gpui::test]
fn gui_h_the_hovers_quick_fix_link_opens_the_code_action_list(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "\n\n\nwrongword\n");
    for _ in 0..3 {
        run(
            &root,
            &mut cx,
            Command::Move {
                motion: Motion::Down,
                select: false,
            },
        );
    }
    root.update(&mut cx, |r, cx| {
        r.app.demo_quick_fixes();
        r.turn(cx);
    });
    cx.run_until_parked();
    let v = layout(&root, &cx).popups.hover.clone().expect("the hover is drawn");
    assert!(v.content.lines.iter().any(|l| l.link), "it has the Quick Fix row");
    // A real press on the link row's painted pixels opens the list (the row is its own element).
    let at = piece_point(&root, &cx, crate::overlay::Piece::HoverLink);
    click_at(&mut cx, at);
    assert!(
        root.read_with(&cx, |r, _| r.app.hover.popup.is_none()),
        "the hover closed"
    );
    let list = layout(&root, &cx).popups.code_actions.clone().expect("the list opened");
    assert!(
        list.content
            .rows
            .iter()
            .any(|r| r.runs.iter().any(|run| run.text.contains("Make it right")))
    );
}

/// The lightbulb is drawn in the gutter beside a line with fixes and a press on it opens the
/// code action list.
#[gpui::test]
fn gui_h_the_lightbulb_click_opens_the_code_action_list(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "wrongword\n");
    root.update(&mut cx, |r, cx| {
        r.app.demo_quick_fixes();
        r.app.hover.popup = None;
        r.turn(cx);
    });
    cx.run_until_parked();
    let (group, rect) = layout(&root, &cx).popups.bulb.expect("the lightbulb is drawn");
    assert_eq!(group, root.read_with(&cx, |r, _| r.app.groups.active));
    // The bulb is hit at the pixels its gutter cells are painted at: its row below the tab bar.
    let g = layout(&root, &cx)
        .groups
        .into_iter()
        .find(|g| g.id == group)
        .expect("the bulb's group");
    let at = editor_cell(
        &root,
        &cx,
        rect.x.saturating_sub(g.editor.x),
        rect.y.saturating_sub(g.editor.y),
    );
    let target = root.update(&mut cx, |r, _| {
        let f = r.frame.clone().expect("painted");
        f.target(&mut r.app, at)
    });
    assert!(
        matches!(&target, jed::gui::MouseTarget::Editor(hit)
            if matches!(hit.special, jed::gui::Special::Bulb(g) if g == group)),
        "the click lands on the bulb: {target:?}"
    );
    click_at(&mut cx, at);
    assert!(
        layout(&root, &cx).popups.code_actions.is_some(),
        "the click listed the fixes: target {target:?}"
    );
}

/// Dragging the Keyboard Shortcuts view's scroll thumb: the moves while the pointer stays over
/// the one-cell track reach the app too, so the list follows the thumb.
#[gpui::test]
fn gui_h_the_keys_thumb_drag_follows_the_pointer_over_the_track(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    run(&root, &mut cx, Command::KeyboardShortcuts);
    // The view fills the editor area; its track is the last column of the list (below the
    // box's padding, the title, the search box and a blank row).
    // The thumb starts at the track's top (the bar painted there): a real press on it.
    let geom = root.read_with(&cx, |r, _| r.overlay_bar.expect("the view's track"));
    let grab = point(geom.x + gpui::px(5.), geom.top + gpui::px(1.));
    press(&mut cx, grab, 1);
    assert!(
        root.read_with(&cx, |r, _| r.app.overlay_dragging()),
        "the thumb is held"
    );
    let lower = point(grab.x, geom.top + gpui::px(f32::from(geom.len) / 2.));
    cx.simulate_mouse_move(lower, gpui::MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let top_now = root.read_with(&cx, |r, _| r.app.keys.as_ref().unwrap().top);
    assert!(top_now > 0, "the list followed the thumb over the track");
    release(&mut cx, lower);
    cx.run_until_parked();
    assert!(root.read_with(&cx, |r, _| !r.app.overlay_dragging()));
}

/// A press in the name prompt's field whose release is never seen, then the prompt closed by a
/// key: the next click is an ordinary one.
#[gpui::test]
fn gui_h_a_prompt_closed_by_a_key_during_a_field_press_does_not_eat_the_next_click(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello world\n");
    run(&root, &mut cx, Command::SaveAs);
    let v = dialog_view(&root, &mut cx);
    assert!(v.input.is_some(), "the field is laid out");
    let field = piece_bounds(&root, &cx, crate::overlay::Piece::DialogField);
    let at = point(field.origin.x + gpui::px(1.), field.center().y);
    press(&mut cx, at, 1);
    assert!(root.read_with(&cx, |r, _| r.dialog_drag));
    // No release arrives; Escape closes the prompt.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(root.read_with(&cx, |r, _| r.app.prompt.is_none()));
    // A click in the editor now moves the caret.
    let spot = editor_cell(&root, &cx, 20, 0);
    click_at(&mut cx, spot);
    assert!(root.read_with(&cx, |r, _| !r.dialog_drag));
    assert!(
        selection(&root, &cx).1 > 0,
        "the click took effect: {:?}",
        selection(&root, &cx)
    );
}

// gui-i1: diff tabs. The group shows a `GroupContent::Diff` laid out from jed's `diff_rows`
// (runs of styled cells in the editor font); its buttons and rows take the pointer through the
// `DiffHit` stored in the frame.

/// A window over `open_repo` with the file's unstaged diff open and settled.
fn open_diff(cx: &mut TestAppContext) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let (root, mut cx, dir) = open_repo(cx);
    run(&root, &mut cx, Command::FocusScm);
    until(&root, &mut cx, |a| {
        !a.git.running() && a.git.status.as_ref().is_some_and(|s| s.entries.len() == 2)
    });
    run(&root, &mut cx, Command::OpenChange);
    assert!(
        root.read_with(&cx, |r, _| r.app.group().active_diff().is_some()),
        "Open Changes opens the diff tab"
    );
    until(&root, &mut cx, |a| {
        a.group().active_diff().is_some_and(|d| d.doc.is_some())
    });
    cx.run_until_parked();
    (root, cx, dir)
}

fn diff_hit(root: &Entity<Root>, cx: &VisualTestContext) -> (jed::gui::CellRect, jed::gui::DiffHit) {
    let f = layout(root, cx);
    let g = &f.groups[0];
    assert_eq!(g.content, jed::gui::GroupContent::Diff);
    let hit = layouts(root, cx)
        .get(g.id)
        .and_then(|h| h.diff.clone())
        .expect("the frame holds the diff's hit data");
    (g.editor, hit)
}

/// A diff tab is painted (its hit data comes from the laid out rows) and a click in its rows puts
/// the caret there.
#[gpui::test]
fn gui_i_a_diff_tab_is_laid_out_and_a_click_moves_the_caret(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_diff(cx);
    let (_editor, hit) = diff_hit(&root, &cx);
    assert!(hit.rows.height > 0 && hit.open_file.is_some());
    assert!(!hit.buttons.is_empty(), "a Stage button for the change");
    // Right side, the second column of the changed row `two`.
    let at = editor_cell(&root, &cx, hit.text_x[1] + 1, hit.rows.y);
    click_at(&mut cx, at);
    let caret = root.read_with(&cx, |r, _| r.app.group().active_diff().unwrap().caret);
    assert_eq!((caret.right, caret.head), (true, (0, 1)));
}

/// A press on the Stage button stages the change: the unstaged diff has none left.
#[gpui::test]
fn gui_i_the_stage_button_stages_the_change(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_diff(cx);
    let (_editor, hit) = diff_hit(&root, &cx);
    let (rect, _) = hit.buttons[0];
    let at = editor_cell(&root, &cx, rect.x + 1, rect.y);
    click_at(&mut cx, at);
    until(&root, &mut cx, |a| {
        a.group()
            .active_diff()
            .is_some_and(|d| d.doc.as_ref().is_some_and(|d| d.hunks.is_empty()))
    });
}

// gui-i2: review threads, the find widget and popups over a diff tab.

/// A window over `open_repo` with a forge-free review's diff of `a.txt` open: one thread block
/// under the first right line.
fn open_review_diff(cx: &mut TestAppContext) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let (root, mut cx, dir) = open_repo(cx);
    run(&root, &mut cx, Command::FocusScm);
    until(&root, &mut cx, |a| {
        !a.git.running() && a.git.status.as_ref().is_some_and(|s| s.entries.len() == 2)
    });
    let out = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let base = String::from_utf8(out.stdout).unwrap();
    root.update_in(&mut cx, |r, _, cx| {
        r.app.demo_review_diff(base.trim());
        r.turn(cx);
    });
    until(&root, &mut cx, |a| {
        a.group()
            .active_diff()
            .is_some_and(|d| d.doc.is_some() && !d.threads.blocks().list().is_empty())
    });
    cx.run_until_parked();
    (root, cx, dir)
}

/// A thread's toggle and Reply button take presses through the frame's `DiffHit`; text typed
/// through the input handler reaches the comment box that opens.
#[gpui::test]
fn gui_i_a_thread_block_takes_its_toggle_and_reply_button_and_typed_text(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_review_diff(cx);
    let (_editor, hit) = diff_hit(&root, &cx);
    assert_eq!(hit.blocks.len(), 1);
    let height = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| {
            r.app.group().active_diff().unwrap().threads.blocks().list()[0].height
        })
    };
    let open = height(&root, &cx);
    // Fold it by the toggle, then open it again.
    let t = hit.blocks[0].toggle.expect("the header is in view");
    {
        let at = editor_cell(&root, &cx, t.x + 1, t.y);
        click_at(&mut cx, at);
    }
    assert!(height(&root, &cx) < open, "folded");
    let (_, hit) = diff_hit(&root, &cx);
    let t = hit.blocks[0].toggle.unwrap();
    {
        let at = editor_cell(&root, &cx, t.x + 1, t.y);
        click_at(&mut cx, at);
    }
    assert_eq!(height(&root, &cx), open);
    // The buttons row is the one above the block's footer: `[Reply]` starts at its third cell.
    let (_, hit) = diff_hit(&root, &cx);
    let b = &hit.blocks[0];
    let y = b.rect.y + b.rect.height - 2;
    {
        let at = editor_cell(&root, &cx, b.rect.x + 3, y);
        click_at(&mut cx, at);
    }
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.test_composer_text()).as_deref(),
        Some("")
    );
    cx.simulate_input("why");
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.test_composer_text()).as_deref(),
        Some("why")
    );
}

/// The find widget shows over a diff tab (covering its top rows) and takes typed text.
#[gpui::test]
fn gui_i_the_find_widget_shows_over_a_diff_tab(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_diff(cx);
    let before = layout(&root, &cx).groups[0].editor;
    run(&root, &mut cx, Command::OpenFind);
    cx.simulate_input("two");
    cx.run_until_parked();
    let f = layout(&root, &cx);
    let v = root.read_with(&cx, |r, _| r.app.find_view().expect("the widget is open over the diff"));
    assert_eq!(f.groups[0].editor, before, "the diff keeps its rows");
    assert!(v.replace_text.is_none(), "a diff has no replace row");
    assert_eq!(root.read_with(&cx, |r, _| r.app.find.query.text.clone()), "two");
}

/// A hover over a review diff is laid out at its anchor's row, in the right side's text column.
#[gpui::test]
fn gui_i_a_hover_over_a_review_diff_sits_at_its_anchors_row_and_text_column(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_review_diff(cx);
    root.update(&mut cx, |r, cx| {
        r.app.demo_hover(3);
        r.turn(cx);
    });
    cx.run_until_parked();
    let (_editor, hit) = diff_hit(&root, &cx);
    let v = layout(&root, &cx)
        .popups
        .hover
        .clone()
        .expect("the hover is laid out over the diff");
    // The anchor is the thread's line: the row right above the thread block, in the right side's
    // text column (editor-local cells, as the core mapped the model position).
    assert_eq!(v.cell.0, hit.text_x[1], "at the right side's text column");
    assert!(v.cell.1 >= hit.rows.y, "inside the diff's rows");
    assert_eq!(v.at, jed::gui::pos::ByteIdx(0));
}

/// Inline blame in a review diff: the caret's line shows its hash, whose cells the frame holds
/// (so a press on it can open the commit).
#[gpui::test]
fn gui_i_a_review_diffs_blame_hash_is_stored_in_the_frame(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    // The work tree's change is committed, so the right side's line has a commit to blame.
    let (root, mut cx, dir) = open_repo(cx);
    git(dir.path(), &["commit", "-q", "-am", "second"]);
    run(&root, &mut cx, Command::FocusScm);
    until(&root, &mut cx, |a| {
        !a.git.running() && a.git.status.as_ref().is_some_and(|s| s.entries.len() == 1)
    });
    let out = std::process::Command::new("git")
        .args(["rev-parse", "HEAD~1"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let base = String::from_utf8(out.stdout).unwrap();
    root.update_in(&mut cx, |r, _, cx| {
        r.app.demo_review_diff(base.trim());
        r.turn(cx);
    });
    until(&root, &mut cx, |a| {
        a.group().active_diff().is_some_and(|d| d.doc.is_some())
    });
    cx.run_until_parked();
    run(&root, &mut cx, Command::ToggleBlame);
    until(&root, &mut cx, |a| {
        a.buffers
            .iter()
            .find(|(_, b)| b.has_file())
            .is_some_and(|(_, b)| !b.blame.running() && !b.blame.walking() && b.blame.settled() > 0)
    });
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    let f = layout(&root, &cx);
    let (rect, id) = layouts(&root, &cx)
        .get(f.groups[0].id)
        .and_then(|h| h.blame_hash.clone())
        .expect("the hash's cells are in the frame");
    assert!(!id.is_empty() && rect.width > 0);
}

// gui-i3: hex tabs. The group shows a `GroupContent::Hex` laid out from jed's `hex_rows`
// (runs of styled cells in the editor font); its bytes and the inspector take the pointer through
// the rect and `HexHit` stored in the frame.

/// A window with a long text file reopened as hex and settled.
fn open_hex(cx: &mut TestAppContext) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let text = (0..200).map(|i| format!("line number {i}\n")).collect::<String>();
    let (root, mut cx, dir) = open(cx, &text);
    run(&root, &mut cx, Command::ReopenAsHex);
    until(&root, &mut cx, |a| a.active_hex().is_some());
    cx.run_until_parked();
    (root, cx, dir)
}

fn hex_hit(
    root: &Entity<Root>,
    cx: &VisualTestContext,
) -> (jed::gui::CellRect, jed::gui::CellRect, Option<jed::gui::HexHit>) {
    let f = layout(root, cx);
    let g = &f.groups[0];
    assert_eq!(g.content, jed::gui::GroupContent::Hex);
    let (text, hit) = layouts(root, cx)
        .get(g.id)
        .and_then(|h| h.hex.clone())
        .expect("the frame holds the hex tab's rects");
    (g.editor, text, hit)
}

/// A hex tab is laid out (its rect comes from the rows); a click on a byte moves the cursor, a
/// drag selects, the wheel scrolls and the inspector's header press flips the byte order.
#[gpui::test]
fn gui_i_a_hex_tab_takes_clicks_drags_the_wheel_and_the_inspector_toggle(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_hex(cx);
    if !root.read_with(&cx, |r, _| r.app.hex_inspector) {
        run(&root, &mut cx, Command::HexToggleInspector);
    }
    let (_editor, text, hit) = hex_hit(&root, &cx);
    assert!(text.height > 0);
    let layout_ = root.read_with(&cx, |r, _| r.app.active_hex().unwrap().layout);
    let n = layout_.bytes_per_row();
    // The hex cell of byte 3 on row 1.
    let cell = |cx: &VisualTestContext, col: usize, row: u16| editor_cell(&root, cx, text.x + col as u16, text.y + row);
    let at = cell(&cx, layout_.hex_col(3), 1);
    click_at(&mut cx, at);
    assert_eq!(root.read_with(&cx, |r, _| r.app.active_hex().unwrap().cursor), n + 3);
    // A drag to the ascii cell of byte 1 on row 2 selects up to it.
    let from = cell(&cx, layout_.hex_col(3), 1);
    let to = cell(&cx, layout_.ascii_col(1), 2);
    press(&mut cx, from, 1);
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, to);
    cx.run_until_parked();
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.active_hex().unwrap().selection()),
        Some(n + 3..2 * n + 2)
    );
    // The wheel scrolls the rows.
    let top = root.read_with(&cx, |r, _| r.app.active_hex().unwrap().top);
    let at = cell(&cx, layout_.hex_col(0), 3);
    wheel_at(&mut cx, at, true);
    assert!(root.read_with(&cx, |r, _| r.app.active_hex().unwrap().top) > top);
    // The inspector's header: a press flips the byte order.
    let toggle = hit.expect("the inspector is drawn").toggle;
    let before = root.read_with(&cx, |r, _| r.app.hex_order());
    let at = editor_cell(&root, &cx, toggle.x + 1, toggle.y);
    click_at(&mut cx, at);
    assert_ne!(root.read_with(&cx, |r, _| r.app.hex_order()), before);
}

/// Hex tabs are read-only: text typed through the input method (the GUI's typing path) leaves
/// the bytes and the cursor alone.
#[gpui::test]
fn gui_i_typing_into_a_hex_tab_changes_nothing(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_hex(cx);
    let state = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| {
            let h = r.app.active_hex().unwrap();
            (h.len(), h.cursor, h.doc.window(0..16).get(0))
        })
    };
    let before = state(&root, &cx);
    type_in(&root, &mut cx, "41ab");
    assert_eq!(state(&root, &cx), before);
    assert!(root.read_with(&cx, |r, _| r.app.active_hex().is_some()));
}

/// The find widget over a hex tab: it is laid out, takes typed text, and the hex search counts.
#[gpui::test]
fn gui_i_the_find_widget_shows_over_a_hex_tab_and_takes_typed_text(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_hex(cx);
    run(&root, &mut cx, Command::OpenFind);
    cx.simulate_input("line");
    cx.run_until_parked();
    // The hex search counts the matches off-thread (the file has 200 lines).
    until(&root, &mut cx, |a| a.find.hex.count_label(None) == "? of 200");
    let f = layout(&root, &cx);
    assert!(
        root.read_with(&cx, |r, _| r.app.find_view().is_some()),
        "the widget is open over the hex tab"
    );
    assert_eq!(f.groups[0].content, jed::gui::GroupContent::Hex);
    assert_eq!(root.read_with(&cx, |r, _| r.app.find.query.text.clone()), "line");
    assert!(root.read_with(&cx, |r, _| r.app.active_hex().is_some()));
}

// gui-i4: Markdown preview tabs. The group shows a `GroupContent::Markdown`: jed's block model
// typeset with gpui text (`markdown::layout`), proportional body text, scaled headings, a table
// grid, the wheel and a pointer selection that Copy turns into the rendered text.

use gpui::px;

const MD: &str = "# One\n\n## Two\n\n### Three\n\n#### Four\n\n##### Five\n\n###### Six\n\n\
Some *emphasis* and `code` text with a [link](http://example.com/) in it.\n\n\
```rust\nfn main() {}\n```\n\n\
| Left | Right |\n|:-----|------:|\n| a | 1 |\n| bb | 22 |\n\n\
- [x] done\n- [ ] todo\n\n> quoted\n";

/// A window with README.md (`text`) open and its preview to the side, drawn.
fn open_md(cx: &mut TestAppContext, text: &str) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("README.md");
    std::fs::write(&file, text).unwrap();
    let (root, mut cx) = open_dir(cx, dir.path(), &file);
    run(&root, &mut cx, Command::OpenMarkdownPreview);
    cx.run_until_parked();
    (root, cx, dir)
}

/// The group showing the preview and its typeset document.
fn md_group(
    root: &Entity<Root>,
    cx: &VisualTestContext,
) -> (
    jed::gui::GroupId,
    jed::gui::CellRect,
    std::rc::Rc<crate::markdown::MdLayout>,
) {
    let f = layout(root, cx);
    let g = f
        .groups
        .iter()
        .find(|g| g.content == jed::gui::GroupContent::Markdown)
        .expect("a group shows the preview");
    let lay = root.read_with(cx, |r, _| r.md.get(&g.id).cloned()).expect("typeset");
    (g.id, g.editor, lay)
}

/// The window point of document point (`x`, `y`) of group `g`'s preview at scroll 0.
fn md_point(root: &Entity<Root>, cx: &VisualTestContext, x: Pixels, y: Pixels) -> Point<Pixels> {
    let origin = root.read_with(cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace has painted");
        f.area
            .groups
            .iter()
            .find(|g| g.content == jed::gui::GroupContent::Markdown)
            .expect("a Markdown preview")
            .rect
            .origin
    });
    origin + point(x, y)
}

#[gpui::test]
fn gui_i_markdown_headings_shrink_body_is_proportional_and_code_is_monospace(cx: &mut TestAppContext) {
    use crate::markdown::BoxKind;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, cx, _dir) = open_md(cx, MD);
    let (_, _, lay) = md_group(&root, &cx);
    let size_of = |n: u8| {
        lay.boxes
            .iter()
            .find(|b| b.kind == BoxKind::Heading(n))
            .unwrap_or_else(|| panic!("H{n}"))
            .font_size
    };
    let sizes: Vec<Pixels> = (1..=4).map(size_of).collect();
    assert!(sizes.windows(2).all(|w| w[0] > w[1]), "H1 > H2 > H3 > H4: {sizes:?}");
    assert_eq!(size_of(5), size_of(6));
    assert!(size_of(4) > size_of(5));
    let body = lay.boxes.iter().find(|b| b.kind == BoxKind::Body).unwrap();
    let code = lay.boxes.iter().find(|b| b.kind == BoxKind::Code).unwrap();
    let mono = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().metrics.font.family.clone());
    assert_ne!(body.font.family, mono, "body text is not the editor's monospace font");
    assert_eq!(code.font.family, mono, "code blocks are");
    assert_eq!(
        body.font.family,
        lay.boxes
            .iter()
            .find(|b| matches!(b.kind, BoxKind::Heading(_)))
            .unwrap()
            .font
            .family
    );
}

#[gpui::test]
fn gui_i_markdown_table_columns_align_across_rows(cx: &mut TestAppContext) {
    use crate::markdown::BoxKind;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, cx, _dir) = open_md(cx, MD);
    let (g, _, lay) = md_group(&root, &cx);
    // The layout's selectable boxes are the model's leaves, in order: offsets line up.
    let plain = root.read_with(&cx, |r, _| {
        r.app
            .groups
            .get(g)
            .unwrap()
            .active_markdown()
            .unwrap()
            .blocks
            .plain_text()
    });
    assert_eq!(crate::markdown::plain_of(&lay), plain);
    let cell = |row: usize, col: usize| {
        lay.boxes
            .iter()
            .find(|b| matches!(b.kind, BoxKind::Cell { row: r, col: c, .. } if r == row && c == col))
            .unwrap()
    };
    // The left column starts at one x in every row; the right column ends at one x.
    assert_eq!(cell(0, 0).origin.x, cell(1, 0).origin.x);
    assert_eq!(cell(1, 0).origin.x, cell(2, 0).origin.x);
    assert_eq!(cell(1, 1).right_edge(), cell(2, 1).right_edge());
    // Rows go down, columns across.
    assert!(cell(1, 0).origin.y > cell(0, 0).origin.y);
    assert!(cell(0, 1).origin.x > cell(0, 0).origin.x);
}

#[gpui::test]
fn gui_i_markdown_wheel_scrolls_the_typeset_document(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let long = format!(
        "{MD}\n{}",
        (0..60).map(|i| format!("paragraph {i}\n\n")).collect::<String>()
    );
    let (root, mut cx, _dir) = open_md(cx, &long);
    let (g, _editor, lay) = md_group(&root, &cx);
    assert!(lay.height > px(800.), "the document is taller than the window");
    let scroll =
        |root: &Entity<Root>, cx: &VisualTestContext| root.read_with(cx, |r, _| r.app.markdown_scroll(g).unwrap());
    assert_eq!(scroll(&root, &cx), 0.);
    let at = editor_cell(&root, &cx, 2, 2);
    wheel_at(&mut cx, at, true);
    let down = scroll(&root, &cx);
    assert!(down > 0., "the wheel scrolled down: {down}");
    wheel_at(&mut cx, at, false);
    assert!(scroll(&root, &cx) < down);
}

#[gpui::test]
fn gui_i_markdown_drag_selects_rendered_text_and_copy_yields_it(cx: &mut TestAppContext) {
    use crate::markdown::BoxKind;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_md(cx, MD);
    let (g, _editor, lay) = md_group(&root, &cx);
    let first = lay.boxes.iter().find(|b| b.kind == BoxKind::Heading(1)).unwrap();
    let second = lay.boxes.iter().find(|b| b.kind == BoxKind::Heading(2)).unwrap();
    // From inside "One" to inside "Two".
    let from = md_point(&root, &cx, first.origin.x + px(1.), first.origin.y + px(2.));
    let to = md_point(&root, &cx, second.right_edge() + px(40.), second.origin.y + px(2.));
    press(&mut cx, from, 1);
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, to);
    cx.run_until_parked();
    let sel = root.read_with(&cx, |r, _| r.app.groups.get(g).unwrap().active_markdown().unwrap().rich);
    assert!(sel.is_some(), "the drag selected");
    assert!(lay.selection_quads(sel.unwrap()).len() >= 2, "a quad per selected line");
    root.update_in(&mut cx, |r, _, cx| {
        r.app.run_command(Command::Copy);
        r.turn(cx);
    });
    let copied = root.update(&mut cx, |r, _| r.app.clipboard.read());
    assert_eq!(
        copied.as_deref().ok(),
        Some("One\nTwo"),
        "the rendered text, not the source's `# `"
    );
}

#[gpui::test]
fn gui_i_markdown_select_all_copies_the_whole_rendered_text(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_md(cx, MD);
    let (g, ..) = md_group(&root, &cx);
    root.update_in(&mut cx, |r, _, cx| {
        r.app.markdown_press(g, None, false);
        r.app.run_command(Command::SelectAll);
        r.app.run_command(Command::Copy);
        r.turn(cx);
    });
    let copied = root.update(&mut cx, |r, _| r.app.clipboard.read()).unwrap();
    assert!(copied.starts_with("One\nTwo\nThree\n"), "{copied:?}");
    assert!(
        copied.contains("fn main() {}") && copied.contains("quoted"),
        "{copied:?}"
    );
    assert!(!copied.contains("# "), "rendered text, not source");
}

#[gpui::test]
fn gui_i_markdown_scroll_follows_the_source_by_block(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let long = format!(
        "{MD}\n{}",
        (0..60).map(|i| format!("paragraph {i}\n\n")).collect::<String>()
    );
    let (root, mut cx, _dir) = open_md(cx, &long);
    let (g, editor, lay) = md_group(&root, &cx);
    let editor_h =
        px(f32::from(editor.height)
            * root.read_with(&cx, |r, _| f32::from(r.frame.as_ref().unwrap().metrics.line_height)));
    // A block well down the document, and the source line that block starts at.
    let (line, _) = lay.tops[lay.tops.len() / 2];
    let want = lay.y_of_line(line).clamp(px(0.), lay.max_scroll_y(editor_h));
    assert!(want > px(0.));
    root.update_in(&mut cx, |r, _, cx| {
        // The source's scroll is the one the tab is told (`follow`); the sync is kept off it.
        let m = r.app.groups.get_mut(g).unwrap().active_markdown_mut().unwrap();
        m.follow(line, 200);
        m.src_top = 0;
        m.following = false;
        r.app.request_redraw();
        r.turn(cx);
    });
    cx.run_until_parked();
    let got = root.read_with(&cx, |r, _| r.app.markdown_scroll(g).unwrap());
    assert_eq!(
        got,
        f32::from(want),
        "scrolled to the top of the block holding source line {line}"
    );
}

/// Draws the window again.
fn redraw(root: &Entity<Root>, cx: &mut VisualTestContext) {
    root.update_in(cx, |r, _, cx| {
        r.app.request_redraw();
        r.turn(cx);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn gui_i_markdown_layout_is_cached_until_something_it_reads_changes(cx: &mut TestAppContext) {
    use jed::gui::jtui::style::{Rgb, Style as Neutral};
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_md(cx, MD);
    let layouts = || crate::markdown::LAYOUTS.with(|n| n.get());
    let before = layouts();
    redraw(&root, &mut cx);
    redraw(&root, &mut cx);
    assert_eq!(layouts(), before, "two more draws shaped nothing");
    // A colour the layout bakes in (the link's) lays it out again; the page's own do not.
    root.update(&mut cx, |r, _| {
        let theme = std::mem::replace(&mut r.app.theme, jed::gui::Theme::dark_plus(true));
        r.app.theme = theme.with("markdown.link", Neutral::new().fg(Rgb::hex(0x123456)));
    });
    redraw(&root, &mut cx);
    assert_eq!(layouts(), before + 1, "a new link colour laid the document out once");
    redraw(&root, &mut cx);
    assert_eq!(layouts(), before + 1);
}

#[gpui::test]
fn gui_i_markdown_layouts_of_groups_not_showing_a_preview_are_dropped(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_md(cx, MD);
    let (g, ..) = md_group(&root, &cx);
    root.update(&mut cx, |r, _| {
        r.md_x.insert(g, px(5.));
    });
    // The preview tab closes (it is the active tab of its group).
    root.update(&mut cx, |r, _| r.app.markdown_press(g, None, false));
    run(&root, &mut cx, Command::CloseTab);
    redraw(&root, &mut cx);
    root.read_with(&cx, |r, _| {
        assert!(r.md.is_empty() && r.md_x.is_empty(), "{} {}", r.md.len(), r.md_x.len());
    });
}

// gui-i5: the changed-on-disk banner, and diff and text groups side by side.

/// A window on `a.txt` with `mine ` typed and the file changed on disk: the banner shows.
fn open_conflict(cx: &mut TestAppContext) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let (root, mut cx, dir) = open_repo(cx);
    cx.simulate_input("mine ");
    std::fs::write(dir.path().join("a.txt"), "theirs\n").unwrap();
    root.update(&mut cx, |r, _| r.app.check_files_now());
    until(&root, &mut cx, |a| a.active_buffer().unwrap().disk_conflict.is_some());
    cx.run_until_parked();
    (root, cx, dir)
}

fn banner_button(root: &Entity<Root>, cx: &VisualTestContext, action: jed::gui::BannerAction) -> Point<Pixels> {
    // The banner is painted (and hit-tested) from the content's exact origin, not the coarse
    // window-cell grid.
    root.read_with(cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace has painted");
        let g = f
            .area
            .groups
            .iter()
            .find(|g| g.banner_view.is_some())
            .expect("the banner's group");
        let b = g.banner_view.as_ref().expect("the banner is in the frame");
        let r = b.hit.actions.iter().find(|(_, a)| *a == action).unwrap().0;
        g.rect.origin
            + point(
                f.metrics.advance * (f32::from(r.x) + 0.5),
                f.metrics.line_height * (f32::from(r.y) + 0.5),
            )
    })
}

/// The banner takes the editor's first row; Keep Mine clears it and keeps the edits.
#[gpui::test]
fn gui_i_banner_shows_over_a_conflicted_text_tab_and_keep_mine_resolves_it(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_conflict(cx);
    let (row, banner_px, editor_px, line) = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace has painted");
        let g = f
            .area
            .groups
            .iter()
            .find(|g| g.banner_view.is_some())
            .expect("the banner's group");
        let b = g.banner_view.as_ref().expect("the banner is in the frame");
        (b.hit.row.y, g.rect.origin.y, g.editor_origin.y, f.metrics.line_height)
    });
    assert_eq!(row, 0, "the banner is the content's first row");
    assert_eq!(editor_px, banner_px + line, "the text starts under it");
    let f = layout(&root, &cx);
    let b = f.groups[0].banner.as_ref().unwrap();
    assert_eq!(b.hit.actions.len(), 3);
    let at = banner_button(&root, &cx, jed::gui::BannerAction::KeepMine);
    click_at(&mut cx, at);
    root.read_with(&cx, |r, _| {
        let buf = r.app.active_buffer().unwrap();
        assert!(buf.disk_conflict.is_none() && buf.is_dirty());
    });
    assert!(layout(&root, &cx).groups[0].banner.is_none());
}

/// Reload takes the file's text; Show Diff opens the on-disk diff.
#[gpui::test]
fn gui_i_banner_reload_and_show_diff_buttons_run_their_commands(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_conflict(cx);
    let at = banner_button(&root, &cx, jed::gui::BannerAction::ShowDiff);
    click_at(&mut cx, at);
    assert!(root.read_with(&cx, |r, _| r.app.group().active_diff().is_some()));
    cx.run_until_parked();
    assert!(
        layout(&root, &cx).groups[0].banner.is_some(),
        "the diff tab of the file shows it too"
    );
    run(&root, &mut cx, Command::CloseTab);
    let at = banner_button(&root, &cx, jed::gui::BannerAction::Reload);
    click_at(&mut cx, at);
    until(&root, &mut cx, |a| a.active_buffer().unwrap().rope == "theirs\n");
    assert!(layout(&root, &cx).groups[0].banner.is_none());
}

/// A diff group beside a text group: both are laid out and only the focused one has the caret.
#[gpui::test]
fn gui_i_a_diff_group_and_a_text_group_side_by_side(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_diff(cx);
    run(&root, &mut cx, Command::SplitRight);
    // The new group is focused and shows the diff too: its "open file" link makes it text.
    let f = layout(&root, &cx);
    let open = layouts(&root, &cx)
        .get(f.groups[1].id)
        .and_then(|h| h.diff.as_ref())
        .unwrap()
        .open_file
        .unwrap();
    let at = editor_cell(&root, &cx, open.x + 1, open.y);
    click_at(&mut cx, at);
    let l = layout(&root, &cx);
    let kinds: Vec<_> = l.groups.iter().map(|g| g.content).collect();
    assert_eq!(
        kinds,
        vec![jed::gui::GroupContent::Diff, jed::gui::GroupContent::Text],
        "{kinds:?}"
    );
    root.read_with(&cx, |r, _| {
        let frame = r.frame.as_ref().unwrap();
        assert!(frame.area.groups.iter().filter(|g| g.model.active_group).count() == 1);
        assert_eq!(frame.cursor.is_some(), r.app.active_buffer().is_some());
    });
}

/// A narrow window lays a diff out inline (one text column), and the Revert button puts the
/// index's text back into the file's buffer.
#[gpui::test]
fn gui_i_a_narrow_diff_is_inline_and_the_revert_button_reverts_the_change(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_diff(cx);
    cx.simulate_resize(gpui::size(gpui::px(1000.), gpui::px(500.)));
    cx.run_until_parked();
    let (editor, hit) = diff_hit(&root, &cx);
    assert!(editor.width < 90, "narrow: {editor:?}");
    assert_eq!(hit.divider, None);
    assert_eq!(hit.text_x[0], hit.text_x[1], "one text column");
    let (rect, _) = hit.reverts[0];
    assert!(rect.x < hit.buttons[0].0.x, "Revert sits left of Stage");
    let at = editor_cell(&root, &cx, rect.x + 1, rect.y);
    click_at(&mut cx, at);
    until(&root, &mut cx, |a| a.buffers.iter().any(|(_, b)| b.rope == "one\n"));
}

/// A prompt (or an open context menu) takes the mouse: over a preview a press doesn't select or
/// focus and the wheel doesn't scroll; a press closes a menu as for other tabs.
#[gpui::test]
fn gui_i_markdown_obeys_prompts_and_context_menus(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let long = format!(
        "{MD}\n{}",
        (0..60).map(|i| format!("paragraph {i}\n\n")).collect::<String>()
    );
    let (root, mut cx, _dir) = open_md(cx, &long);
    let (g, _editor, _) = md_group(&root, &cx);
    let source = root.read_with(&cx, |r, _| r.app.groups.active);
    assert_ne!(source, g);
    let state = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| {
            let m = r.app.groups.get(g).unwrap().active_markdown().unwrap();
            (m.rich, m.scroll_px, r.app.groups.active)
        })
    };
    let before = state(&root, &cx);
    let over = md_point(&root, &cx, px(20.), px(20.));
    // A prompt is open.
    run(&root, &mut cx, Command::SaveAs);
    assert!(root.read_with(&cx, |r, _| r.app.prompt.is_some()));
    click_at(&mut cx, over);
    wheel_at(&mut cx, over, true);
    assert_eq!(
        state(&root, &cx),
        before,
        "the prompt swallowed the press and the wheel"
    );
    root.update(&mut cx, |r, _| r.app.prompt = None);
    // A context menu is open (right-click on the source's tab).
    let frame = layout(&root, &cx);
    let src = frame.groups.iter().find(|f| f.id == source).unwrap();
    let at = workspace_cell(&root, &cx, src.tabs[0].x0 + 1, src.bar.y);
    pointer(&root, &mut cx, Pointer::Right, at);
    cx.run_until_parked();
    assert!(
        root.read_with(&cx, |r, _| r.app.context_menu.is_some()),
        "the menu opened"
    );
    click_at(&mut cx, over);
    assert!(
        root.read_with(&cx, |r, _| r.app.context_menu.is_none()),
        "a press over the preview closes the menu"
    );
    assert_eq!(state(&root, &cx).0, before.0, "and starts no selection");
}

// gui-j1: a shell tab in an editor group paints its screen as a grid of cells.

/// A window over a scratch app with a shell tab open in the editor group (its run settled).
fn open_shell(cx: &mut TestAppContext) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let (root, mut cx, dir) = open(cx, "hello");
    root.update_in(&mut cx, |r, _, cx| {
        // A deterministic program (not `$SHELL`): the test only needs the run to start.
        r.app.tasks.shell = jed::gui::fake_shell();
        r.app.demo_shell();
        r.turn(cx);
    });
    cx.run_until_parked();
    until(&root, &mut cx, |a| {
        a.group().active_shell().is_some_and(|s| s.run.status().is_running())
    });
    (root, cx, dir)
}

/// The group's content is `Shell`, its hit is the screen's full editor area, and `group_shell`
/// gives one row of runs per editor row (the grid `paint_cells` draws).
#[gpui::test]
fn gui_j_a_shell_tab_paints_its_screen_as_a_grid(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_shell(cx);
    let l = layout(&root, &cx);
    assert_eq!(l.groups[0].content, jed::gui::GroupContent::Shell);
    let g = l.groups[0].clone();
    let screen = layouts(&root, &cx)
        .get(g.id)
        .and_then(|h| h.shell)
        .expect("the frame holds the shell's screen");
    assert_eq!(screen.height, g.editor.height, "the screen fills the editor");
    // The rows themselves stay with the element; the model still gives one row per editor row.
    let rows = root.update(&mut cx, |r, _| {
        let l = r
            .app
            .group_shell(g.id, g.editor.width, g.editor.height)
            .expect("a shell tab's rows");
        l.shell_rows().expect("a shell tab's rows").rows.len()
    });
    assert_eq!(rows, usize::from(g.editor.height), "one row of runs per editor row");
}

/// The bottom panel paints when shown: the Problems tab and note, then a task run's tab, terminal
/// and info line (its geometry is stored on the `Root` for the mouse).
#[gpui::test]
fn gui_j_b_the_bottom_panel_paints_problems_and_a_task(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello");
    run(&root, &mut cx, Command::ToggleProblems);
    let state = root.read_with(&cx, |r, _| r.panel.clone()).expect("the panel painted");
    let strip: String = state.view.rows[1].iter().map(|r| r.text.as_str()).collect();
    assert!(strip.contains("PROBLEMS"), "{strip:?}");
    assert_eq!(state.view.tabs[0].1, jed::gui::PanelTab::Problems);

    let id = root.update_in(&mut cx, |r, _, cx| {
        r.app.tasks.shell = jed::gui::fake_shell();
        let id = r.app.demo_task();
        r.turn(cx);
        id
    });
    until(&root, &mut cx, |a| {
        a.tasks.get(id).is_some_and(|r| !r.status().is_running())
    });
    let state = root.read_with(&cx, |r, _| r.panel.clone()).expect("the panel painted");
    assert_eq!(state.view.tabs.last().unwrap().1, jed::gui::PanelTab::Task(id));
    assert!(state.view.term.is_some(), "the task terminal");
    let info = state.view.info.expect("the info line").0;
    assert!(info.contains("printf"), "{info:?}");
}

/// The cheat sheet and Keyboard Shortcuts overlays sit over the editor, above the bottom panel.
#[gpui::test]
fn gui_j_c_the_overlays_stay_over_the_editor_not_the_panel(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    run(&root, &mut cx, Command::ToggleProblems);
    let editor_px = editor_area(&root, &cx);
    let panel = root.read_with(&cx, |r, _| r.panel.clone()).expect("the panel painted");
    assert!(panel.view.area.height > 0, "the panel has rows");
    assert_eq!(editor_px.origin.y, gpui::px(0.));
    assert_eq!(
        editor_px.origin.y + editor_px.size.height,
        panel.origin.y,
        "the editor ends where the panel starts"
    );

    // The cheat sheet, once open, is laid out inside the editor area (above the panel): its
    // rendered box and its track lie inside the editor's pixels.
    run(&root, &mut cx, Command::CheatSheet);
    let cheat = cheat_view(&root, &mut cx);
    assert!(!cheat.columns.is_empty(), "the sheet has content");
    let bounds = piece_bounds(&root, &cx, crate::overlay::Piece::Cheat);
    let track = root.read_with(&cx, |r, _| r.overlay_bar).expect("the sheet's track");
    let (top, bottom) = (editor_px.origin.y, editor_px.origin.y + editor_px.size.height);
    assert!(
        bounds.origin.y >= top && bounds.origin.y + bounds.size.height <= bottom,
        "the box is inside the editor, above the panel: {bounds:?} in {editor_px:?}"
    );
    assert!(
        bounds.origin.x >= editor_px.origin.x
            && bounds.origin.x + bounds.size.width <= editor_px.origin.x + editor_px.size.width,
        "the box is inside the editor's columns"
    );
    assert!(
        track.top >= top && track.top + gpui::px(f32::from(track.len)) <= bottom,
        "the track lies over the sheet's rows, above the panel"
    );
}

// gui-j3: the terminal area. A shell in it paints its screen below the bottom panel.

/// A window over a scratch app with a shell open in the terminal area (its run settled).
fn open_terminal(cx: &mut TestAppContext) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let (root, mut cx, dir) = open(cx, "hello");
    root.update_in(&mut cx, |r, _, cx| {
        r.app.tasks.shell = jed::gui::fake_shell();
        r.app.run_command(Command::NewShell);
        r.turn(cx);
    });
    cx.run_until_parked();
    until(&root, &mut cx, |a| {
        a.terminals
            .active_group()
            .active_shell()
            .is_some_and(|s| s.run.status().is_running())
    });
    (root, cx, dir)
}

/// The terminal area paints below the panel: its group's content is `Shell`, its grid has one row
/// of runs per editor row (below the border row), and the app's screen matches the window's cells.
#[gpui::test]
fn gui_j_d_a_shell_in_the_terminal_area_paints_its_screen(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, cx, _dir) = open_terminal(cx);
    let state = root
        .read_with(&cx, |r, _| r.terminal.clone())
        .expect("the terminal area painted");
    assert_eq!(state.view.groups.len(), 1);
    let g = &state.view.groups[0];
    assert_eq!(g.content, jed::gui::GroupContent::Shell);
    assert!(g.editor.y >= 1, "the groups sit below the border row");
    assert!(
        root.read_with(&cx, |r, _| g.id == r.app.terminals.active),
        "the group is the terminal area's active group"
    );
    let term = g.shell.as_ref().expect("the frame holds the shell's rows");
    assert_eq!(
        term.rows.len(),
        usize::from(g.editor.height),
        "one row of runs per editor row"
    );
    assert!(
        root.read_with(&cx, |r, _| r.app.ui.terminal_visible),
        "the area is shown"
    );
}

// gui-j4: the done-when gaps — a shell in both areas at once, and the panel over a diff.

/// A window with a shell in an editor group and one in the terminal area: both paint their grids
/// in one frame.
#[gpui::test]
fn gui_j_e_a_shell_in_both_areas_paints_in_one_window(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello");
    root.update_in(&mut cx, |r, _, cx| {
        r.app.tasks.shell = jed::gui::fake_shell();
        r.app.demo_shell();
        r.app.run_command(Command::NewShell);
        r.turn(cx);
    });
    cx.run_until_parked();
    until(&root, &mut cx, |a| {
        a.group().active_shell().is_some_and(|s| s.run.status().is_running())
            && a.terminals
                .active_group()
                .active_shell()
                .is_some_and(|s| s.run.status().is_running())
    });
    // The editor group's shell paints in the workspace frame.
    let l = layout(&root, &cx);
    assert_eq!(l.groups[0].content, jed::gui::GroupContent::Shell);
    assert!(
        layouts(&root, &cx)
            .get(l.groups[0].id)
            .is_some_and(|h| h.shell.is_some()),
        "the editor group's shell grid"
    );
    // The area's shell paints in the terminal frame.
    let state = root
        .read_with(&cx, |r, _| r.terminal.clone())
        .expect("the terminal area painted");
    let g = &state.view.groups[0];
    assert_eq!(g.content, jed::gui::GroupContent::Shell);
    assert!(g.shell.is_some(), "the area's shell grid");
}

/// The bottom panel shows over a diff tab: its rows model and the editor (the diff) sits right
/// above it.
#[gpui::test]
fn gui_j_e_the_panel_shows_over_a_diff(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_diff(cx);
    run(&root, &mut cx, Command::ToggleProblems);
    let state = root.read_with(&cx, |r, _| r.panel.clone()).expect("the panel painted");
    let strip: String = state.view.rows[1].iter().map(|r| r.text.as_str()).collect();
    assert!(strip.contains("PROBLEMS"), "{strip:?}");
    let l = layout(&root, &cx);
    assert_eq!(
        l.groups[0].content,
        jed::gui::GroupContent::Diff,
        "the diff stays active"
    );
    assert_eq!(
        state.origin_cell.1 as u16, l.size.1,
        "the panel sits right below the editor (the diff's rows)"
    );
}

// gui-k1: the status bar paints the window's bottom row and its items take presses.

/// The status bar as last painted.
fn bar(root: &Entity<Root>, cx: &VisualTestContext) -> crate::status::StatusState {
    root.read_with(cx, |r, _| r.status.clone().expect("the status bar painted"))
}

/// The bar's row as text, blank cells between runs filled in with spaces.
fn bar_text(view: &jed::gui::StatusView) -> String {
    use unicode_width::UnicodeWidthChar;
    let width = usize::from(view.area.width);
    let mut cells = vec![' '; width];
    for run in view.rows.first().into_iter().flatten() {
        let mut col = run.col;
        for ch in run.text.chars() {
            let w = ch.width().unwrap_or(0);
            if w == 0 {
                continue;
            }
            if col < width {
                cells[col] = ch;
            }
            col += w;
        }
    }
    cells.into_iter().collect()
}

/// The window point of the middle of bar cell `x`.
fn bar_point(state: &crate::status::StatusState, x: u16) -> Point<Pixels> {
    state.origin
        + point(
            state.metrics.advance * (f32::from(x) + 0.5),
            state.metrics.line_height * 0.5,
        )
}

/// The bar draws the file's name and the position, and it is the window's last row: the editor
/// column stops one row above it.
#[gpui::test]
fn gui_k1_the_bar_shows_the_file_name_and_position(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    let state = bar(&root, &cx);
    let text = bar_text(&state.view);
    assert!(text.contains("a.txt"), "{text:?}");
    assert!(text.contains("Ln 1, Col 1"), "{text:?}");
    let viewport = cx.update(|window, _| window.viewport_size());
    let rows = (f32::from(viewport.height) / f32::from(state.metrics.line_height)).floor() as u16;
    assert_eq!(
        (f32::from(state.origin.y) / f32::from(state.metrics.line_height)).floor() as u16,
        rows - 1,
        "the bar is the window's last row"
    );
    let l = layout(&root, &cx);
    assert_eq!(l.size.1, rows - 1, "the editor column stops above the bar");
}

/// A press on the problem counts toggles the Problems panel, as in the TUI.
#[gpui::test]
fn gui_k1_a_press_on_the_problem_counts_toggles_the_panel(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    root.update_in(&mut cx, |r, _, cx| {
        r.app.demo_diagnostics();
        r.turn(cx);
    });
    cx.run_until_parked();
    let state = bar(&root, &cx);
    let rect = state.view.problems.expect("the problem counts are shown");
    let at = bar_point(&state, rect.x + 1);
    click_at(&mut cx, at);
    assert!(
        root.read_with(&cx, |r, _| r.app.ui.panel_visible
            && r.app.ui.panel_tab == jed::gui::PanelTab::Problems),
        "the Problems panel is shown"
    );
}

/// A press on the indentation item opens the indentation picker.
#[gpui::test]
fn gui_k1_a_press_on_the_indentation_opens_its_picker(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    let state = bar(&root, &cx);
    let rect = state.view.indentation.expect("the indentation item");
    click_at(&mut cx, bar_point(&state, rect.x + 1));
    assert!(
        root.read_with(&cx, |r, _| r.app.palette.is_some()),
        "the indentation picker opened"
    );
    let view = palette_view(&root, &mut cx);
    let labels: String = view
        .rows
        .iter()
        .flat_map(|r| r.label.iter().map(|l| l.text.as_str()))
        .collect();
    assert!(labels.contains("Indent Using Spaces"), "{labels:?}");
}

/// A press on the language item opens Change Language Mode.
#[gpui::test]
fn gui_k1_a_press_on_the_language_opens_its_picker(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    let state = bar(&root, &cx);
    let rect = state.view.language.expect("the language item");
    click_at(&mut cx, bar_point(&state, rect.x + 1));
    assert!(
        root.read_with(&cx, |r, _| r.app.palette.is_some()),
        "the language picker opened"
    );
    let view = palette_view(&root, &mut cx);
    let labels: String = view
        .rows
        .iter()
        .flat_map(|r| r.label.iter().map(|l| l.text.as_str()))
        .collect();
    assert!(labels.contains("Plain Text"), "{labels:?}");
}

/// A prompt swallows a press on the bar, as the TUI's `handle_mouse` does: the picker stays shut.
#[gpui::test]
fn gui_k1_a_prompt_swallows_a_status_press(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    // Make the buffer dirty and close its tab: the save prompt opens.
    root.update_in(&mut cx, |r, window, cx| r.replace_text_in_range(None, "X", window, cx));
    run(&root, &mut cx, Command::CloseTab);
    assert!(
        root.read_with(&cx, |r, _| r.app.prompt.is_some()),
        "the save prompt is open"
    );
    let state = bar(&root, &cx);
    let rect = state.view.indentation.expect("the indentation item");
    click_at(&mut cx, bar_point(&state, rect.x + 1));
    assert!(
        root.read_with(&cx, |r, _| r.app.palette.is_none()),
        "the prompt took the press, so no picker opened"
    );
    assert!(
        root.read_with(&cx, |r, _| r.app.prompt.is_some()),
        "the prompt is still open"
    );
}

/// With an environment defined the `Env:` item shows at the right end, and a press opens its
/// picker.
#[gpui::test]
fn gui_k1_a_press_on_the_environment_opens_its_picker(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    root.update_in(&mut cx, |r, _, cx| {
        r.app
            .tasks
            .user_environments
            .insert("Release".into(), Default::default());
        r.app.environment = Some("Release".into());
        r.turn(cx);
    });
    cx.run_until_parked();
    let state = bar(&root, &cx);
    assert!(bar_text(&state.view).trim_end().ends_with("Env: Release"));
    let rect = state.view.environment.expect("the environment item");
    click_at(&mut cx, bar_point(&state, rect.x + 1));
    assert!(
        root.read_with(&cx, |r, _| r.app.palette.is_some()),
        "the environment picker opened"
    );
    let view = palette_view(&root, &mut cx);
    let labels: String = view
        .rows
        .iter()
        .flat_map(|r| r.label.iter().map(|l| l.text.as_str()))
        .collect();
    assert!(labels.contains("Release"), "{labels:?}");
}

/// The bar's row is taken from the side panel and the overlays too: the panel's last row and the
/// overlay area both end above it.
#[gpui::test]
fn gui_k1_the_bar_takes_its_row_from_the_panel_and_overlays(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    let state = bar(&root, &cx);
    // The side panel's rows fit above the bar (whose top is the window's last row).
    let side = side_state(&root, &cx);
    let panel_bottom = side.layout.body_top + gpui::px(ROW_H * side.layout.rows as f32);
    assert!(
        panel_bottom <= state.origin.y,
        "the panel's last row {panel_bottom:?} is above the bar's top {:?}",
        state.origin.y
    );
    // The editor area the overlays sit over stops above it too, and so does an open cheat
    // sheet laid over it.
    let editor = editor_area(&root, &cx);
    assert_eq!(
        editor.origin.y + editor.size.height,
        state.origin.y,
        "the editor area ends above the bar"
    );
    run(&root, &mut cx, Command::CheatSheet);
    let sheet = piece_bounds(&root, &cx, crate::overlay::Piece::Cheat);
    assert!(
        sheet.origin.y + sheet.size.height <= state.origin.y,
        "the sheet ends above the bar"
    );
}

/// The bottom panel and the terminal area are clamped in the column above the bar, as the TUI's
/// `layout::compute` clamps them: asking for the whole column leaves the editor its 5 rows, not
/// the 4 a window that counted the bar's row would.
#[gpui::test]
fn gui_k1_the_column_clamps_the_areas_above_the_bar(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_terminal(cx);
    root.update_in(&mut cx, |r, _, cx| {
        r.app.ui.panel_visible = true;
        r.app.ui.panel_height = u16::MAX;
        r.app.ui.terminal_visible = true;
        r.app.ui.terminal_height = u16::MAX;
        r.app.request_redraw();
        r.turn(cx);
    });
    cx.run_until_parked();
    assert_eq!(layout(&root, &cx).size.1, 5, "the editor keeps MIN_EDITOR_HEIGHT");
}

// gui-k2: scroll bars and the marks column. A text or diff tab keeps the last column for its
// bar and one left of it for the marks (always reserved) and, for a wide line, the last row for
// the sideways bar; hex and shell tabs keep the bar's column. The cells are jed's neutral
// `scrollbar_rows` runs, and the mouse goes through the frame's `bars`.

/// The active group's bars as the last frame laid them out.
fn group_bars(root: &Entity<Root>, cx: &VisualTestContext) -> jed::gui::GroupBarViews {
    let f = layout(root, cx);
    let mut bars = layouts(root, cx)
        .get(f.groups[0].id)
        .and_then(|h| h.bars.clone())
        .expect("the group's bars were laid out");
    // The bars' cells are local to the group: move them to window cells for `workspace_cell`.
    let (dx, dy) = (f.groups[0].rect.x, f.groups[0].rect.y);
    if let Some(v) = &mut bars.vertical {
        for r in [&mut v.area, &mut v.track, &mut v.hit.track] {
            r.x += dx;
            r.y += dy;
        }
    }
    if let Some(v) = &mut bars.horizontal {
        for r in [&mut v.area, &mut v.track, &mut v.hit.track] {
            r.x += dx;
            r.y += dy;
        }
    }
    if let Some(m) = &mut bars.marks {
        m.area.x += dx;
        m.area.y += dy;
    }
    bars
}

/// Drives turns until the active group's *drawn* bars satisfy `done`: a press resolves against the
/// last frame, so a bar test settles on what was painted, not only on the app's state.
fn until_bars(root: &Entity<Root>, cx: &mut VisualTestContext, done: impl Fn(&jed::gui::GroupBarViews) -> bool) {
    for _ in 0..30_000 {
        if root.read_with(cx, |r, _| {
            r.frame
                .as_ref()
                .and_then(|f| f.layouts.get(f.area.groups[0].id).and_then(|h| h.bars.as_ref()))
                .is_some_and(&done)
        }) {
            return;
        }
        root.update(cx, |r, cx| {
            r.app.pump_app_events();
            r.app.fire_due_timers();
            r.turn(cx);
        });
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the drawn bars never reached the state waited for");
}

fn top_line(root: &Entity<Root>, cx: &VisualTestContext) -> usize {
    root.read_with(cx, |r, _| r.app.group().active_tab().map_or(0, |t| t.view.top_line()))
}

/// A long file shows a thumb at the top of its bar; dragging it scrolls the view.
#[gpui::test]
fn gui_k2_a_long_file_shows_a_thumb_and_dragging_it_scrolls(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let text: String = (0..400).map(|i| format!("line {i}\n")).collect();
    let (root, mut cx, _dir) = open(cx, &text);
    let bars = group_bars(&root, &cx);
    let bar = bars.vertical.expect("a text tab's vertical bar");
    let thumb = bar.hit.thumb.expect("a long file: a thumb");
    assert_eq!(thumb.start, 0, "the view is at the top");
    assert_eq!(top_line(&root, &cx), 0);
    let at = workspace_cell(&root, &cx, bar.track.x, bar.track.y + thumb.start);
    press(&mut cx, at, 1);
    assert!(
        root.read_with(&cx, |r, _| r.app.scrollbar_dragged().is_some()),
        "the thumb is grabbed"
    );
    let to = workspace_cell(&root, &cx, bar.track.x, bar.track.y + thumb.start + 6);
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, to);
    cx.run_until_parked();
    assert!(top_line(&root, &cx) > 0, "the drag scrolled the view");
}

/// A press on the track below the thumb jumps the view there (the shared scroll bar click).
#[gpui::test]
fn gui_k2_a_track_click_scrolls_the_view(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let text: String = (0..400).map(|i| format!("line {i}\n")).collect();
    let (root, mut cx, _dir) = open(cx, &text);
    let bars = group_bars(&root, &cx);
    let bar = bars.vertical.expect("a bar");
    assert_eq!(top_line(&root, &cx), 0);
    // The last row of the track is far below a thumb that starts at the top.
    let at = workspace_cell(&root, &cx, bar.track.x, bar.track.bottom() - 1);
    click_at(&mut cx, at);
    assert!(top_line(&root, &cx) > 0, "the track press jumped the view");
}

/// An unstaged line's change lights a cell of the marks column, one column left of the bar.
#[gpui::test]
fn gui_k2_a_changed_line_marks_the_column(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_repo(cx);
    until(&root, &mut cx, |a| {
        !a.git.running()
            && a.active_buffer()
                .is_some_and(|b| b.quick_diff.marks().iter().any(|m| !m.staged))
    });
    cx.run_until_parked();
    let bars = group_bars(&root, &cx);
    let marks = bars.marks.clone().expect("a text tab's marks column");
    let bar = bars.vertical.expect("a bar");
    assert_eq!(marks.area.x + 1, bar.track.x, "one column left of the bar");
    let drawn: Vec<_> = marks.rows.iter().flatten().filter_map(|run| run.style.bg).collect();
    let want: Vec<_> = root.read_with(&cx, |r, _| {
        r.app
            .active_buffer()
            .unwrap()
            .quick_diff
            .marks()
            .iter()
            .map(|m| r.app.theme.neutral(m.theme_key()).fg.unwrap())
            .collect()
    });
    assert!(!drawn.is_empty(), "the changed line's cell is lit");
    assert!(
        want.iter().all(|c| drawn.contains(c)),
        "the marks use the gutter colours: {drawn:?} vs {want:?}"
    );
}

/// A diff tab marks its hunks' rows by their kind, left of its bar, below the header.
#[gpui::test]
fn gui_k2_a_diff_tab_marks_its_hunks(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_repo(cx);
    until(&root, &mut cx, |a| !a.git.running() && a.git.status.is_some());
    // Under the resolved dir, as the app's root is: macOS's temp dir (`/var/…`) is a link.
    let path = std::fs::canonicalize(_dir.path()).unwrap().join("a.txt");
    root.update_in(&mut cx, |r, _, cx| {
        r.app.open_diff(path, jed::gui::Pair::UNSTAGED);
        r.turn(cx);
    });
    until(&root, &mut cx, |a| {
        a.group()
            .active_diff()
            .is_some_and(|d| d.doc.is_some() && !d.hunks().is_empty())
    });
    cx.run_until_parked();
    let bars = group_bars(&root, &cx);
    assert_eq!(layout(&root, &cx).groups[0].content, jed::gui::GroupContent::Diff);
    let marks = bars.marks.clone().expect("a diff tab's marks column");
    let bar = bars.vertical.expect("a bar");
    assert_eq!(marks.area.x + 1, bar.track.x, "left of the bar");
    let gutter: Vec<_> = ["addedBackground", "deletedBackground", "modifiedBackground"]
        .iter()
        .map(|kind| {
            root.read_with(&cx, |r, _| {
                r.app.theme.neutral(&format!("editorGutter.{kind}")).fg.unwrap()
            })
        })
        .collect();
    // Below the header row, which takes the diff header's style.
    let drawn: Vec<_> = marks
        .rows
        .iter()
        .skip(1)
        .flatten()
        .filter_map(|run| run.style.bg)
        .collect();
    assert!(!drawn.is_empty(), "a hunk's row");
    assert!(
        drawn.iter().all(|colour| gutter.contains(colour)),
        "the hunks use their kinds' gutter colours: {drawn:?} vs {gutter:?}"
    );
}

/// A wide line draws the horizontal bar under the text, and dragging its thumb scrolls sideways.
#[gpui::test]
fn gui_k2_a_wide_file_scrolls_sideways_by_its_bar(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &format!("{}\n", "x".repeat(400)));
    until(&root, &mut cx, |a| {
        a.group()
            .active_tab()
            .is_some_and(|t| t.view.scroll_width.wants_bar(t.view.width, t.view.left_col))
    });
    let bars = group_bars(&root, &cx);
    let bar = bars.horizontal.expect("a wide line: the sideways bar");
    // The frame that measured the line asked for the next one by itself, and that frame's text
    // stops above the sideways row (the mouse's grid agrees with the rows drawn).
    let frame = layout(&root, &cx);
    let g = &frame.groups[0];
    let grid = layouts(&root, &cx).get(g.id).expect("the group's grid").grid;
    assert_eq!(
        grid.rows,
        usize::from(g.editor.height - 1),
        "the sideways bar's row is not text"
    );
    let thumb = bar.hit.thumb.expect("a thumb");
    let at = workspace_cell(&root, &cx, bar.track.x + thumb.start, bar.track.y);
    press(&mut cx, at, 1);
    assert!(
        root.read_with(&cx, |r, _| r.app.scrollbar_dragged().is_some()),
        "the thumb is grabbed"
    );
    let to = workspace_cell(&root, &cx, bar.track.x + thumb.start + 20, bar.track.y);
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, to);
    cx.run_until_parked();
    assert!(
        root.read_with(&cx, |r, _| r
            .app
            .group()
            .active_tab()
            .is_some_and(|t| t.view.left_col > 0)),
        "the view scrolled sideways"
    );
}

/// A hex tab keeps its bar's column; a press on its track scrolls its rows.
#[gpui::test]
fn gui_k2_a_hex_tab_scrolls_by_its_bar(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_hex(cx);
    let bars = group_bars(&root, &cx);
    let bar = bars.vertical.expect("a hex tab's bar");
    assert!(bars.marks.is_none(), "a hex tab has no marks column");
    let before = root.read_with(&cx, |r, _| r.app.active_hex().unwrap().top);
    let at = workspace_cell(&root, &cx, bar.track.x, bar.track.bottom() - 1);
    click_at(&mut cx, at);
    assert!(
        root.read_with(&cx, |r, _| r.app.active_hex().unwrap().top) > before,
        "the track press scrolled the hex rows"
    );
}

/// A shell tab in an editor group keeps its bar's column; with scrollback its track scrolls up.
#[gpui::test]
fn gui_k2_an_editor_shell_scrolls_by_its_bar(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_shell(cx);
    root.update_in(&mut cx, |r, _, _| {
        if let Some(shell) = r.app.group().active_shell() {
            shell.run.write(b"seq 300\n");
        }
    });
    // The press resolves against the last frame, and the thumb starts on the first track cell
    // while the shell has a single row of scrollback (the press would grab the thumb there): settle
    // on the drawn bar's thumb having moved below the cell pressed.
    until_bars(&root, &mut cx, |bars| {
        bars.vertical
            .as_ref()
            .and_then(|b| b.hit.thumb)
            .is_some_and(|t| t.start > 1)
    });
    let bars = group_bars(&root, &cx);
    let bar = bars.vertical.expect("a shell tab's bar");
    let at = workspace_cell(&root, &cx, bar.track.x, bar.track.y + 1);
    click_at(&mut cx, at);
    assert!(
        root.read_with(&cx, |r, _| r
            .app
            .group()
            .active_shell()
            .unwrap()
            .run
            .scrollbar_extent()
            .0)
            > 0,
        "the shell scrolled into its scrollback"
    );
}

/// A terminal-area shell keeps its bar's column too, and its track scrolls its scrollback.
#[gpui::test]
fn gui_k2_a_terminal_shell_scrolls_by_its_bar(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_terminal(cx);
    root.update_in(&mut cx, |r, _, _| {
        if let Some(shell) = r.app.terminals.active_group().active_shell() {
            shell.run.write(b"seq 300\n");
        }
    });
    // Settle on all 300 lines (scrollback plus screen), not on the first line of scrollback: with
    // a line or two the thumb still covers the track's top row, where the click lands.
    until(&root, &mut cx, |a| {
        a.terminals.active_group().active_shell().is_some_and(|s| {
            let (_, scrollback, rows) = s.run.scrollbar_extent();
            scrollback + rows > 300
        })
    });
    // The bar is painted from the frame after the last output, not the one before it.
    redraw(&root, &mut cx);
    let state = root
        .read_with(&cx, |r, _| r.terminal.clone())
        .expect("the area painted");
    let bar = state
        .layouts
        .get(state.view.groups[0].id)
        .and_then(|h| h.bars.as_ref())
        .and_then(|b| b.vertical.clone())
        .expect("a terminal shell's bar");
    let m = state.metrics.clone();
    let g = &state.view.groups[0];
    let at = g.editor_origin
        + point(
            m.advance * (f32::from(bar.track.x) + 0.5),
            m.line_height * (f32::from(bar.track.y) + 0.5),
        );
    click_at(&mut cx, at);
    assert!(
        root.read_with(&cx, |r, _| r
            .app
            .terminals
            .active_group()
            .active_shell()
            .unwrap()
            .run
            .scrollbar_extent()
            .0)
            > 0,
        "the terminal shell scrolled into its scrollback"
    );
}

/// The pointer over the thumb draws it in the hover colour, and a press in the active one.
#[gpui::test]
fn gui_k2_hovering_and_dragging_the_thumb_change_its_colour(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let text: String = (0..400).map(|i| format!("line {i}\n")).collect();
    let (root, mut cx, _dir) = open(cx, &text);
    let bar = group_bars(&root, &cx).vertical.expect("a bar");
    let thumb = bar.hit.thumb.expect("a thumb");
    let at = workspace_cell(&root, &cx, bar.track.x, bar.track.y + thumb.start);
    // A text tab's thumb is a pixel one (`BarView::px`): its look says which colour the element
    // paints it in (`scrollbarSlider.{background,hoverBackground,activeBackground}`).
    use jed::gui::jtui::scrollbar_draw::Look;
    let lit = |bar: &jed::gui::BarView, look: Look| bar.px.is_some_and(|p| p.look == look);
    // The pointer over the thumb: the hover colour.
    pointer(&root, &mut cx, Pointer::Moved, at);
    cx.run_until_parked();
    assert_eq!(root.read_with(&cx, |r, _| r.app.ui.scrollbar_hover), Some(bar.target));
    let bar = group_bars(&root, &cx).vertical.expect("a bar");
    assert!(lit(&bar, Look::Hover), "the thumb takes the hover colour");
    // Held: the active colour.
    press(&mut cx, at, 1);
    assert!(
        root.read_with(&cx, |r, _| r.app.scrollbar_dragged().is_some()),
        "the thumb is grabbed"
    );
    cx.run_until_parked();
    let bar = group_bars(&root, &cx).vertical.expect("a bar");
    assert!(lit(&bar, Look::Active), "the dragged thumb takes the active colour");
    release(&mut cx, at);
}

// gui-k3: window polish. The window title follows `App::take_title` once, the caret blinks (and
// is steady without `cursor_blinking`, shown again by input), each surface gives its pointer
// shape, and every area paints in its TUI theme key's colour.

/// A window over `dir`/`file` with file watching on before `App::begin` (so a `.workspace` edit
/// reaches the app), drawn once.
fn open_watched(
    cx: &mut TestAppContext,
    dir: &std::path::Path,
    file: &std::path::Path,
) -> (Entity<Root>, VisualTestContext) {
    open_dir_with(cx, dir, file, true)
}

/// A `.workspace` title change reaches the window once: the turn after the reload gives it to
/// the `Root`, the next frame sets the window's title, and no later frame sets it again.
#[gpui::test]
fn gui_k3_a_workspace_title_change_sets_the_window_title_once(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "hello\n").unwrap();
    std::fs::write(dir.path().join(".workspace"), "[window]\ntitle = \"api\"\n").unwrap();
    let (root, mut cx) = open_watched(cx, dir.path(), &file);
    assert_eq!(
        root.read_with(&cx, |r, _| r.titles_set),
        0,
        "the first frame set no title (the start's title is the window's, `jed`)"
    );
    std::fs::write(dir.path().join(".workspace"), "[window]\ntitle = \"web\"\n").unwrap();
    // The reload comes through the app's events; no frame runs here.
    for _ in 0..3_000 {
        if root.read_with(&cx, |r, _| r.app.identity.title_text().contains("web")) {
            break;
        }
        root.update(&mut cx, |r, _| {
            r.app.pump_app_events();
            r.app.fire_due_timers();
        });
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        root.read_with(&cx, |r, _| r.app.identity.title_text().contains("web")),
        "the reload arrived"
    );
    assert_eq!(
        root.read_with(&cx, |r, _| r.pending_title.clone()),
        None,
        "no turn has taken the title yet"
    );
    root.update_in(&mut cx, |r, _, cx| r.turn(cx));
    cx.run_until_parked();
    assert_eq!(
        root.read_with(&cx, |r, _| r.last_title.clone()).as_deref(),
        Some("jed web"),
        "the frame set the new title"
    );
    assert_eq!(root.read_with(&cx, |r, _| r.titles_set), 1, "once");
    // Paint another frame with nothing new to say: `take_title` reported the change once and the
    // frame that set it cleared what it took, so this one must not set the window's title again.
    root.update_in(&mut cx, |r, _, cx| {
        r.turn(cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(
        root.read_with(&cx, |r, _| r.last_title.clone()).as_deref(),
        Some("jed web"),
        "the frame kept the title"
    );
    assert_eq!(
        root.read_with(&cx, |r, _| r.pending_title.clone()),
        None,
        "the frame that set the title cleared it"
    );
    assert_eq!(root.read_with(&cx, |r, _| r.titles_set), 1, "nothing more");
}

/// The caret hides and shows on a tick, input shows it again at once, and `cursor_blinking =
/// false` keeps it steady (the real app's task does the ticking; tests call `blink_tick`).
#[gpui::test]
fn gui_k3_the_caret_blinks_and_input_shows_it(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    assert!(root.read_with(&cx, |r, _| r.cursor_visible()), "starts visible");
    root.update_in(&mut cx, |r, _, cx| r.blink_tick(cx));
    assert!(!root.read_with(&cx, |r, _| r.cursor_visible()), "hidden half");
    root.update_in(&mut cx, |r, _, cx| r.blink_tick(cx));
    assert!(root.read_with(&cx, |r, _| r.cursor_visible()), "visible half");
    // A key's text shows the caret again.
    root.update_in(&mut cx, |r, _, cx| r.blink_tick(cx));
    assert!(!root.read_with(&cx, |r, _| r.cursor_visible()));
    cx.simulate_input("x");
    assert!(root.read_with(&cx, |r, _| r.cursor_visible()), "typing shows the caret");
    // A steady caret without cursor_blinking.
    root.update_in(&mut cx, |r, _, _| r.app.settings.cursor_blinking = false);
    for _ in 0..3 {
        root.update_in(&mut cx, |r, _, cx| r.blink_tick(cx));
        assert!(
            root.read_with(&cx, |r, _| r.cursor_visible()),
            "no blinking: always visible"
        );
    }
}

/// The shape follows real moves between surfaces: the editor's text is the I-beam, an Explorer
/// row the normal arrow, the side panel's sash beside that row its resize arrow (the row under
/// it is not hovered) and the panel's blank space, which sets no shape of its own, the arrow
/// again (`Root::watch_pointer`).
#[gpui::test]
fn gui_k3_moving_onto_an_explorer_row_resets_the_pointer(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    until(&root, &mut cx, |a| a.explorer.row_count() == 2);
    let shape = |root: &Entity<Root>, cx: &VisualTestContext| root.read_with(cx, |r, _| r.pointer);
    cx.simulate_mouse_move(workspace_cell(&root, &cx, 8, 2), None, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(shape(&root, &cx), jed::gui::Pointer::Text, "the editor's text");
    let row = row_point(&root, &cx, 1);
    cx.simulate_mouse_move(row, None, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(shape(&root, &cx), jed::gui::Pointer::Default, "an Explorer row");
    let s = side_state(&root, &cx);
    let sash = point(s.layout.left + s.layout.width - gpui::px(2.), row.y);
    cx.simulate_mouse_move(sash, None, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(shape(&root, &cx), jed::gui::Pointer::ColResize, "the sash");
    let blank = point(row.x, gpui::px(300.));
    cx.simulate_mouse_move(blank, None, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(shape(&root, &cx), jed::gui::Pointer::Default, "the panel's blank space");
}

/// Moving over an editor's text gives the I-beam, over a split's divider the resize arrow, over
/// a status item the normal arrow (no hand) and over the side panel's sash a column resize.
#[gpui::test]
fn gui_k3_each_area_gives_its_pointer_shape(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    let at = workspace_cell(&root, &cx, 8, 2);
    pointer(&root, &mut cx, Pointer::Moved, at);
    assert_eq!(
        root.read_with(&cx, |r, _| r.pointer),
        jed::gui::Pointer::Text,
        "the editor's text"
    );
    run(&root, &mut cx, Command::SplitRight);
    let at = split_grip_point(&root, &cx, 5);
    pointer(&root, &mut cx, Pointer::Moved, at);
    assert_eq!(
        root.read_with(&cx, |r, _| r.pointer),
        jed::gui::Pointer::ColResize,
        "the divider"
    );
    // The status bar's indentation item.
    let state = bar(&root, &cx);
    let rect = state.view.indentation.expect("the indentation item");
    let at = bar_point(&state, rect.x + 1);
    root.update_in(&mut cx, |r, window, cx| {
        r.status_event(
            jed::gui::PointerKind::Move { button: None },
            0,
            at,
            Modifiers::default(),
            window,
            cx,
        )
    });
    assert_eq!(
        root.read_with(&cx, |r, _| r.pointer),
        jed::gui::Pointer::Default,
        "a status item: the normal arrow, no hand"
    );
    // The side panel's sash.
    let at = point(gpui::px(40.), gpui::px(40.));
    root.update_in(&mut cx, |r, window, cx| {
        r.side_down(
            jed::gui::MouseTarget::SideBorder,
            at,
            Modifiers::default(),
            1,
            window,
            cx,
        )
    });
    assert_eq!(
        root.read_with(&cx, |r, _| r.pointer),
        jed::gui::Pointer::ColResize,
        "the side panel's edge"
    );
}

/// Each area's neutral model is its TUI theme key's colour: the editor, the side panel, the
/// bottom panel, the status bar and the scroll bar's thumb all read the key the TUI reads, and the
/// GUI's conversion of that neutral (`hsla`) is the colour the TUI's `Theme::get` has (a 256-colour
/// terminal approximates it, so the conversion is compared only in truecolor).
#[gpui::test]
fn gui_k3_each_area_paints_its_tui_theme_key(cx: &mut TestAppContext) {
    use jed::gui::jtui::style::Rgb;
    use jed::gui::jtui::theme::rgb_of;

    let rt = runtime();
    let _entered = rt.enter();
    let text: String = (0..400).map(|i| format!("line {i}\n")).collect();
    let (root, mut cx, _dir) = open(cx, &text);
    run(&root, &mut cx, Command::ToggleProblems);
    let l = layout(&root, &cx);
    let g = l.groups[0].clone();
    let views = layouts(&root, &cx)
        .get(g.id)
        .and_then(|h| h.bars.clone())
        .expect("the group's bars were laid out");
    root.update(&mut cx, |r, _| {
        // The row models first (they take the app mutably), then the theme.
        let rows = r
            .app
            .group_layout(g.id, usize::from(g.editor.width), usize::from(g.editor.height))
            .expect("a text tab's rows");
        let rows = rows.text_rows().expect("a text tab's rows");
        let panel = r
            .app
            .panel_view(jed::gui::CellRect::new(0, 0, 80, 6))
            .expect("the Problems panel is shown");
        let status = r.app.status_view(80);
        let theme = &r.app.theme;
        let hsla = crate::editor::hsla;
        // The GUI's colour for a key: the TUI's neutral colour, painted with the GUI's `hsla`.
        let key = |k: &str| {
            let n = theme.style(k).unwrap_or_else(|| panic!("the theme defines {k}"));
            if theme.truecolor() {
                let tui = theme.get(k);
                let converted = |c: Option<(u8, u8, u8)>| c.map(|(r, g, b)| hsla(Rgb(r, g, b)));
                assert_eq!(
                    (n.fg.map(hsla), n.bg.map(hsla)),
                    (converted(tui.fg.and_then(rgb_of)), converted(tui.bg.and_then(rgb_of))),
                    "{k}: the GUI's conversion is the TUI's colour"
                );
            }
            n
        };
        // The editor's rows: `editor`.
        assert_eq!(rows.base, key("editor"), "the editor's base");
        // The side panel: `sideBar` (the element's own keys, so a changed key fails here).
        let side = key("sideBar");
        assert_eq!(
            crate::side::colors(theme, crate::side::SIDE_KEYS),
            (side.fg.map_or_else(Default::default, hsla), side.bg.map(hsla)),
            "the side panel"
        );
        // The bottom panel: `panel`.
        assert_eq!(panel.base, key("panel"), "the bottom panel");
        // The status bar: `statusBar.blue` (the unset default).
        assert_eq!(status.base, key("statusBar.blue"), "the status bar");
        // A scroll bar's thumb: `scrollbarSlider.background`.
        let bar = views.vertical.as_ref().expect("a long file's vertical bar");
        assert!(bar.hit.thumb.is_some(), "a thumb to paint");
        // The text bar's thumb is painted in pixels, in the normal look's `scrollbarSlider.background`.
        assert!(
            bar.px
                .is_some_and(|p| p.look == jed::gui::jtui::scrollbar_draw::Look::Normal),
            "the thumb paints the slider's colour"
        );
    });
}

// gui-k4: the task's done-when on one window — every area paints at once.

/// The whole window: the side panel, the editor, the bottom panel (Problems) and a shell in the
/// terminal area, stacked above the status bar's last row, all laid out in one frame.
#[gpui::test]
fn gui_k4_the_whole_window_paints_side_panel_panel_terminal_and_status(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_terminal(cx);
    run(&root, &mut cx, Command::ToggleProblems);
    let side = side_state(&root, &cx);
    let (panel, terminal, status) = root.read_with(&cx, |r, _| {
        (
            r.panel.clone().expect("the bottom panel painted"),
            r.terminal.clone().expect("the terminal area painted"),
            r.status.clone().expect("the status bar painted"),
        )
    });
    // Every area has its geometry and shows what it should.
    assert!(side.layout.width > gpui::px(0.), "the side panel has width");
    assert!(side.layout.rows > 0, "the side panel has body rows");
    assert_eq!(status.view.area.height, 1, "the bar is one row");
    let l = layout(&root, &cx);
    assert_eq!(l.groups[0].content, jed::gui::GroupContent::Text, "the editor");
    let strip: String = panel.view.rows[1].iter().map(|r| r.text.as_str()).collect();
    assert!(strip.contains("PROBLEMS"), "{strip:?}");
    assert_eq!(
        terminal.view.groups[0].content,
        jed::gui::GroupContent::Shell,
        "the terminal area's shell"
    );
    // The stacking: the panel, then the terminal area, then the bar, the window's last row; the
    // side panel stops above the bar too.
    let row = |m: &crate::editor::Metrics| m.line_height;
    let below = |y: Pixels, m: &crate::editor::Metrics, rows: u16| y + row(m) * f32::from(rows);
    // The terminal area's rows (its border's included), from its bounds and cell.
    let terminal_rows = (terminal.bounds.size.height / terminal.metrics.line_height).floor() as u16;
    assert!(
        below(panel.origin.y, &panel.metrics, panel.view.area.height) <= terminal.bounds.origin.y,
        "the panel above the terminal area"
    );
    assert!(
        below(terminal.bounds.origin.y, &terminal.metrics, terminal_rows) <= status.origin.y,
        "the terminal area above the bar"
    );
    let viewport = cx.update(|window, _| window.viewport_size());
    assert_eq!(
        status.origin.y + row(&status.metrics),
        viewport.height,
        "the bar is the window's last row"
    );
    assert!(
        side.layout.body_top + gpui::px(ROW_H * side.layout.rows as f32) <= status.origin.y,
        "the side panel above the bar"
    );
    let window_rows = (f32::from(viewport.height) / f32::from(row(&status.metrics))).floor() as u16;
    assert_eq!(
        l.size.1 + panel.view.area.height + terminal_rows,
        window_rows - 1,
        "the column's rows are the window's less the bar's"
    );
}

// gui_native_chrome-b: the tab bar model and the split tree's pixel layout.

/// The tab bar model gives the tabs' ids, order and active flag, and the pixels say where each
/// tab and its close button are: a press on a tab's pixels activates it by id, and on the
/// hovered tab's close button closes it.
#[gpui::test]
fn gui_native_chrome_b_tabs_are_ids_with_pixel_bounds(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    run(&root, &mut cx, Command::NewUntitledFile);
    let (first, second, model) = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace painted");
        let g = &f.area.groups[0];
        (g.tabs[0].clone(), g.tabs[1].clone(), g.model.clone())
    });
    assert_eq!(model.tabs.len(), 2);
    assert_eq!((model.tabs[0].index, model.tabs[1].index), (0, 1));
    assert!(
        model.tabs[1].active && !model.tabs[0].active,
        "the last opened tab is active"
    );
    assert!(second.close.is_some(), "the active tab shows its close button");
    assert!(
        first.close.is_none(),
        "an inactive, unhovered tab shows no close button"
    );
    assert!(first.bounds.size.width > px(0.) && first.bounds.size.height > px(0.));

    // A press on the first tab's pixels activates it (by id).
    let at = first.bounds.origin + point(px(5.), first.bounds.size.height / 2.);
    pointer(&root, &mut cx, Pointer::Down, at);
    pointer(&root, &mut cx, Pointer::Up, at);
    cx.run_until_parked();
    assert_eq!(root.read_with(&cx, |r, _| r.app.groups.active_group().active), 0);

    // A press on the second tab activates it in turn (the id, not the first tab always).
    let at = second.bounds.origin + point(px(4.), second.bounds.size.height / 2.);
    pointer(&root, &mut cx, Pointer::Down, at);
    pointer(&root, &mut cx, Pointer::Up, at);
    cx.run_until_parked();
    assert_eq!(root.read_with(&cx, |r, _| r.app.groups.active_group().active), 1);

    // Hover the second tab, then press the close button's pixel box.
    let second = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().area.groups[0].tabs[1].clone());
    pointer(
        &root,
        &mut cx,
        Pointer::Moved,
        second.bounds.origin + point(px(4.), second.bounds.size.height / 2.),
    );
    cx.run_until_parked();
    let close = root
        .read_with(&cx, |r, _| r.frame.as_ref().unwrap().area.groups[0].tabs[1].close)
        .expect("the hovered tab shows its close button");
    pointer(&root, &mut cx, Pointer::Down, close.origin + point(px(10.), px(10.)));
    pointer(&root, &mut cx, Pointer::Up, close.origin + point(px(10.), px(10.)));
    cx.run_until_parked();
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.groups.active_group().tabs.len()),
        1,
        "the close button closed the hovered tab"
    );
}

/// A split's divider is a 1 px line with a 4 px grab band centred on it; the groups meet at the
/// line, and a drag that starts 2 px off the line (inside the band) still resizes the split.
#[gpui::test]
fn gui_native_chrome_b_dividers_are_pixel_lines_with_grab_bands(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello");
    run(&root, &mut cx, Command::SplitRight);
    let (line, grip, left_end, right_start) = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace painted");
        let d = &f.area.dividers[0];
        let left = &f.area.groups[0];
        let right = &f.area.groups[1];
        (
            d.line,
            d.grip,
            left.bar.origin.x + left.bar.size.width,
            right.bar.origin.x,
        )
    });
    assert_eq!(line.size.width, px(crate::style::SASH_WIDTH), "a 1 px line");
    assert_eq!(grip.size.width, px(crate::style::SASH_GRAB), "a 4 px grab band");
    assert_eq!(left_end, line.origin.x, "the left group meets the line");
    assert_eq!(right_start, line.origin.x + line.size.width, "so does the right");
    // A press 2 px right of the line is inside the band; dragging 120 px left moves it.
    let before = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().area.groups[0].bar.size.width);
    let at = point(line.origin.x + px(2.), line.origin.y + px(60.));
    pointer(&root, &mut cx, Pointer::Down, at);
    let to = point(at.x - px(120.), at.y);
    pointer(&root, &mut cx, Pointer::Drag, to);
    pointer(&root, &mut cx, Pointer::Up, to);
    cx.run_until_parked();
    let after = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().area.groups[0].bar.size.width);
    assert!(
        after < before - px(50.),
        "the divider followed the pointer: {after:?} from {before:?}"
    );
}

/// A strip of tabs wider than its bar scrolls sideways in pixels with the wheel, and activating a
/// tab out of view scrolls it back in; `tabs_at_bottom` docks the bar at the group's bottom edge.
#[gpui::test]
fn gui_native_chrome_b_the_tab_strip_scrolls_in_pixels_and_sits_at_the_bottom(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    root.update_in(&mut cx, |r, _, cx| {
        for _ in 0..40 {
            r.app.run_command(Command::NewUntitledFile);
        }
        r.turn(cx);
    });
    cx.run_until_parked();
    let (bar, max_scroll, tabs) = root.read_with(&cx, |r, _| {
        let g = &r.frame.as_ref().expect("the workspace painted").area.groups[0];
        (g.bar, g.max_scroll, g.model.tabs.len())
    });
    assert!(tabs > 1 && max_scroll > 0., "the tabs overflow the bar: {tabs}");
    // Start the strip at the first tab; a wheel-down (content down, `dy` negative) follows it to
    // the later tabs, and a wheel-up goes back.
    let id = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().area.groups[0].id);
    root.update_in(&mut cx, |r, _, cx| {
        r.tab_scroll.insert(id, 0.);
        r.app.request_redraw();
        r.turn(cx);
    });
    cx.run_until_parked();
    let over = bar.origin + point(px(4.), bar.size.height / 2.);
    let before = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().area.groups[0].scroll);
    assert_eq!(before, 0., "the strip starts at the first tab");
    root.update_in(&mut cx, |r, _, cx| r.wheel(0., -3.0, over, Modifiers::default(), cx));
    cx.run_until_parked();
    let after = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().area.groups[0].scroll);
    assert!(
        after > before,
        "the wheel-down strip moved towards the later tabs: {after} > {before}"
    );
    root.update_in(&mut cx, |r, _, cx| r.wheel(0., 3.0, over, Modifiers::default(), cx));
    cx.run_until_parked();
    let back = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().area.groups[0].scroll);
    assert!(
        back < after,
        "the wheel-up strip moved back towards the earlier tabs: {back} < {after}"
    );

    // Activating the last tab (from the first) scrolls it into view.
    run(&root, &mut cx, Command::NextTab);
    for _ in 1..tabs {
        run(&root, &mut cx, Command::NextTab);
    }
    let g = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().area.groups[0].clone());
    assert_eq!(
        g.model.tabs.iter().position(|t| t.active),
        Some(tabs - 1),
        "the last tab is active"
    );
    let visible = g.tabs.iter().find(|t| t.active).expect("the active tab is in view");
    assert!(
        visible.bounds.origin.x >= g.bar.origin.x,
        "the revealed tab is inside the bar"
    );
    assert!(
        visible.bounds.origin.x + visible.bounds.size.width <= g.bar.origin.x + g.bar.size.width,
        "the revealed tab's right edge is inside the bar"
    );

    // `tabs_at_bottom`: the bar is the last band of the group, the rows above it.
    root.update_in(&mut cx, |r, _, cx| {
        r.app.settings.tabs_at_bottom = true;
        r.app.request_redraw();
        r.turn(cx);
    });
    cx.run_until_parked();
    let (bar, rect) = root.read_with(&cx, |r, _| {
        let g = &r.frame.as_ref().unwrap().area.groups[0];
        (g.bar, g.rect)
    });
    let rows_bottom = rect.origin.y + rect.size.height;
    assert!(
        (f32::from(bar.origin.y) - f32::from(rows_bottom)).abs() < 0.5,
        "the bar sits below the rows, at the group's bottom: {bar:?} in {rect:?}"
    );
    assert_eq!(
        bar.size.height,
        px(crate::style::TAB_HEIGHT),
        "the bar keeps its height"
    );
}

// gui_native_chrome-c: native tab dragging. A press activates the tab and arms the core's drag,
// but only a move past `style::DRAG_THRESHOLD` lets the core see a drop target; the GUI resolves
// its pixels to the shared `TabDrop`. These assert the core state (`groups`, `dragging_tab`,
// `tab_drop_zone`, the frame's `drop_x` / shade), not the floating copy's pixels.

/// The titles of `group`'s tabs, in order (the live tab bar model).
fn tab_titles(root: &Entity<Root>, cx: &VisualTestContext, group: jed::gui::GroupId) -> Vec<String> {
    root.read_with(cx, |r, _| {
        r.app
            .tab_bar_model(group)
            .map(|m| m.tabs.into_iter().map(|t| t.title).collect())
            .unwrap_or_default()
    })
}

/// The middle of `tab`'s pixels.
fn tab_centre(tab: &crate::editor::TabGeom) -> Point<Pixels> {
    tab.bounds.origin + point(tab.bounds.size.width / 2., tab.bounds.size.height / 2.)
}

/// A point near the left end of `bar` (the first gap, when its tabs sit to the right).
fn bar_start(bar: gpui::Bounds<Pixels>) -> Point<Pixels> {
    bar.origin + point(px(6.), bar.size.height / 2.)
}

/// A press on a tab activates it; a 3 px nudge is still a click, so the core's drop target never
/// moves and the tab keeps its place.
#[gpui::test]
fn gui_native_chrome_c_a_shaky_click_keeps_its_tab(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    run(&root, &mut cx, Command::NewUntitledFile);
    let (group, first) = root.read_with(&cx, |r, _| {
        let g = &r.frame.as_ref().expect("the workspace painted").area.groups[0];
        (g.id, g.tabs[0].clone())
    });
    let before = tab_titles(&root, &cx, group);
    assert_eq!(before.len(), 2);

    let at = tab_centre(&first);
    pointer(&root, &mut cx, Pointer::Down, at);
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.groups.active_group().active),
        0,
        "the press activates the tab"
    );
    assert!(
        root.read_with(&cx, |r, _| r.app.tab_drag_info().is_some()),
        "the press arms the core's tab drag"
    );

    let nudge = point(at.x + px(3.), at.y);
    pointer(&root, &mut cx, Pointer::Drag, nudge);
    cx.run_until_parked();
    root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace painted");
        let g = &f.area.groups[0];
        assert!(g.model.drop.is_none(), "no insertion line before the threshold");
        assert!(g.drop_x.is_none(), "no marker pixel before the threshold");
        assert!(
            r.app.tab_drop_zone(group).is_none(),
            "no content shade before the threshold"
        );
    });

    pointer(&root, &mut cx, Pointer::Up, nudge);
    cx.run_until_parked();
    assert_eq!(tab_titles(&root, &cx, group), before, "the tab keeps its place");
    assert_eq!(root.read_with(&cx, |r, _| r.app.groups.active_group().active), 0);
    assert!(!root.read_with(&cx, |r, _| r.app.tab_drag_info().is_some()));
}

/// A drag past the threshold over another group's bar sets its insertion line (the gap, as a
/// `drop_x` pixel) and the release moves the tab there.
#[gpui::test]
fn gui_native_chrome_c_a_drag_past_the_threshold_moves_the_tab(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    run(&root, &mut cx, Command::NewUntitledFile);
    run(&root, &mut cx, Command::SplitRight);
    let (from, to, tab, to_bar) = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace painted");
        let from = f
            .area
            .groups
            .iter()
            .find(|g| g.tabs.len() == 2)
            .expect("the group that kept both tabs");
        let to = f
            .area
            .groups
            .iter()
            .find(|g| g.id != from.id)
            .expect("the split-off group");
        (from.id, to.id, from.tabs[0].clone(), to.bar)
    });
    let moved = tab_titles(&root, &cx, from)[0].clone();
    let to_before = tab_titles(&root, &cx, to);

    let at = tab_centre(&tab);
    pointer(&root, &mut cx, Pointer::Down, at);
    let target = bar_start(to_bar);
    pointer(&root, &mut cx, Pointer::Drag, target);
    cx.run_until_parked();
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.tab_drag_info()),
        Some((from, false)),
        "the core follows the drag"
    );
    root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace painted");
        let g = f.area.groups.iter().find(|g| g.id == to).expect("the other bar");
        assert_eq!(
            g.model.drop,
            Some(0),
            "the insertion line sits in the other bar's first gap"
        );
        assert!(g.drop_x.is_some(), "the marker has a pixel position");
        assert!(r.app.tab_drop_zone(to).is_none(), "a bar target shows no content shade");
    });

    pointer(&root, &mut cx, Pointer::Up, target);
    cx.run_until_parked();
    let mut expected = to_before;
    expected.insert(0, moved);
    assert_eq!(tab_titles(&root, &cx, to), expected, "the tab moved to the other bar");
    assert_eq!(tab_titles(&root, &cx, from).len(), 1, "and left its own");
    assert!(!root.read_with(&cx, |r, _| r.app.tab_drag_info().is_some()));
}

/// A drag over a content area's edge shades the half a split would take and the release splits
/// it; over its centre the shade covers the whole group and the tab moves in.
#[gpui::test]
fn gui_native_chrome_c_a_drag_onto_content_splits_or_moves(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    run(&root, &mut cx, Command::NewUntitledFile);
    let (group, tab, rect) = root.read_with(&cx, |r, _| {
        let g = &r.frame.as_ref().expect("the workspace painted").area.groups[0];
        (g.id, g.tabs[1].clone(), g.rect)
    });
    let at = tab_centre(&tab);
    pointer(&root, &mut cx, Pointer::Down, at);
    // The left edge's outer third (VS Code's band; the TUI keeps its quarter): the group would
    // split there.
    let edge = rect.origin + point(rect.size.width * 0.3, rect.size.height / 2.);
    pointer(&root, &mut cx, Pointer::Drag, edge);
    cx.run_until_parked();
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.tab_drop_zone(group)),
        Some(Some(jed::gui::DropSide::Left)),
        "the edge band is the split zone"
    );
    assert!(
        root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().area.groups[0].shade.is_some()),
        "the half is shaded while dragging"
    );
    pointer(&root, &mut cx, Pointer::Up, edge);
    cx.run_until_parked();
    assert_eq!(layout(&root, &cx).groups.len(), 2, "the edge drop split the group");

    // Now drag one group's tab into the other's centre: the whole group is shaded and the tab
    // moves in (the emptied group closes).
    let (src_tab, dst, dst_rect) = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace painted");
        let (a, b) = (&f.area.groups[0], &f.area.groups[1]);
        (a.tabs[0].clone(), b.id, b.rect)
    });
    let at = tab_centre(&src_tab);
    pointer(&root, &mut cx, Pointer::Down, at);
    let centre = dst_rect.origin + point(dst_rect.size.width / 2., dst_rect.size.height / 2.);
    pointer(&root, &mut cx, Pointer::Drag, centre);
    cx.run_until_parked();
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.tab_drop_zone(dst)),
        Some(None),
        "the centre is a move into the group"
    );
    root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace painted");
        let g = f.area.groups.iter().find(|g| g.id == dst).expect("the target group");
        assert_eq!(g.shade, Some(g.rect), "the whole group is shaded for a move");
    });
    pointer(&root, &mut cx, Pointer::Up, centre);
    cx.run_until_parked();
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.groups.ids().len()),
        1,
        "the emptied group closed"
    );
    assert_eq!(tab_titles(&root, &cx, dst).len(), 2, "the tab moved in");
}

/// Esc mid-drag clears the target and the release moves nothing.
#[gpui::test]
fn gui_native_chrome_c_esc_mid_drag_leaves_the_tab(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    run(&root, &mut cx, Command::NewUntitledFile);
    run(&root, &mut cx, Command::SplitRight);
    let (from, to, tab, to_bar) = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace painted");
        let from = f.area.groups.iter().find(|g| g.tabs.len() == 2).expect("both tabs");
        let to = f
            .area
            .groups
            .iter()
            .find(|g| g.id != from.id)
            .expect("the split-off group");
        (from.id, to.id, from.tabs[0].clone(), to.bar)
    });
    let before = (tab_titles(&root, &cx, from), tab_titles(&root, &cx, to));

    pointer(&root, &mut cx, Pointer::Down, tab_centre(&tab));
    let target = bar_start(to_bar);
    pointer(&root, &mut cx, Pointer::Drag, target);
    cx.run_until_parked();
    let drop_of = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| {
            r.frame
                .as_ref()
                .unwrap()
                .area
                .groups
                .iter()
                .find(|g| g.id == to)
                .unwrap()
                .model
                .drop
        })
    };
    assert_eq!(drop_of(&root, &cx), Some(0), "the drag had a target");

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(
        !root.read_with(&cx, |r, _| r.app.tab_drag_info().is_some()),
        "Esc ended the drag"
    );
    assert_eq!(drop_of(&root, &cx), None, "and its insertion line is gone");

    pointer(&root, &mut cx, Pointer::Up, target);
    cx.run_until_parked();
    assert_eq!(tab_titles(&root, &cx, from), before.0, "the tab stayed in its group");
    assert_eq!(tab_titles(&root, &cx, to), before.1, "and the other bar is unchanged");
}

/// A release the window never saw (it happened outside) is ended by the next pointer event with
/// nothing moved.
#[gpui::test]
fn gui_native_chrome_c_a_lost_release_moves_nothing(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    run(&root, &mut cx, Command::NewUntitledFile);
    run(&root, &mut cx, Command::SplitRight);
    let (from, to, tab, to_bar) = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace painted");
        let from = f.area.groups.iter().find(|g| g.tabs.len() == 2).expect("both tabs");
        let to = f
            .area
            .groups
            .iter()
            .find(|g| g.id != from.id)
            .expect("the split-off group");
        (from.id, to.id, from.tabs[0].clone(), to.bar)
    });
    let before = (tab_titles(&root, &cx, from), tab_titles(&root, &cx, to));

    pointer(&root, &mut cx, Pointer::Down, tab_centre(&tab));
    let target = bar_start(to_bar);
    pointer(&root, &mut cx, Pointer::Drag, target);
    cx.run_until_parked();
    let drop_of = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| {
            r.frame
                .as_ref()
                .unwrap()
                .area
                .groups
                .iter()
                .find(|g| g.id == to)
                .unwrap()
                .model
                .drop
        })
    };
    assert_eq!(drop_of(&root, &cx), Some(0), "the drag had a target");

    // No `Up` reaches the window: a plain move back into it ends the drag without a drop.
    cx.simulate_mouse_move(editor_cell(&root, &cx, 2, 2), None, Modifiers::default());
    cx.run_until_parked();
    assert!(
        !root.read_with(&cx, |r, _| r.app.tab_drag_info().is_some()),
        "the next event ended it"
    );
    assert_eq!(drop_of(&root, &cx), None, "the insertion line is gone");
    assert_eq!(tab_titles(&root, &cx, from), before.0, "the tab stayed in its group");
    assert_eq!(tab_titles(&root, &cx, to), before.1, "and the other bar is unchanged");
}

// ---- gui_native_chrome-d: overlays and popups from content models, laid out in pixels ----

/// The palette is sized here: its input field's shaped text starts where the centred box's
/// padding puts it (the model gives the rows, not a rect).
#[gpui::test]
fn gui_native_chrome_d_palette_field_is_pixel_placed(cx: &mut TestAppContext) {
    use crate::field::FieldKey;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    run(&root, &mut cx, Command::ShowCommands);
    type_in(&root, &mut cx, "abc");
    cx.run_until_parked();
    // The painted box is centred at the window's top, the input inside its padding.
    let size = cx.update(|window, _| window.viewport_size());
    let boxed = piece_bounds(&root, &cx, crate::overlay::Piece::Palette);
    let input = piece_bounds(&root, &cx, crate::overlay::Piece::PaletteInput);
    assert_eq!(boxed.origin.y, gpui::px(crate::style::PALETTE_TOP));
    assert!(
        (f32::from(boxed.center().x) - f32::from(size.width / 2.)).abs() < 1.0,
        "centred: {boxed:?} in {size:?}"
    );
    assert!(boxed.contains(&input.origin) && input.origin.x > boxed.origin.x);
    let left = root.read_with(&cx, |r, _| {
        r.fields
            .borrow()
            .iter()
            .find(|g| g.input == FieldKey::Palette)
            .map(|g| g.left)
    });
    let left = left.expect("the palette's field registered its paint");
    // The shaped text starts inside the input row, by its padding.
    assert!(
        left > input.origin.x && left < input.origin.x + gpui::px(crate::style::ROW_PAD + 8.),
        "the field at {left:?}, in {input:?}"
    );
    // The content is the model's: one selected row, the typed text.
    let v = palette_view(&root, &mut cx);
    assert!(v.field.text.ends_with("abc"));
    assert_eq!(v.rows.iter().filter(|r| r.selected).count(), 1);
}

/// The find widget is placed at the content's top right in pixels; a press at its input's left
/// edge maps to the field's byte 0 through the element's own handler.
#[gpui::test]
fn gui_native_chrome_d_find_input_is_pixel_placed(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "alpha beta alpha\n");
    run(&root, &mut cx, Command::OpenFind);
    cx.simulate_keystrokes("a b c");
    cx.run_until_parked();
    let content = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("painted");
        let g = f.area.groups.iter().find(|g| g.model.active_group).expect("a group");
        g.rect
    });
    // The painted box sits at the content's top right.
    let boxed = piece_bounds(&root, &cx, crate::overlay::Piece::Find);
    assert_eq!(boxed.origin.x + boxed.size.width, content.origin.x + content.size.width);
    assert_eq!(boxed.origin.y, content.origin.y + gpui::px(crate::style::FIND_TOP));
    let input = piece_bounds(&root, &cx, crate::overlay::Piece::FindInput(jed::gui::FindField::Find));
    assert!(boxed.contains(&input.origin));
    let left = point(input.origin.x + gpui::px(1.), input.center().y);
    click_at(&mut cx, left);
    assert_eq!(root.read_with(&cx, |r, _| r.app.find.query.cursor), 0);
}

/// A completion list's anchor is the model's `ByteIdx` mapped to its cell, then pixels: a press
/// on the first row's box accepts it.
#[gpui::test]
fn gui_native_chrome_d_completion_box_is_placed_from_its_byte_anchor(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = completing(cx);
    let (anchor, cell, rows, gutter) = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("painted");
        let v = f.popups.completion.as_ref().expect("the list");
        let g = f.area.groups.iter().find(|g| g.id == v.group).expect("its group");
        let m = &f.metrics;
        let a = g.editor_origin + point(m.advance * f32::from(v.cell.0), m.line_height * f32::from(v.cell.1));
        let gutter = f.layouts.get(v.group).expect("the grid").grid.gutter_cols as u16;
        (a, v.cell, v.content.rows.len(), gutter)
    });
    assert_eq!(cell.0, gutter, "the word's first cell, gutter included");
    let line = root.read_with(&cx, |r, _| r.frame.as_ref().expect("painted").metrics.line_height);
    // The painted box starts at the anchor's x, below its row or (flipped) ending above it.
    let boxed = piece_bounds(&root, &cx, crate::overlay::Piece::Completion);
    assert_eq!(boxed.origin.x, anchor.x);
    assert!(
        boxed.origin.y == anchor.y + line || boxed.origin.y + boxed.size.height == anchor.y,
        "{boxed:?} at the anchor {anchor:?}"
    );
    assert!(rows > 0);
    // A press on the box's border is the popup's but no row: nothing is accepted.
    let before = text(&root, &cx);
    // Its top border, and its left border beside a row (the corners are rounded off).
    for at in [
        point(boxed.center().x, boxed.origin.y + gpui::px(0.5)),
        point(boxed.origin.x + gpui::px(0.5), boxed.center().y),
    ] {
        click_at(&mut cx, at);
        assert!(
            root.read_with(&cx, |r, _| r.app.completion.popup.is_some()),
            "a press at {at:?} on {boxed:?} keeps the list open"
        );
    }
    assert_eq!(text(&root, &cx), before, "no row was accepted");
    let at = piece_point(&root, &cx, crate::overlay::Piece::CompletionRow(0));
    // A right press on the box is the popup's: it does not open the editor's menu under it.
    right_click_at(&mut cx, at);
    assert!(root.read_with(&cx, |r, _| r.app.context_menu_view().is_none()));
    assert!(root.read_with(&cx, |r, _| r.app.completion.popup.is_some()));
    click_at(&mut cx, at);
    assert!(
        root.read_with(&cx, |r, _| r.app.completion.popup.is_none()),
        "the row accepted"
    );
}

/// The side panel's width is the GUI's saved pixels (`side_gui_width`, the session's
/// `gui_width`); with none it falls back to the TUI's cell count of the editor font.
#[gpui::test]
fn gui_native_chrome_e_side_panel_width_is_the_saved_pixels(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello");
    root.update(&mut cx, |r, _| r.app.ui.side_gui_width = Some(300));
    root.update(&mut cx, |r, cx| {
        r.app.request_redraw();
        r.turn(cx);
    });
    cx.run_until_parked();
    let s = side_state(&root, &cx);
    assert_eq!(s.layout.width, gpui::px(300.));
    assert_eq!(
        s.layout.cols,
        (300. / f32::from(s.layout.advance)).floor() as u16,
        "the cell equivalent only feeds the row models"
    );
    root.update(&mut cx, |r, _| r.app.ui.side_gui_width = None);
    root.update(&mut cx, |r, cx| {
        r.app.request_redraw();
        r.turn(cx);
    });
    cx.run_until_parked();
    let s = side_state(&root, &cx);
    assert_eq!(s.layout.width, s.layout.advance * 30.);

    // A stored width too wide for the window is clamped when the layout is built, not saved
    // back short: the editor keeps its own minimum room.
    let size = cx.update(|window, _| window.viewport_size());
    root.update(&mut cx, |r, _| r.app.ui.side_gui_width = Some(u16::MAX));
    root.update(&mut cx, |r, cx| {
        r.app.request_redraw();
        r.turn(cx);
    });
    cx.run_until_parked();
    let s = side_state(&root, &cx);
    let room = (size.width - gpui::px(crate::side::ACTIVITY_W) - gpui::px(crate::style::SIDE_MIN_EDITOR_W))
        .max(gpui::px(crate::style::SIDE_MIN_W));
    assert_eq!(s.layout.width, room, "clamped to what is left of the window");
    assert_eq!(root.read_with(&cx, |r, _| r.app.ui.side_gui_width), Some(u16::MAX));
}

/// The terminal area's split dividers are the editor's: a 1 px line with a 4 px grab band, and a
/// drag from inside the band resizes the groups below the border.
#[gpui::test]
fn gui_native_chrome_e_terminal_area_dividers_drag_from_their_grab_band(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_terminal(cx);
    run(&root, &mut cx, Command::SplitRight);
    let (line, grip, before) = root.read_with(&cx, |r, _| {
        let t = r.terminal.as_ref().expect("the terminal area painted");
        let d = t.view.dividers.first().expect("the split's divider");
        (d.line, d.grip, t.view.groups[0].rect.size.width)
    });
    assert_eq!(line.size.width, px(crate::style::SASH_WIDTH), "a 1 px line");
    assert_eq!(grip.size.width, px(crate::style::SASH_GRAB), "a 4 px grab band");
    // A press 2 px right of the line is inside the band; dragging left moves the split.
    let at = point(line.origin.x + px(2.), grip.origin.y + px(30.));
    press(&mut cx, at, 1);
    let to = point(at.x - px(80.), at.y);
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, to);
    cx.run_until_parked();
    let after = root.read_with(&cx, |r, _| {
        let t = r.terminal.as_ref().expect("the terminal area still paints");
        t.view.groups[0].rect.size.width
    });
    assert!(
        after < before - px(30.),
        "the terminal divider followed the pointer: {after:?} from {before:?}"
    );
}

/// A terminal-area tab press arms the same 4 px gate as the editor's: a small shake sends no
/// drop (and no copy), while a move past the threshold lifts the tab.
#[gpui::test]
fn gui_native_chrome_e_terminal_tab_press_has_the_drag_threshold(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_terminal(cx);
    let at = root.read_with(&cx, |r, _| {
        let t = r.terminal.as_ref().expect("the area painted");
        let tab = &t.view.groups[0].tabs[0];
        tab.bounds.origin + point(gpui::px(4.), gpui::px(4.))
    });
    let target = root.update(&mut cx, |r, _| {
        let t = r.terminal.clone().expect("the area painted");
        crate::terminal::target(&mut r.app, &t, at)
    });
    assert!(
        matches!(target, jed::gui::MouseTarget::Tab(..)),
        "the press lands on the terminal tab: {target:?}"
    );
    press(&mut cx, at, 1);
    assert!(
        root.read_with(&cx, |r, _| r.app.tab_drag_info().is_some()),
        "the press armed the core's drag"
    );
    let nudge = at + point(gpui::px(2.), gpui::px(0.));
    cx.simulate_mouse_move(nudge, gpui::MouseButton::Left, Modifiers::default());
    assert!(
        !root.read_with(&cx, |r, _| r.tab_lifted()),
        "a 2 px shake is not a drag"
    );
    release(&mut cx, nudge);
    cx.run_until_parked();
    // A move past the threshold lifts the copy (the drag then resolves to the core's TabDrop).
    press(&mut cx, at, 1);
    let past = at + point(gpui::px(6.), gpui::px(0.));
    cx.simulate_mouse_move(past, gpui::MouseButton::Left, Modifiers::default());
    assert!(
        root.read_with(&cx, |r, _| r.tab_lifted()),
        "past 4 px the tab is dragged"
    );
    release(&mut cx, past);
}

/// A file deleted on disk keeps its tab, labelled "name (deleted)" (the TUI's tab bar does the
/// same), in `tab.deleted`'s colour.
#[gpui::test]
fn gui_native_chrome_e_a_deleted_file_tab_says_so(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, dir) = open(cx, "hello\n");
    std::fs::remove_file(dir.path().join("a.txt")).unwrap();
    root.update(&mut cx, |r, _| r.app.check_files_now());
    until(&root, &mut cx, |a| a.active_buffer().is_some_and(|b| b.deleted));
    let tab = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace has painted");
        f.area
            .groups
            .iter()
            .find(|g| g.model.active_group)
            .expect("the focused group")
            .tabs[0]
            .clone()
    });
    assert!(tab.deleted);
    assert!(tab.label.ends_with(" (deleted)"), "{:?}", tab.label);
}

// ---- Review fixes (groups, dividers, tab bars, tab dragging): real pointer events at the painted
// pixels; the tab bar's sizes, its scroll bar thumb, the drop gap's midpoint rule, the drop shade's
// easing, the terminal border's grab band and the drag's cancel paths. ----

/// The focused group's laid-out geometry.
fn focused_group(root: &Entity<Root>, cx: &VisualTestContext) -> crate::editor::GroupGeom {
    root.read_with(cx, |r, _| {
        r.frame
            .as_ref()
            .expect("the workspace painted")
            .area
            .groups
            .iter()
            .find(|g| g.model.active_group)
            .expect("a focused group")
            .clone()
    })
}

/// A move with the left button held, as gpui delivers it during a drag.
fn drag_to(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, gpui::MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

/// A move with no button held.
fn hover_at(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.run_until_parked();
}

/// A point inside the status bar (the window's last row), a non-target for a tab drop.
fn status_point(root: &Entity<Root>, cx: &VisualTestContext) -> Point<Pixels> {
    root.read_with(cx, |r, _| {
        let s = r.status.as_ref().expect("the status bar painted");
        s.origin + point(gpui::px(60.), s.metrics.line_height / 2.)
    })
}

/// The tab bar's sizes come from the style table, whatever the editor font: its height, the close
/// button's box and the padding right of it stay put when `font_size` changes the cell.
#[gpui::test]
fn gui_native_chrome_fix_tab_sizes_are_independent_of_the_editor_font(cx: &mut TestAppContext) {
    use crate::style::{TAB_CLOSE, TAB_HEIGHT, TAB_PAD};
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    let mut cells = Vec::new();
    for size in [10.0, 24.0] {
        root.update_in(&mut cx, |r, _, cx| {
            r.app.settings.font_size = size;
            r.app.request_redraw();
            r.turn(cx);
        });
        cx.run_until_parked();
        let (g, line_height) = root.read_with(&cx, |r, _| {
            let f = r.frame.as_ref().expect("the workspace painted");
            (f.area.groups[0].clone(), f.metrics.line_height)
        });
        cells.push(line_height);
        assert_eq!(g.bar.size.height, px(TAB_HEIGHT), "the bar's height at {size} pt");
        assert_eq!(
            g.rect.origin.y,
            g.bar.origin.y + px(TAB_HEIGHT),
            "the rows start below it"
        );
        let tab = g.tabs.iter().find(|t| t.active).expect("the active tab");
        let close = tab.close.expect("the active, clean tab shows its close button");
        assert_eq!(close.size, gpui::size(px(TAB_CLOSE), px(TAB_CLOSE)), "at {size} pt");
        assert_eq!(
            close.origin.x + close.size.width + px(TAB_PAD),
            tab.bounds.origin.x + tab.bounds.size.width,
            "the tab's right padding at {size} pt"
        );
        assert_eq!(
            close.origin.y - g.bar.origin.y,
            (px(TAB_HEIGHT) - px(TAB_CLOSE)) / 2.,
            "the button is centred in the bar at {size} pt"
        );
    }
    assert_ne!(cells[0], cells[1], "the editor's cell did change");
}

/// A dirty active tab shows its dot, not the close button, until the pointer is on it.
#[gpui::test]
fn gui_native_chrome_fix_a_dirty_active_tab_shows_its_dot_until_hovered(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    let clean = focused_group(&root, &cx);
    assert!(
        clean.tabs[0].close.is_some(),
        "a clean active tab shows its close button"
    );
    type_in(&root, &mut cx, "x");
    let g = focused_group(&root, &cx);
    let tab = g.tabs[0].clone();
    assert!(tab.active && tab.dirty, "the typed-in tab is active and dirty");
    assert!(tab.close.is_none(), "its dot takes the close button's place");
    hover_at(&mut cx, tab.button.origin + point(px(4.), px(4.)));
    let hovered = focused_group(&root, &cx).tabs[0].clone();
    assert_eq!(hovered.close, Some(tab.button), "hovered, it shows the close button");
}

/// Hovering a bar whose tabs overflow lays its scroll bar thumb out: the bar's share of the strip
/// wide (not a sliver), as far along as the strip is scrolled.
#[gpui::test]
fn gui_native_chrome_fix_the_strip_thumb_follows_the_scroll(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    root.update_in(&mut cx, |r, _, cx| {
        for _ in 0..40 {
            r.app.run_command(Command::NewUntitledFile);
        }
        r.turn(cx);
    });
    cx.run_until_parked();
    let off_bar = editor_cell(&root, &cx, 2, 2);
    hover_at(&mut cx, off_bar);
    assert!(focused_group(&root, &cx).thumb.is_none(), "no thumb off the bar");
    let bar = focused_group(&root, &cx).bar;
    let over = bar.origin + point(px(4.), bar.size.height / 2.);
    hover_at(&mut cx, over);
    let check = |g: &crate::editor::GroupGeom| {
        let thumb = g.thumb.expect("hovering an overflowing bar shows the thumb");
        let bar_w = f32::from(g.bar.size.width);
        let width = (bar_w * bar_w / (g.max_scroll + bar_w)).max(crate::style::TAB_SCROLLBAR_MIN_THUMB);
        assert!(
            (f32::from(thumb.size.width) - width).abs() < 0.01,
            "the thumb is the bar's share of the strip: {thumb:?}"
        );
        assert!(width > 4. * crate::style::TAB_SCROLLBAR, "a real thumb, not a sliver");
        let x = f32::from(g.bar.origin.x) + g.scroll / g.max_scroll * (bar_w - width);
        assert!(
            (f32::from(thumb.origin.x) - x).abs() < 0.01,
            "the thumb sits as far along as the strip is scrolled: {thumb:?}, scroll {} of {}",
            g.scroll,
            g.max_scroll
        );
        assert_eq!(
            thumb.origin.y + thumb.size.height,
            g.bar.origin.y + g.bar.size.height - px(crate::style::TAB_SCROLLBAR_INSET),
            "at the bar's bottom edge"
        );
        thumb.origin.x
    };
    let g = focused_group(&root, &cx);
    assert!(g.max_scroll > 0., "the tabs overflow");
    let at_first = check(&g);
    // The wheel moves the strip; the thumb follows it.
    cx.simulate_event(gpui::ScrollEvent {
        position: over,
        delta: gpui::ScrollDelta::Lines(point(0., 3.)),
        ..Default::default()
    });
    cx.run_until_parked();
    let g = focused_group(&root, &cx);
    let moved = check(&g);
    assert_ne!(moved, at_first, "the thumb moved with the strip");
}

/// Dragging a tab within its own bar: the gap is decided by each tab's midpoint (just left of one
/// is before it, just right after it), the bar's empty end is after the last tab, and the release
/// reorders the tab there.
#[gpui::test]
fn gui_native_chrome_fix_a_drag_within_its_bar_reorders_by_midpoints(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    run(&root, &mut cx, Command::NewUntitledFile);
    run(&root, &mut cx, Command::NewUntitledFile);
    let g = focused_group(&root, &cx);
    let id = g.id;
    let titles = tab_titles(&root, &cx, id);
    assert_eq!(g.tabs.len(), 3);
    let drop = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| r.frame.as_ref().unwrap().area.group(id).unwrap().model.drop)
    };
    let mid = |t: &crate::editor::TabGeom| (t.x0 + t.x1) / 2.;
    let y = g.bar.origin.y + g.bar.size.height / 2.;

    press(&mut cx, tab_centre(&g.tabs[0]), 1);
    cx.run_until_parked();
    let third = &g.tabs[2];
    drag_to(&mut cx, point(mid(third) - px(1.), y));
    assert_eq!(
        drop(&root, &cx),
        Some(2),
        "just left of the third tab's midpoint: before it"
    );
    drag_to(&mut cx, point(mid(third) + px(1.), y));
    assert_eq!(drop(&root, &cx), Some(3), "just right of it: after it");
    let second = &g.tabs[1];
    drag_to(&mut cx, point(mid(second) + px(1.), y));
    assert_eq!(
        drop(&root, &cx),
        Some(2),
        "just right of the second's midpoint: after it"
    );
    release(&mut cx, point(mid(second) + px(1.), y));
    cx.run_until_parked();
    assert_eq!(
        tab_titles(&root, &cx, id),
        vec![titles[1].clone(), titles[0].clone(), titles[2].clone()],
        "the first tab moved past the second"
    );

    // Over the bar's empty end: after the last tab.
    let g = focused_group(&root, &cx);
    press(&mut cx, tab_centre(&g.tabs[0]), 1);
    cx.run_until_parked();
    let end = point(g.bar.origin.x + g.bar.size.width - px(8.), y);
    assert!(end.x > g.tabs[2].x1, "the bar has an empty end");
    drag_to(&mut cx, end);
    assert_eq!(drop(&root, &cx), Some(3), "the empty end is after the last tab");
    release(&mut cx, end);
    cx.run_until_parked();
    assert_eq!(
        tab_titles(&root, &cx, id),
        vec![titles[0].clone(), titles[2].clone(), titles[1].clone()],
        "the dragged tab is now the last"
    );
}

/// The content overlay eases between zones over `style::DROP_ANIM_MS`: it appears in place, and a
/// move to another zone starts from where it was, is between the two halfway through, and lands
/// on the new zone once the time is up.
#[gpui::test]
fn gui_native_chrome_fix_the_drop_shade_eases_between_zones(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    run(&root, &mut cx, Command::NewUntitledFile);
    let g = focused_group(&root, &cx);
    let (id, rect) = (g.id, g.rect);
    let shade = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| r.frame.as_ref().unwrap().area.group(id).unwrap().shade)
    };
    let redraw = |root: &Entity<Root>, cx: &mut VisualTestContext| {
        root.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    };
    press(&mut cx, tab_centre(&g.tabs[1]), 1);
    cx.run_until_parked();
    let left = rect.origin + point(rect.size.width * 0.1, rect.size.height / 2.);
    drag_to(&mut cx, left);
    let half = crate::editor::drop_shade(rect, Some(jed::gui::DropSide::Left));
    assert_eq!(shade(&root, &cx), Some(half), "the first zone appears in place");

    let centre = rect.origin + point(rect.size.width / 2., rect.size.height / 2.);
    drag_to(&mut cx, centre);
    assert_eq!(shade(&root, &cx), Some(half), "the move starts from the old zone");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(crate::style::DROP_ANIM_MS / 2));
    redraw(&root, &mut cx);
    let mid = shade(&root, &cx).expect("still shaded");
    assert!(
        mid.size.width > half.size.width && mid.size.width < rect.size.width,
        "halfway, the shade is between the half and the whole: {mid:?}"
    );
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(crate::style::DROP_ANIM_MS));
    redraw(&root, &mut cx);
    assert_eq!(shade(&root, &cx), Some(rect), "then it covers the whole group");
    release(&mut cx, centre);
    cx.run_until_parked();
    assert_eq!(shade(&root, &cx), None, "the drop clears it");
}

/// The terminal area's border drags from a 4 px band centred on its 1 px line: a press just above
/// the line (in the element above it) starts the drag, and the area's height follows the pointer
/// down to the status bar's row.
#[gpui::test]
fn gui_native_chrome_fix_the_terminal_border_drags_from_its_grab_band(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_terminal(cx);
    let (bounds, border, line_height) = root.read_with(&cx, |r, _| {
        let t = r.terminal.as_ref().expect("the terminal area painted");
        (t.bounds, t.border, t.metrics.line_height)
    });
    assert_eq!(border.size.height, px(crate::style::SASH_GRAB), "a 4 px band");
    assert!(
        border.origin.y < bounds.origin.y && border.origin.y + border.size.height > bounds.origin.y + px(1.),
        "centred on the 1 px line: {border:?} at {:?}",
        bounds.origin.y
    );
    // Just above the line: the editor element's pixels, the border's band.
    let at = point(bounds.origin.x + px(80.), bounds.origin.y - px(1.));
    hover_at(&mut cx, at);
    assert_eq!(
        root.read_with(&cx, |r, _| r.pointer),
        jed::gui::Pointer::RowResize,
        "the band shows the resize pointer"
    );
    let before = root.read_with(&cx, |r, _| r.app.ui.terminal_height);
    press(&mut cx, at, 1);
    cx.run_until_parked();
    assert!(
        root.read_with(&cx, |r, _| matches!(
            r.app.dragging(),
            Some(jed::gui::Drag::TerminalBorder)
        )),
        "the press started the border drag"
    );
    let to = point(at.x, at.y - line_height * 3.);
    drag_to(&mut cx, to);
    release(&mut cx, to);
    cx.run_until_parked();
    let (height, origin_y) = root.read_with(&cx, |r, _| {
        (r.app.ui.terminal_height, r.frame.as_ref().unwrap().origin.y)
    });
    let rows = cx.update(|window, _| (window.viewport_size().height / line_height).floor() as u16);
    let row = ((to.y - origin_y) / line_height).floor() as u16;
    assert_eq!(
        height,
        rows - 1 - row,
        "the rows from the pointer's down to the status bar's (the window's last row)"
    );
    assert!(height > before, "the area grew: {height} from {before}");
}

/// A tab drag whose release went unseen ends at the next move with no button, wherever it is: here
/// over the status bar, outside the editor element.
#[gpui::test]
fn gui_native_chrome_fix_a_lost_release_ends_over_the_status_bar(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    run(&root, &mut cx, Command::NewUntitledFile);
    let g = focused_group(&root, &cx);
    let before = tab_titles(&root, &cx, g.id);
    press(&mut cx, tab_centre(&g.tabs[0]), 1);
    cx.run_until_parked();
    drag_to(&mut cx, tab_centre(&g.tabs[1]) + point(px(30.), px(0.)));
    assert!(
        root.read_with(&cx, |r, _| r.tab_lifted()),
        "the copy follows the pointer"
    );
    let status = status_point(&root, &cx);
    hover_at(&mut cx, status);
    assert!(!root.read_with(&cx, |r, _| r.tab_pressed()), "the copy is gone");
    assert!(
        root.read_with(&cx, |r, _| r.app.tab_drag_info().is_none()),
        "and the core's drag ended"
    );
    assert_eq!(tab_titles(&root, &cx, g.id), before, "nothing moved");
}

/// A release over something that isn't a drop target (the status bar, the side panel) cancels the
/// drag: the tab stays where it was, though the pointer had passed over a target.
#[gpui::test]
fn gui_native_chrome_fix_a_release_over_a_non_target_cancels(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "one");
    run(&root, &mut cx, Command::NewUntitledFile);
    run(&root, &mut cx, Command::SplitRight);
    let (from, to, to_bar) = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace painted");
        let from = f.area.groups.iter().find(|g| g.tabs.len() == 2).expect("both tabs");
        let to = f.area.groups.iter().find(|g| g.id != from.id).expect("the other group");
        (from.clone(), to.id, to.bar)
    });
    let before = (tab_titles(&root, &cx, from.id), tab_titles(&root, &cx, to));
    let side = row_point(&root, &cx, 0);
    for outside in [status_point(&root, &cx), side] {
        press(&mut cx, tab_centre(&from.tabs[0]), 1);
        cx.run_until_parked();
        drag_to(&mut cx, bar_start(to_bar));
        assert!(
            root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().area.group(to).unwrap().model.drop)
                .is_some(),
            "the other bar was a target"
        );
        drag_to(&mut cx, outside);
        release(&mut cx, outside);
        cx.run_until_parked();
        assert!(
            root.read_with(&cx, |r, _| r.app.tab_drag_info().is_none()),
            "the drag ended"
        );
        assert!(!root.read_with(&cx, |r, _| r.tab_pressed()), "and its copy");
        assert_eq!(
            (tab_titles(&root, &cx, from.id), tab_titles(&root, &cx, to)),
            before,
            "a release at {outside:?} moved nothing"
        );
    }
}

/// The hidden terminal area's strip is hit in the pixels its shade is painted at: the column's
/// bottom band above the status bar. A shell tab dragged just inside its top edge targets it (and
/// the release docks the shell there); just above it, it doesn't.
#[gpui::test]
fn gui_native_chrome_fix_the_hidden_terminal_strip_is_hit_in_pixels(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_shell(cx);
    let (band, origin_x, status_y) = root.read_with(&cx, |r, _| {
        (
            r.terminal_strip.expect("the hidden area's strip"),
            r.frame.as_ref().unwrap().origin.x,
            r.status.as_ref().unwrap().origin.y,
        )
    });
    assert_eq!(band.origin.x, origin_x, "across the editor's column");
    assert_eq!(band.origin.y + band.size.height, status_y, "down to the status bar");
    let g = focused_group(&root, &cx);
    let shell = g
        .tabs
        .iter()
        .find(|t| t.kind == jed::gui::TabKind::Shell)
        .expect("the shell tab")
        .clone();
    press(&mut cx, tab_centre(&shell), 1);
    cx.run_until_parked();
    let x = band.origin.x + px(60.);
    drag_to(&mut cx, point(x, band.origin.y - px(1.)));
    assert!(
        root.read_with(&cx, |r, _| r
            .app
            .terminal_strip_shade(r.app.screen.0, r.app.screen.1 - 1))
            .is_none(),
        "just above the band is not the strip"
    );
    let inside = point(x, band.origin.y + px(1.));
    drag_to(&mut cx, inside);
    assert!(
        root.read_with(&cx, |r, _| r
            .app
            .terminal_strip_shade(r.app.screen.0, r.app.screen.1 - 1))
            .is_some(),
        "just inside its top edge is"
    );
    release(&mut cx, inside);
    cx.run_until_parked();
    assert!(root.read_with(&cx, |r, _| r.app.ui.terminal_visible), "the area shows");
    assert!(
        root.read_with(&cx, |r, _| r.app.terminals.active_group().active_shell().is_some()),
        "with the shell in it"
    );
}

// ---- review fixes (overlays): placement from the boxes' own sizes, real presses at painted
// pieces, the hover wrapped in pixel rows ----

/// The find widget pads the editor only while it is scrolled to the top (as the TUI's
/// `find_rows::pad`): scrolled down, the rows start at the content's top and the widget floats
/// over the text.
#[gpui::test]
fn gui_overlays_find_pads_only_at_the_top(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &"word\n".repeat(200));
    let rows_top = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| {
            let f = r.frame.as_ref().expect("the workspace has painted");
            let g = f.area.groups.iter().find(|g| g.model.active_group).expect("a group");
            (g.editor_origin.y, g.rect.origin.y)
        })
    };
    run(&root, &mut cx, Command::OpenFind);
    cx.run_until_parked();
    let (rows, content) = rows_top(&root, &cx);
    assert!(rows > content, "at the top the rows start below the widget");
    let at = editor_cell(&root, &cx, 10, 10);
    for _ in 0..3 {
        wheel_at(&mut cx, at, true);
    }
    assert!(
        root.update(&mut cx, |r, _| r.app.active_mut().map_or(0, |(_, v)| v.top_line())) > 0,
        "scrolled down"
    );
    let (rows, content) = rows_top(&root, &cx);
    assert_eq!(rows, content, "scrolled down, the rows are not padded");
    assert!(
        root.read_with(&cx, |r, _| r.app.find_view().is_some()),
        "the widget is still open"
    );
}

/// The cheat sheet asks for as many columns as its own box holds (at most `CHEAT_W` wide), not
/// as many as the editor area would: every column it lays out lies inside the painted box.
#[gpui::test]
fn gui_overlays_cheat_sheet_columns_fit_its_box(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    cx.simulate_resize(gpui::size(gpui::px(1800.), gpui::px(700.)));
    cx.run_until_parked();
    run(&root, &mut cx, Command::CheatSheet);
    let editor = editor_area(&root, &cx);
    let boxed = piece_bounds(&root, &cx, crate::overlay::Piece::Cheat);
    assert!(
        editor.size.width > boxed.size.width * 1.5,
        "the editor is much wider than the box: {editor:?} {boxed:?}"
    );
    let columns = cheat_view(&root, &mut cx).columns.len();
    let inner = boxed.size.width - gpui::px(2. * (crate::style::BOX_PAD + crate::style::BOX_BORDER));
    let needed = gpui::px(crate::style::CHEAT_COL_W) * columns as f32
        + gpui::px(crate::style::CHEAT_COL_GAP) * columns.saturating_sub(1) as f32;
    assert!(columns >= 1);
    assert!(
        needed <= inner,
        "{columns} columns need {needed:?}, the box holds {inner:?}"
    );
}

/// The palette asks for as many rows as the window holds: in a short window its painted box ends
/// inside the window.
#[gpui::test]
fn gui_overlays_palette_rows_fit_a_short_window(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(220.)));
    cx.run_until_parked();
    run(&root, &mut cx, Command::ShowCommands);
    let v = palette_view(&root, &mut cx);
    assert!(
        !v.rows.is_empty() && v.rows.len() < usize::from(jed::gui::PALETTE_ROWS),
        "fewer rows than a tall window shows: {}",
        v.rows.len()
    );
    let size = cx.update(|window, _| window.viewport_size());
    let boxed = piece_bounds(&root, &cx, crate::overlay::Piece::Palette);
    assert!(
        boxed.origin.y + boxed.size.height <= size.height,
        "the box {boxed:?} ends inside the window {size:?}"
    );
    // Its last row is painted, and a real press on it runs it.
    let last = v.rows.last().unwrap().index;
    let row = piece_bounds(&root, &cx, crate::overlay::Piece::PaletteRow(last));
    assert!(boxed.contains(&row.center()), "the last row is inside the box");
}

/// The popups' painted heights count their "…" rows and row gaps, so a box placed below or above
/// its anchor ends where the placement expects.
#[gpui::test]
fn gui_overlays_popup_heights_count_their_marks(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = completing(cx);
    // Scrolled, the list cuts rows above and below.
    let at = piece_point(&root, &cx, crate::overlay::Piece::CompletionRow(0));
    wheel_at(&mut cx, at, true);
    let v = layout(&root, &cx).popups.completion.clone().expect("still open");
    assert!(v.content.more_above && v.content.more_below, "both ends are cut");
    let marks = 2;
    let boxed = piece_bounds(&root, &cx, crate::overlay::Piece::Completion);
    assert_eq!(
        boxed.size.height,
        crate::overlay::box_height(v.content.rows.len() + marks, crate::style::LIST_ROW_GAP),
        "the painted box is the height placed"
    );
    // The last row's bottom is inside the box, above its padding.
    let last = piece_bounds(
        &root,
        &cx,
        crate::overlay::Piece::CompletionRow(v.content.top + v.content.rows.len() - 1),
    );
    assert!(last.origin.y + last.size.height <= boxed.origin.y + boxed.size.height);
}

/// A long hover paragraph wraps in pixels and the hover scrolls by the wrapped rows: one logical
/// line shows `MAX_HEIGHT` rows, and the wheel reaches its last row.
#[gpui::test]
fn gui_overlays_hover_scrolls_by_wrapped_rows(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &"word\n".repeat(40));
    for _ in 0..20 {
        run(
            &root,
            &mut cx,
            Command::Move {
                motion: Motion::Down,
                select: false,
            },
        );
    }
    let paragraph = "lorem ipsum dolor sit amet consectetur ".repeat(60);
    root.update(&mut cx, |r, cx| {
        r.app.demo_hover_text(std::slice::from_ref(&paragraph));
        r.turn(cx);
    });
    cx.run_until_parked();
    let v = layout(&root, &cx).popups.hover.clone().expect("the hover is laid out");
    assert_eq!(v.content.lines.len(), 1, "one logical line");
    assert_eq!(v.content.rows, 14, "wrapped into more rows than the hover shows");
    assert!(v.content.more_below && !v.content.more_above);
    let boxed = piece_bounds(&root, &cx, crate::overlay::Piece::Hover);
    assert_eq!(boxed.size.height, crate::overlay::box_height(14 + 1, 0.));
    // The wheel scrolls through the wrapped rows to the last.
    for _ in 0..40 {
        let v = layout(&root, &cx).popups.hover.clone().expect("still open");
        if !v.content.more_below {
            break;
        }
        wheel_at(&mut cx, boxed.center(), true);
    }
    let v = layout(&root, &cx).popups.hover.clone().expect("still open");
    assert!(!v.content.more_below && v.content.more_above, "scrolled to the end");
    assert!(
        v.content.skip > 0,
        "inside the paragraph: {} rows above",
        v.content.skip
    );
    assert_eq!(v.content.lines.len(), 1);
}

/// A hover over the find widget takes the presses where they overlap: a press on a toggle's
/// pixels under the hover leaves the option alone and the hover open.
#[gpui::test]
fn gui_overlays_a_hover_over_the_find_widget_takes_its_presses(cx: &mut TestAppContext) {
    use crate::overlay::Piece;
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &"word word word\n".repeat(200));
    cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(600.)));
    cx.run_until_parked();
    run(&root, &mut cx, Command::OpenFind);
    cx.run_until_parked();
    // Scrolled down, the widget floats over the first rows; the cursor goes to the top row.
    let at = editor_cell(&root, &cx, 10, 10);
    for _ in 0..3 {
        wheel_at(&mut cx, at, true);
    }
    let gutter = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().unwrap();
        let g = f.area.groups.iter().find(|g| g.model.active_group).unwrap();
        f.layouts.get(g.id).unwrap().grid.gutter_cols as u16
    });
    let top_row = editor_cell(&root, &cx, gutter, 0);
    click_at(&mut cx, top_row);
    root.update(&mut cx, |r, cx| {
        r.app.demo_hover(5);
        r.turn(cx);
    });
    cx.run_until_parked();
    let toggle = piece_point(&root, &cx, Piece::FindToggle(0));
    let hover = piece_bounds(&root, &cx, Piece::Hover);
    assert!(
        hover.contains(&toggle),
        "the hover {hover:?} covers the toggle at {toggle:?}"
    );
    let before = root.read_with(&cx, |r, _| r.app.find_options.case_sensitive);
    click_at(&mut cx, toggle);
    assert_eq!(
        root.read_with(&cx, |r, _| r.app.find_options.case_sensitive),
        before,
        "the toggle under the hover was not pressed"
    );
    assert!(
        root.read_with(&cx, |r, _| r.app.hover.popup.is_some()),
        "the press went to the hover, which stays open"
    );
}

/// A mouse-rest hover stays open while the pointer moves over it (the popup's own element is the
/// target under it), and a move that changes nothing runs no turn; a move onto other text
/// closes it.
#[gpui::test]
fn gui_overlays_a_mouse_hover_stays_open_under_the_pointer(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &"word word word\n".repeat(40));
    root.update(&mut cx, |r, cx| {
        r.app.demo_hover(5);
        r.app.hover.popup.as_mut().unwrap().mouse = true;
        r.turn(cx);
    });
    cx.run_until_parked();
    let hover = piece_bounds(&root, &cx, crate::overlay::Piece::Hover);
    cx.simulate_mouse_move(hover.center(), None, Modifiers::default());
    cx.run_until_parked();
    assert!(
        root.read_with(&cx, |r, _| r.app.hover.popup.is_some()),
        "open while the pointer is over it"
    );
    let turns = root.read_with(&cx, |r, _| r.turns);
    cx.simulate_mouse_move(
        hover.center() + point(gpui::px(1.), gpui::px(0.)),
        None,
        Modifiers::default(),
    );
    cx.run_until_parked();
    assert_eq!(
        root.read_with(&cx, |r, _| r.turns),
        turns,
        "a move that changed nothing ran no turn"
    );
    assert!(root.read_with(&cx, |r, _| r.app.hover.popup.is_some()));
    // Onto text away from the hover's anchor and its box: it closes.
    let away = editor_cell(&root, &cx, 12, 30);
    assert!(!hover.contains(&away));
    cx.simulate_mouse_move(away, None, Modifiers::default());
    cx.run_until_parked();
    assert!(
        root.read_with(&cx, |r, _| r.app.hover.popup.is_none()),
        "moving onto other text closes a mouse hover"
    );
}

/// The tab tooltip stays in the window: a long path under a tab near the right edge is moved
/// left rather than cut off.
#[gpui::test]
fn gui_overlays_the_tab_tooltip_stays_in_the_window(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let dir = tempfile::tempdir().unwrap();
    let deep = dir.path().join("long_directory_one").join("long_directory_two");
    std::fs::create_dir_all(&deep).unwrap();
    let file = deep.join("file.txt");
    std::fs::write(&file, "hello\n").unwrap();
    let (root, mut cx) = open_dir(cx, dir.path(), &file);
    cx.simulate_resize(gpui::size(gpui::px(560.), gpui::px(400.)));
    cx.run_until_parked();
    let tab = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().unwrap();
        f.area.groups.iter().find(|g| g.model.active_group).unwrap().tabs[0].bounds
    });
    cx.simulate_mouse_move(tab.center(), None, Modifiers::default());
    cx.run_until_parked();
    until(&root, &mut cx, |a| a.tab_tip.shown.is_some());
    cx.run_until_parked();
    let size = cx.update(|window, _| window.viewport_size());
    let tip = piece_bounds(&root, &cx, crate::overlay::Piece::TabTip);
    assert!(
        tab.origin.x + tip.size.width > size.width,
        "from the tab's left the tip {tip:?} would leave the window {size:?}"
    );
    assert!(
        tip.origin.x >= gpui::px(0.) && tip.origin.x + tip.size.width <= size.width,
        "the tip {tip:?} is inside the window {size:?}"
    );
}

// ---- Review fixes (core): the Code Review panel's submit buttons flow in pixels ----

/// In a panel at its narrowest the GUI flows PENDING's submit buttons onto as many rows as its
/// pixels need and the core keeps those rows: all three are inside the panel and each takes its
/// press (here every submit refuses, the local HEAD not being the merge request's).
#[gpui::test]
fn review_fixes_core_narrow_review_panel_keeps_every_submit_button_visible(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = reviewed(cx, 1, 0, 1);
    root.update(&mut cx, |r, cx| {
        r.app.ui.side_gui_width = Some(crate::style::SIDE_MIN_W as u16);
        r.app.request_redraw();
        r.turn(cx);
    });
    cx.run_until_parked();
    let s = side_state(&root, &cx);
    let (left, right) = (s.layout.left, s.layout.left + s.layout.width);
    let flow = cx.update(|window, _| crate::side_review::button_flow(window, s.layout.width));
    assert!(flow.len() > 1, "the narrowest panel needs more than one row: {flow:?}");
    let review = root.update(&mut cx, |r, _| r.app.side_review(s.layout.rows, flow.len()));
    let pending = review.pending.as_ref().expect("the PENDING section is shown");
    assert_eq!(pending.buttons.len(), 3);
    assert_eq!(
        pending.button_rows,
        flow.len(),
        "the core keeps every row the GUI flowed"
    );
    // Under PENDING's divider and header, a row per flowed row.
    let first = review.pending_first() + 2;
    let mut bounds = Vec::new();
    for (k, row) in flow.iter().enumerate() {
        for b in row {
            assert!(
                left + b.x + b.width <= right,
                "button {} is inside the panel: {b:?} in {left:?}..{right:?}",
                b.index
            );
            let y = s.layout.body_top + gpui::px(ROW_H * ((first + k) as f32 + 0.5));
            bounds.push((b.index, point(left + b.x + b.width / 2., y)));
        }
    }
    bounds.sort_by_key(|(i, _)| *i);
    assert_eq!(bounds.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 1, 2]);
    assert!(
        bounds[2].1.y > bounds[0].1.y,
        "the narrow panel wraps Request Changes onto a row of its own: {bounds:?}"
    );
    // Each painted where it was flowed: its press runs its own submit command.
    for (_, at) in bounds {
        root.update(&mut cx, |r, _| r.app.message = None);
        click_at(&mut cx, at);
        let message = root.read_with(&cx, |r, _| r.app.message.as_ref().map(|m| m.text.clone()));
        assert!(
            message.as_deref().is_some_and(|m| m.starts_with("Can't submit")),
            "the press ran its submit command: {message:?}"
        );
    }
}

/// The terminal area's border row is the frontend's pixels: a press on its 1 px line arms the
/// border drag, and dragging it up grows the area.
#[gpui::test]
fn review_fixes_core_the_terminal_border_drags_from_its_line(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_terminal(cx);
    let (origin, line) = root.read_with(&cx, |r, _| {
        let t = r.terminal.as_ref().expect("the terminal area painted");
        (t.bounds.origin, t.metrics.line_height)
    });
    let before = root.read_with(&cx, |r, _| r.app.ui.terminal_height);
    let at = origin + point(gpui::px(40.), gpui::px(0.5));
    press(&mut cx, at, 1);
    let to = at - point(gpui::px(0.), line * 3.);
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, to);
    cx.run_until_parked();
    let after = root.read_with(&cx, |r, _| r.app.ui.terminal_height);
    assert!(
        after > before,
        "the border followed the pointer up: {before} -> {after}"
    );
}

/// Each find toggle's pixels flip its own option, and a press in the gap between two toggles
/// flips none.
#[gpui::test]
fn review_fixes_core_each_find_toggle_and_the_gaps_take_their_own_presses(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "alpha beta alpha\n");
    run(&root, &mut cx, Command::OpenFind);
    cx.simulate_keystrokes("a l p h a");
    cx.run_until_parked();
    let (area, group_y, count, toggles) = root.read_with(&cx, |r, _| {
        let g = r
            .frame
            .as_ref()
            .expect("the workspace has painted")
            .area
            .groups
            .iter()
            .find(|g| g.model.active_group)
            .expect("a focused group");
        let v = r.app.find_view().expect("the widget is open");
        (
            gpui::Bounds::new(g.rect.origin, g.rect.size),
            g.rect.origin.y,
            v.count,
            v.toggles.len(),
        )
    });
    assert_eq!(toggles, 3);
    // As `gui_h_the_find_widget_pads_the_editor_and_takes_toggle_and_input_presses`: from the
    // right, padding, the count, then 22 px toggles 4 px apart.
    let ui = cx.update(|window, _| crate::overlay::Ui::of(window));
    let run = gpui::TextRun {
        len: count.len(),
        font: ui.font.clone(),
        color: gpui::Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let count_w = cx
        .update(|window, _| {
            window
                .text_system()
                .shape_line(gpui::SharedString::from(count.clone()), ui.size, &[run], None)
                .width()
        })
        .max(gpui::px(60.));
    let first = area.origin.x + area.size.width
        - gpui::px(crate::style::BOX_PAD + 4. - 11.)
        - count_w
        - gpui::px((toggles * 22 + (toggles - 1) * 4) as f32);
    let y = group_y + gpui::px(crate::style::FIND_TOP + crate::style::BOX_PAD + crate::style::UI_ROW_H / 2.);
    let opts = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| {
            let o = r.app.find_options;
            [o.case_sensitive, o.whole_word, o.regex]
        })
    };
    for (i, want) in [[true, false, false], [true, true, false], [true, true, true]]
        .iter()
        .enumerate()
    {
        click_at(&mut cx, point(first + gpui::px(26. * i as f32), y));
        assert_eq!(opts(&root, &cx), *want, "a press on toggle {i}");
    }
    // The 4 px gap after the first toggle (its centre is 11 px into its 22).
    click_at(&mut cx, point(first + gpui::px(13.), y));
    assert_eq!(opts(&root, &cx), [true, true, true], "the gap is no toggle's");
}

/// A press on the banner's message, beside its buttons, runs none of them.
#[gpui::test]
fn review_fixes_core_a_press_beside_the_banners_buttons_runs_nothing(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_conflict(cx);
    let at = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().expect("the workspace has painted");
        let g = f
            .area
            .groups
            .iter()
            .find(|g| g.banner_view.is_some())
            .expect("the banner's group");
        let row = g.banner_view.as_ref().unwrap().hit.row;
        g.rect.origin
            + point(
                f.metrics.advance * (f32::from(row.x) + 4.5),
                f.metrics.line_height * (f32::from(row.y) + 0.5),
            )
    });
    click_at(&mut cx, at);
    root.read_with(&cx, |r, _| {
        assert!(r.app.group().active_diff().is_none(), "no diff opened");
        assert!(
            r.app.active_buffer().unwrap().disk_conflict.is_some(),
            "still in conflict"
        );
    });
    assert!(layout(&root, &cx).groups[0].banner.is_some());
}

// gui_smooth_scroll-a: pixel scrolling in the editor.

fn view_top(root: &Entity<Root>, cx: &mut VisualTestContext) -> (usize, f32) {
    root.update(cx, |r, _| {
        r.app
            .active_mut()
            .map_or((0, 0.), |(_, v)| (v.top_line(), v.top_frac()))
    })
}

fn line_height(root: &Entity<Root>, cx: &VisualTestContext) -> gpui::Pixels {
    root.read_with(cx, |r, _| r.frame.as_ref().unwrap().metrics.line_height)
}

/// A trackpad's pixel delta scrolls the editor by exactly that many pixels (a row is
/// `line_height`); a notch (`ScrollDelta::Lines`) is `mouse_wheel_scroll_lines` rows.
#[gpui::test]
fn gui_smooth_scroll_a_pixel_and_line_deltas_set_top_line_and_top_frac(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &"line\n".repeat(200));
    let at = cell_point(&root, &cx, 1, 1);
    let lh = line_height(&root, &cx);
    let scroll = |cx: &mut VisualTestContext, delta: gpui::ScrollDelta| {
        cx.simulate_event(gpui::ScrollEvent {
            position: at,
            delta,
            ..Default::default()
        });
        cx.run_until_parked();
    };
    // Content moving up (negative gpui y) scrolls down.
    scroll(&mut cx, gpui::ScrollDelta::Pixels(point(gpui::px(0.), -lh * 2.25)));
    let (line, frac) = view_top(&root, &mut cx);
    assert_eq!(line, 2);
    assert!((frac - 0.25).abs() < 0.01, "a quarter of a row: {frac}");
    // Not the default of three (`WHEEL_LINES`): the setting is read.
    root.update(&mut cx, |r, _| r.app.settings.mouse_wheel_scroll_lines = 5);
    scroll(&mut cx, gpui::ScrollDelta::Lines(point(0., -1.)));
    let (line, frac) = view_top(&root, &mut cx);
    assert_eq!(line, 7, "a notch is the setting's five rows more");
    assert!((frac - 0.25).abs() < 0.01);
    scroll(&mut cx, gpui::ScrollDelta::Pixels(point(gpui::px(0.), lh * 7.5)));
    assert_eq!(view_top(&root, &mut cx), (0, 0.0), "clamped at the top");
    // The frame lays out the partly visible row: one more than fit.
    scroll(&mut cx, gpui::ScrollDelta::Pixels(point(gpui::px(0.), -lh * 0.5)));
    root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().unwrap();
        let hits = f.layouts.get(r.app.groups.active).unwrap();
        assert!((hits.top_frac - 0.5).abs() < 0.01);
        assert_eq!(hits.grid.rows, f.area.groups[0].editor.height as usize + 1);
    });
}

/// Clicks land on the row drawn under the pointer while the text is partly scrolled up.
#[gpui::test]
fn gui_smooth_scroll_a_clicks_hit_the_row_drawn_under_the_pointer(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &"abcd\n".repeat(200));
    let lh = line_height(&root, &cx);
    let top_left = cell_point(&root, &cx, 2, 0) - point(gpui::px(0.), lh * 0.5);
    cx.simulate_event(gpui::ScrollEvent {
        position: top_left,
        delta: gpui::ScrollDelta::Pixels(point(gpui::px(0.), -lh * 0.5)),
        ..Default::default()
    });
    cx.run_until_parked();
    // Row 0 shows from 0 to 0.5 of a row below the area's top, row 1 from 0.5 to 1.5.
    click_at(&mut cx, top_left + point(gpui::px(0.), lh * 0.2));
    assert_eq!(selection(&root, &cx), (2, 2), "the clipped first row: line 0");
    click_at(&mut cx, top_left + point(gpui::px(0.), lh * 0.7));
    assert_eq!(selection(&root, &cx), (7, 7), "the second line");
    click_at(&mut cx, top_left + point(gpui::px(0.), lh * 1.4));
    assert_eq!(selection(&root, &cx), (7, 7), "still the second line");
    click_at(&mut cx, top_left + point(gpui::px(0.), lh * 1.6));
    assert_eq!(selection(&root, &cx), (12, 12), "past its bottom edge: the third");
}

/// The text bar's thumb is placed and dragged in pixels: the pointer moving 37 px moves the
/// thumb 37 px, and the view's `top_frac` is whatever puts it there.
#[gpui::test]
fn gui_smooth_scroll_a_a_scroll_bar_drag_follows_the_pointer_in_pixels(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &"line\n".repeat(400));
    let track = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| {
            let f = r.frame.as_ref().unwrap();
            let id = r.app.groups.active;
            let g = f.area.group(id).unwrap();
            let (top, len, px) = f.px_track(g, jed::gui::ScrollTarget::Group(id)).expect("a pixel bar");
            let bar = f
                .layouts
                .get(id)
                .unwrap()
                .bars
                .as_ref()
                .unwrap()
                .vertical
                .as_ref()
                .unwrap();
            let x = crate::editor::cell_bounds(g.editor_origin, &f.metrics, bar.track)
                .origin
                .x;
            let (start, _) = px.scroll.thumb_px(px.frac, len, jed::gui::MIN_THUMB_PX).unwrap();
            (x, top, len, start)
        })
    };
    let (x, top, len, start) = track(&root, &cx);
    assert_eq!(start, 0.0);
    let grab = point(x + gpui::px(2.), top + gpui::px(start + 3.));
    press(&mut cx, grab, 1);
    drag_to(&mut cx, grab + point(gpui::px(0.), gpui::px(37.)));
    let (_, _, len2, start2) = track(&root, &cx);
    assert_eq!(len, len2);
    assert!((start2 - 37.0).abs() < 1.5, "the thumb moved 37 px: {start2}");
    let (line, frac) = view_top(&root, &mut cx);
    assert!(line > 0 && (0.0..1.0).contains(&frac), "{line} {frac}");
    release(&mut cx, grab);
}

// gui_smooth_scroll-b: the animation of command-driven scrolls, and popups following the offset.

/// How many rows the drawn text lags behind the model's scroll target in the active group
/// (`GroupGeom::row_shift` is the popups' shift; the part past the offset is the animation).
fn scroll_lag(root: &Entity<Root>, cx: &VisualTestContext) -> f32 {
    root.read_with(cx, |r, _| {
        let f = r.frame.as_ref().unwrap();
        let g = f.area.groups.iter().find(|g| g.model.active_group).unwrap();
        g.row_shift + f.layouts.get(g.id).unwrap().top_frac
    })
}

fn page_down() -> Command {
    Command::Move {
        motion: Motion::PageDown,
        select: false,
    }
}

fn redraw_after(root: &Entity<Root>, cx: &mut VisualTestContext, ms: u64) {
    cx.executor().advance_clock(std::time::Duration::from_millis(ms));
    root.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
}

/// Page down sets the model's target at once; the drawn text starts where it was, is between
/// the two part way, and lands on the target once the time is up.
#[gpui::test]
fn gui_smooth_scroll_b_page_down_animates_to_a_target_the_model_has_at_once(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &"line\n".repeat(200));
    run(&root, &mut cx, page_down());
    let (target, frac) = view_top(&root, &mut cx);
    assert!(target >= 8 && frac == 0.0, "the model is at the target: {target}");
    let lag = scroll_lag(&root, &cx);
    assert!(
        (lag - target as f32).abs() < 0.01,
        "drawn where it was: {lag} of {target}"
    );
    redraw_after(&root, &mut cx, crate::style::SCROLL_ANIM_MS / 2);
    let mid = scroll_lag(&root, &cx);
    assert!(mid > 0.5 && mid < target as f32 - 0.5, "part way: {mid} of {target}");
    assert_eq!(view_top(&root, &mut cx).0, target, "the model never moved");
    redraw_after(&root, &mut cx, crate::style::SCROLL_ANIM_MS);
    assert_eq!(scroll_lag(&root, &cx), 0.0, "then on the target");
}

/// With `smooth_scrolling` off the drawn text is on the target at once; so is a one-row nudge
/// and anything the pointer does.
#[gpui::test]
fn gui_smooth_scroll_b_off_nudges_and_the_pointer_jump(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &"line\n".repeat(200));
    root.update(&mut cx, |r, _| r.app.settings.smooth_scrolling = false);
    run(&root, &mut cx, page_down());
    assert!(view_top(&root, &mut cx).0 >= 8);
    assert_eq!(scroll_lag(&root, &cx), 0.0, "off: straight to the target");
    root.update(&mut cx, |r, _| r.app.settings.smooth_scrolling = true);
    // The cursor moving past the bottom scrolls a row at a time: no animation.
    let rows = root.read_with(&cx, |r, _| r.frame.as_ref().unwrap().area.groups[0].editor.height);
    let before = view_top(&root, &mut cx).0;
    for _ in 0..usize::from(rows) * 2 {
        run(
            &root,
            &mut cx,
            Command::Move {
                motion: Motion::Down,
                select: false,
            },
        );
    }
    assert!(view_top(&root, &mut cx).0 > before);
    assert_eq!(scroll_lag(&root, &cx), 0.0, "a nudge jumps");
    // A wheel flick of many rows never animates.
    let at = cell_point(&root, &cx, 1, 1);
    let lh = line_height(&root, &cx);
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(point(gpui::px(0.), lh * 20.)),
        ..Default::default()
    });
    cx.run_until_parked();
    assert_eq!(scroll_lag(&root, &cx), 0.0, "the wheel jumps");
}

/// A hover follows the text while it is scrolled by a fraction of a row, and closes when its
/// anchor's row leaves the area.
#[gpui::test]
fn gui_smooth_scroll_b_a_hover_follows_the_offset_and_closes_with_its_anchor(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, &"line\n".repeat(200));
    let gutter = root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().unwrap();
        let g = f.area.groups.iter().find(|g| g.model.active_group).unwrap();
        f.layouts.get(g.id).unwrap().grid.gutter_cols as u16
    });
    let row6 = editor_cell(&root, &cx, gutter, 6);
    click_at(&mut cx, row6);
    root.update(&mut cx, |r, cx| {
        r.app.demo_hover(2);
        r.turn(cx);
    });
    cx.run_until_parked();
    let lh = line_height(&root, &cx);
    let top = piece_bounds(&root, &cx, crate::overlay::Piece::Hover).origin.y;
    // The model's offset (a wheel would close the hover: it is the pointer's scroll).
    let scroll = |cx: &mut VisualTestContext, rows: f32| {
        root.update_in(cx, |r, _, cx| {
            let (buf, view) = r.app.active_mut().unwrap();
            view.scroll_rows_frac(&buf.rope, rows);
            r.turn(cx);
            cx.notify();
        });
        cx.run_until_parked();
    };
    scroll(&mut cx, 0.5);
    assert!(
        root.read_with(&cx, |r, _| r.app.hover.popup.is_some()),
        "the hover stays open"
    );
    let moved = piece_bounds(&root, &cx, crate::overlay::Piece::Hover).origin.y;
    assert!(
        (f32::from(top - moved) - f32::from(lh) * 0.5).abs() < 1.0,
        "up by half a row: {top:?} to {moved:?}"
    );
    // The anchor's line (6) at the top, whole: shown; its row partly scrolled up: gone.
    scroll(&mut cx, 5.5);
    assert!(
        painted_piece(&root, &cx, crate::overlay::Piece::Hover).is_some(),
        "its line is the first row: shown"
    );
    scroll(&mut cx, 0.5);
    assert!(
        painted_piece(&root, &cx, crate::overlay::Piece::Hover).is_none(),
        "its row partly above the area: no popup"
    );
    scroll(&mut cx, 8.0);
    assert!(
        painted_piece(&root, &cx, crate::overlay::Piece::Hover).is_none(),
        "its line scrolled off: no popup"
    );
}

// gui_smooth_scroll-c: diff and terminal scrollback by pixels.

/// `open_diff` over a 100-line file whose line 50 changed (so the diff scrolls).
fn open_long_diff(cx: &mut TestAppContext) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    let original: String = (0..100).map(|i| format!("line {i}\n")).collect();
    std::fs::write(root.join("a.txt"), &original).unwrap();
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "first"]);
    std::fs::write(root.join("a.txt"), original.replace("line 50\n", "line FIFTY\n")).unwrap();
    let (root, mut cx) = open_dir(cx, dir.path(), &dir.path().join("a.txt"));
    run(&root, &mut cx, Command::FocusScm);
    until(&root, &mut cx, |a| {
        !a.git.running() && a.git.status.as_ref().is_some_and(|s| !s.entries.is_empty())
    });
    run(&root, &mut cx, Command::OpenChange);
    until(&root, &mut cx, |a| {
        a.group().active_diff().is_some_and(|d| d.doc.is_some())
    });
    cx.run_until_parked();
    (root, cx, dir)
}

fn diff_top(root: &Entity<Root>, cx: &VisualTestContext) -> (usize, f32, usize) {
    root.read_with(cx, |r, _| {
        let d = r.app.group().active_diff().unwrap();
        (d.top, d.top_frac, d.caret.head.0)
    })
}

/// A pixel delta over a diff scrolls both sides by exactly that, the frame lays one more row out,
/// and a click lands on the row drawn under the pointer.
#[gpui::test]
fn gui_smooth_scroll_c_a_diff_follows_pixel_deltas_and_clicks_hit_the_drawn_row(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_long_diff(cx);
    let (_, hit) = diff_hit(&root, &cx);
    let lh = line_height(&root, &cx);
    let at = editor_cell(&root, &cx, hit.text_x[1] + 1, hit.rows.y + 2);
    let (top0, ..) = diff_top(&root, &cx);
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(point(gpui::px(0.), -lh * 2.5)),
        ..Default::default()
    });
    cx.run_until_parked();
    let (top, frac, _) = diff_top(&root, &cx);
    assert_eq!(top, top0 + 2);
    assert!((frac - 0.5).abs() < 0.01, "half a row: {frac}");
    root.read_with(&cx, |r, _| {
        let f = r.frame.as_ref().unwrap();
        let hits = f.layouts.get(r.app.groups.active).unwrap();
        assert!((hits.top_frac - 0.5).abs() < 0.01, "the hit data carries the offset");
    });
    // The first body row is drawn half a row up, so only its lower half shows under the header:
    // a point 0.25 rows below the header's bottom edge is in it, one at 0.75 in the next row
    // (`editor_cell` is the middle of the cell).
    let body = editor_cell(&root, &cx, hit.text_x[1] + 1, hit.rows.y);
    click_at(&mut cx, body - point(gpui::px(0.), lh * 0.25));
    let first = diff_top(&root, &cx).2;
    click_at(&mut cx, body + point(gpui::px(0.), lh * 0.25));
    let second = diff_top(&root, &cx).2;
    assert_eq!(second, first + 1, "the rows are {first} and {second}");
    // The header stays put: a click on it is no body row's, whatever the offset.
    let header = editor_cell(&root, &cx, hit.text_x[1] + 1, hit.rows.y - 1);
    click_at(&mut cx, header);
    assert_eq!(
        diff_top(&root, &cx).2,
        second,
        "the header click moved the cursor to a body row"
    );
}

/// A pixel delta over a shell scrolls its scrollback by that many pixels, the offset counted from
/// the live screen's bottom row.
#[gpui::test]
fn gui_smooth_scroll_c_a_shell_scrollback_follows_pixel_deltas(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_shell(cx);
    root.update(&mut cx, |r, _| {
        r.app.group().active_shell().unwrap().run.write(b"seq 0 199\n");
    });
    until(&root, &mut cx, |a| {
        let run = &a.group().active_shell().unwrap().run;
        let s = run.screen();
        s.screen().contents().lines().any(|l| l.trim_end() == "199")
    });
    cx.run_until_parked();
    let lh = line_height(&root, &cx);
    let l = layout(&root, &cx);
    let at = cell_point(&root, &cx, 3, 3);
    assert_eq!(l.groups[0].content, jed::gui::GroupContent::Shell);
    let back = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| {
            let run = &r.app.group().active_shell().unwrap().run;
            let back = run.screen().screen().scrollback();
            (back, run.scroll_frac())
        })
    };
    // Content moving down (positive gpui y) scrolls back: a quarter of a row from the live screen.
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(point(gpui::px(0.), lh * 0.25)),
        ..Default::default()
    });
    cx.run_until_parked();
    let (b, frac) = back(&root, &cx);
    assert_eq!(b, 1);
    assert!((frac - 0.75).abs() < 0.01, "the older row's last quarter shows: {frac}");
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(point(gpui::px(0.), -lh * 0.25)),
        ..Default::default()
    });
    cx.run_until_parked();
    assert_eq!(back(&root, &cx), (0, 0.0), "back on the row-aligned live screen");
}

/// A drag in a shell scrolled back by a fraction of a row selects the rows drawn under the
/// pointer, as the press does: the head lands as many rows under the anchor as the pointer moved.
#[gpui::test]
fn gui_smooth_scroll_c_a_shell_drag_selects_the_drawn_rows(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_shell(cx);
    root.update(&mut cx, |r, _| {
        r.app.group().active_shell().unwrap().run.write(b"seq 0 199\n");
    });
    until(&root, &mut cx, |a| {
        let run = &a.group().active_shell().unwrap().run;
        let s = run.screen();
        s.screen().contents().lines().any(|l| l.trim_end() == "199")
    });
    cx.run_until_parked();
    let lh = line_height(&root, &cx);
    let from = cell_point(&root, &cx, 3, 3);
    cx.simulate_event(gpui::ScrollEvent {
        position: from,
        delta: gpui::ScrollDelta::Pixels(point(gpui::px(0.), lh * 0.25)),
        ..Default::default()
    });
    cx.run_until_parked();
    let frac = root.read_with(&cx, |r, _| r.app.group().active_shell().unwrap().run.scroll_frac());
    assert!(frac > 0.5, "scrolled by a fraction: {frac}");
    let to = cell_point(&root, &cx, 6, 6);
    press(&mut cx, from, 1);
    drag_to(&mut cx, to);
    let sel = root.read_with(&cx, |r, _| r.app.group().active_shell().unwrap().run.selection());
    release(&mut cx, to);
    let sel = sel.expect("the drag selects");
    assert_eq!(sel.head.0, sel.anchor.0 + 3, "{sel:?}");
}

/// A pixel delta over the Explorer scrolls it by exactly that, the tree draws one more row and a
/// click lands on the row drawn under the pointer.
#[gpui::test]
fn gui_smooth_scroll_d_the_explorer_follows_pixel_deltas_and_clicks_hit_the_drawn_row(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = many_files(cx, 120);
    until(&root, &mut cx, |a| a.explorer.row_count() == 120);
    cx.run_until_parked();
    let s = side_state(&root, &cx);
    let row_h = crate::side::ROW_H;
    let at = point(s.layout.left + gpui::px(60.), s.layout.body_top + gpui::px(row_h * 3.));
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(point(gpui::px(0.), gpui::px(-row_h * 2.5))),
        ..Default::default()
    });
    cx.run_until_parked();
    let (scroll, frac, drawn) = root.update(&mut cx, |r, _| {
        let v = r.app.side_explorer(s.layout.rows);
        (r.app.explorer.scroll, v.frac, v.rows.len())
    });
    assert_eq!(scroll, 2);
    assert!((frac - 0.5).abs() < 0.01, "half a row: {frac}");
    assert!(drawn > 1);
    // The first drawn row (2) is half up: its lower half is under the body's top edge, the
    // next row starts half a row below it.
    let state = side_state(&root, &cx);
    let top = state.layout.body_top;
    let selected = |root: &Entity<Root>, cx: &VisualTestContext| {
        root.read_with(cx, |r, _| r.app.explorer.selected.clone().unwrap())
    };
    click_at(&mut cx, point(at.x, top + gpui::px(row_h * 0.25)));
    let first = selected(&root, &cx);
    click_at(&mut cx, point(at.x, top + gpui::px(row_h * 0.75)));
    let second = selected(&root, &cx);
    let rows = root.read_with(&cx, |r, _| {
        r.app
            .explorer
            .rows()
            .iter()
            .map(|r| r.entry.path.clone())
            .collect::<Vec<_>>()
    });
    let at_row = |p: &std::path::PathBuf| rows.iter().position(|r| r == p).unwrap();
    assert_eq!(at_row(&first), 2);
    assert_eq!(at_row(&second), 3, "{first:?} {second:?}");
    // A notch is `mouse_wheel_scroll_lines` rows here too (not the default of three).
    let pos = |root: &Entity<Root>, cx: &mut VisualTestContext| {
        root.update(cx, |r, _| {
            let frac = r.app.side_explorer(s.layout.rows).frac;
            r.app.explorer.scroll as f32 + frac
        })
    };
    let before = pos(&root, &mut cx);
    root.update(&mut cx, |r, _| r.app.settings.mouse_wheel_scroll_lines = 5);
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Lines(point(0., -1.)),
        ..Default::default()
    });
    cx.run_until_parked();
    let after = pos(&root, &mut cx);
    assert!((after - before - 5.).abs() < 0.01, "{before} -> {after}");
}

/// A pixel delta over the palette scrolls its list by that many pixels, with one more row drawn.
#[gpui::test]
fn gui_smooth_scroll_d_the_palette_follows_pixel_deltas(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello\n");
    run(&root, &mut cx, Command::ShowCommands);
    let boxed = piece_bounds(&root, &cx, crate::overlay::Piece::Palette);
    let row = crate::style::UI_ROW_H;
    cx.simulate_event(gpui::ScrollEvent {
        position: boxed.origin + point(gpui::px(10.), gpui::px(10.)),
        delta: gpui::ScrollDelta::Pixels(point(gpui::px(0.), gpui::px(-row * 1.5))),
        ..Default::default()
    });
    cx.run_until_parked();
    let v = palette_view(&root, &mut cx);
    assert_eq!(root.read_with(&cx, |r, _| r.app.palette.as_ref().unwrap().scroll), 1);
    assert!((v.frac - 0.5).abs() < 0.01, "half a row: {}", v.frac);
    assert_eq!(v.rows.len(), 15, "the 14 rows and the partly visible one");
    assert_eq!(v.rows[0].index, 1);
    // Typing filters: the offset is gone.
    type_in(&root, &mut cx, "Keyboard Cheat");
    assert_eq!(palette_view(&root, &mut cx).frac, 0.0);
}

/// A pixel delta over Search's results shifts the list (the model draws one more row), and a click
/// lands on the row drawn under the pointer.
#[gpui::test]
fn gui_smooth_scroll_d_search_results_follow_pixel_deltas_and_clicks_hit_the_drawn_row(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let dir = tempfile::tempdir().unwrap();
    for i in 0..80 {
        std::fs::write(dir.path().join(format!("m{i:02}.txt")), "foo\n").unwrap();
    }
    let (root, mut cx) = open_dir(cx, dir.path(), &dir.path().join("m00.txt"));
    run(&root, &mut cx, Command::FindInFiles);
    cx.simulate_input("foo");
    until(&root, &mut cx, |a| {
        a.search.as_ref().is_some_and(|r| r.done && r.total == 80) && a.search_view.deadline().is_none()
    });
    cx.run_until_parked();
    let region = region_of(&root, &cx, |k| matches!(k, side::RegionKind::SearchList { .. }));
    let list = row_point(&root, &cx, region.first + 2);
    let row_h = ROW_H;
    cx.simulate_event(gpui::ScrollEvent {
        position: list,
        delta: gpui::ScrollDelta::Pixels(point(gpui::px(0.), gpui::px(-row_h * 2.5))),
        ..Default::default()
    });
    cx.run_until_parked();
    let (top, frac) = root.update(&mut cx, |r, _| {
        let rows = r.side.unwrap().layout.rows;
        (r.app.side_search(rows).scroll, r.app.side_search(rows).frac)
    });
    assert_eq!(top, 2);
    assert!((frac - 0.5).abs() < 0.01, "half a row: {frac}");
    // The region knows the offset: a point 0.75 rows into the list is the second drawn row.
    let region = region_of(&root, &cx, |k| matches!(k, side::RegionKind::SearchList { .. }));
    assert!(matches!(region.kind, side::RegionKind::SearchList { shift } if shift == 11));
    let s = side_state(&root, &cx);
    let at = point(
        s.layout.left + gpui::px(60.),
        s.layout.body_top + gpui::px(row_h * (region.first as f32 + 0.75)),
    );
    click_at(&mut cx, at);
    let selected = root.read_with(&cx, |r, _| {
        r.app
            .search
            .as_ref()
            .and_then(|results| r.app.search_view.selected_row(results))
    });
    assert_eq!(selected, Some(3), "the row drawn there, not the unshifted grid's row 2");
}

/// A pixel delta over the Problems list shifts it, and a click selects the problem drawn there.
#[gpui::test]
fn gui_smooth_scroll_d_problems_follow_pixel_deltas_and_clicks_hit_the_drawn_row(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let text: String = (0..80).map(|i| format!("line {i}\n")).collect();
    let (root, mut cx, _dir) = open(cx, &text);
    root.update_in(&mut cx, |r, _, cx| {
        r.app.demo_many_diagnostics(60);
        r.turn(cx);
    });
    run(&root, &mut cx, Command::ToggleProblems);
    cx.run_until_parked();
    let state = root.read_with(&cx, |r, _| r.panel.clone()).expect("the panel painted");
    let list = state.view.list.clone().expect("the problems list").list;
    let lh = state.metrics.line_height;
    let x = state.origin.x + state.metrics.advance * 12.;
    let y = |rows: f32| state.origin.y + lh * (f32::from(list.y) + rows);
    cx.simulate_event(gpui::ScrollEvent {
        position: point(x, y(2.5)),
        delta: gpui::ScrollDelta::Pixels(point(gpui::px(0.), -lh * 2.5)),
        ..Default::default()
    });
    cx.run_until_parked();
    let state = root.read_with(&cx, |r, _| r.panel.clone()).unwrap();
    let shift = state
        .view
        .list_shift
        .as_ref()
        .expect("the partly scrolled list is drawn apart");
    assert!((shift.frac - 0.5).abs() < 0.01, "half a row: {}", shift.frac);
    assert_eq!(shift.rows.len(), usize::from(list.height) + 1, "one more row");
    // The first drawn row is the third (top 2) half up: 0.75 rows into the list is the next one.
    click_at(&mut cx, point(x, y(0.75)));
    let line = root.update(&mut cx, |r, _| {
        let (buf, view) = r.app.active_mut().unwrap();
        jed::gui::pos::line_of(&buf.rope, view.selections.primary().head)
    });
    assert_eq!(line, 2, "row 3 is the problem on line 2 (row 0 is the file)");
}

// gui_windows-a: one process, many Apps.

/// A registry whose loader makes scratch starts, with a first window on `dir` (file `a.txt`).
fn windows_open(cx: &mut TestAppContext, dir: &std::path::Path) -> gpui::WindowHandle<Root> {
    let loader: crate::windows::Loader =
        std::sync::Arc::new(|path, file| Loaded::scratch(&path, file.as_ref().map(|(f, _)| f.as_path())));
    windows_open_with(cx, dir, loader)
}

/// `windows_open` with the registry's `loader` given.
fn windows_open_with(
    cx: &mut TestAppContext,
    dir: &std::path::Path,
    loader: crate::windows::Loader,
) -> gpui::WindowHandle<Root> {
    std::fs::write(dir.join("a.txt"), "a\n").unwrap();
    let opening = cx.update(|cx| {
        crate::windows::init(loader, None, cx);
        // As main's: forget the window, go on with a Quit walk.
        cx.on_window_closed(|cx, _| crate::windows::closed(cx)).detach();
        let mut app = Loaded::scratch(dir, None).unwrap().into_app_gui();
        app.begin();
        crate::windows::open_window(app, None, cx)
    });
    cx.foreground_executor().block_test(opening).unwrap()
}

fn windows_count(cx: &TestAppContext) -> usize {
    cx.update(|cx| cx.windows().len())
}

/// Waits (settling on the window count) for `n` windows.
fn windows_settle(cx: &mut TestAppContext, n: usize) {
    for _ in 0..1000 {
        cx.run_until_parked();
        if windows_count(cx) == n {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("{n} windows, found {}", windows_count(cx));
}

fn root_dir(root: &gpui::WindowHandle<Root>, cx: &TestAppContext) -> std::path::PathBuf {
    cx.update(|cx| root.read(cx).unwrap().app.workspace.root.clone())
}

/// `open_workspace` on a new folder loads it off-thread and opens a second window with its own
/// `App`; on a folder that has a window it focuses that one and opens `file` there.
#[gpui::test]
fn gui_windows_a_open_workspace_opens_or_focuses(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = windows_open(cx, one.path());
    assert_eq!(windows_count(cx), 1);
    cx.update(|cx| crate::windows::open_workspace(two.path().to_path_buf(), None, cx));
    windows_settle(cx, 2);
    let second = windows_on(cx, two.path());
    assert_ne!(second, first, "a window of its own");
    assert_eq!(root_dir(&second, cx), std::fs::canonicalize(two.path()).unwrap());
    assert_eq!(root_dir(&first, cx), std::fs::canonicalize(one.path()).unwrap());
    // Same folder again: no third window; the first one comes forward with the file open.
    cx.update(|cx| {
        let file = one.path().join("a.txt");
        crate::windows::open_workspace(one.path().to_path_buf(), Some((file, Some((1, 1)))), cx)
    });
    let canonical = std::fs::canonicalize(one.path()).unwrap();
    assert!(
        !cx.update(|cx| cx.global::<crate::windows::Windows>().is_loading(&canonical)),
        "an open folder starts no load"
    );
    cx.run_until_parked();
    assert_eq!(windows_count(cx), 2, "focused, not opened");
    let active = cx.update(|cx| crate::windows::active_root(cx)).unwrap();
    assert_eq!(active, first, "the window on that folder is active");
    // The file loads off-thread: settle on it being the active buffer.
    let shown = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            first.update(cx, |root, _, _| {
                root.app.pump_app_events();
                root.app
                    .active_buffer()
                    .and_then(|b| b.path.file_name().map(|n| n.to_os_string()))
            })
        })
        .unwrap()
    };
    let mut name = None;
    for _ in 0..1000 {
        name = shown(cx);
        if name.is_some() {
            break;
        }
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(name.as_deref(), Some(std::ffi::OsStr::new("a.txt")));
}

/// A window closing itself (`should_quit`) leaves the other window and its `App` alone.
#[gpui::test]
fn gui_windows_a_quit_closes_only_its_own_window(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = windows_open(cx, one.path());
    cx.update(|cx| crate::windows::open_workspace(two.path().to_path_buf(), None, cx));
    windows_settle(cx, 2);
    let second = windows_on(cx, two.path());
    cx.update(|cx| {
        second
            .update(cx, |root, _, cx| {
                root.app.run_command(Command::CloseWindow);
                root.turn(cx);
            })
            .unwrap()
    });
    windows_settle(cx, 1);
    assert!(
        cx.update(|cx| first.read(cx).is_ok()),
        "the first window is the one left"
    );
    assert_eq!(
        cx.update(|cx| cx.global::<crate::windows::Windows>().roots(cx)).len(),
        1
    );
    // The closed folder opens again: its finished load left nothing marked as loading.
    cx.update(|cx| crate::windows::open_workspace(two.path().to_path_buf(), None, cx));
    windows_settle(cx, 2);
}

/// A window opens titled by its workspace's identity (the folder name), not `jed`, and carries
/// the app id Wayland needs to raise it.
#[gpui::test]
fn gui_windows_a_first_title_comes_from_the_identity(_cx: &mut TestAppContext) {
    let parent = tempfile::tempdir().unwrap();
    let dir = parent.path().join("projx");
    std::fs::create_dir(&dir).unwrap();
    let app = Loaded::scratch(&dir, None).unwrap().into_app_gui();
    let title = crate::windows::first_title(&app);
    assert!(title.contains("projx"), "{title}");
    assert_eq!(title, app.identity.title_text());
    let bounds = gpui::Bounds::new(
        point(gpui::px(0.), gpui::px(0.)),
        gpui::size(gpui::px(10.), gpui::px(10.)),
    );
    let options = crate::windows::window_options(bounds, title.clone());
    // Wayland raises a window (`activate_window`) only when it has an app id.
    assert_eq!(options.app_id.as_deref(), Some(crate::windows::APP_ID));
    assert_eq!(options.titlebar.and_then(|t| t.title).as_deref(), Some(title.as_str()));
}

/// The registry's window on `dir`.
fn windows_on(cx: &TestAppContext, dir: &std::path::Path) -> gpui::WindowHandle<Root> {
    let dir = std::fs::canonicalize(dir).unwrap();
    cx.update(|cx| cx.global::<crate::windows::Windows>().window_for(&dir, cx))
        .expect("a window on the folder")
}

// gui_windows-b: the Window and File menus' commands, Close Window, the Quit walk.

/// Runs `cmd` on `root`'s app and takes the turn (what a menu item or key does).
fn windows_run(cx: &mut TestAppContext, root: &gpui::WindowHandle<Root>, cmd: Command) {
    cx.update(|cx| {
        root.update(cx, |r, _, cx| {
            r.app.run_command(cmd);
            r.turn(cx);
        })
        .unwrap()
    });
    cx.run_until_parked();
}

/// A plain key (a prompt's answer) in `root`'s window.
fn windows_press(cx: &mut TestAppContext, root: &gpui::WindowHandle<Root>, ch: char) {
    let mut vcx = gpui::VisualTestContext::from_window((*root).into(), cx);
    vcx.simulate_keystrokes(&ch.to_string());
    vcx.run_until_parked();
}

/// Gives `root`'s app an unsaved untitled buffer, so closing it asks.
fn windows_dirty(cx: &mut TestAppContext, root: &gpui::WindowHandle<Root>) {
    windows_run(cx, root, Command::NewUntitledFile);
    let mut vcx = gpui::VisualTestContext::from_window((*root).into(), cx);
    vcx.simulate_input("x");
    vcx.run_until_parked();
}

fn windows_closing(cx: &TestAppContext, root: &gpui::WindowHandle<Root>) -> bool {
    cx.update(|cx| root.read(cx).unwrap().app.closing())
}

/// A picker that answers `answer` (a folder, or `None` for a cancel) and counts its uses.
fn windows_picker(
    cx: &mut TestAppContext,
    answer: Option<std::path::PathBuf>,
) -> std::sync::Arc<std::sync::atomic::AtomicUsize> {
    let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = asked.clone();
    let picker: crate::windows::Picker = std::sync::Arc::new(move |_| {
        counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(std::future::ready(answer.clone()))
    });
    cx.update(|cx| crate::windows::set_picker(picker, cx));
    asked
}

/// New Window asks for a folder and opens a window on the answer; a cancelled picker opens none.
#[gpui::test]
fn gui_windows_b_new_window_picks_a_folder(cx: &mut TestAppContext) {
    use std::sync::atomic::Ordering::SeqCst;
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = windows_open(cx, one.path());
    let asked = windows_picker(cx, None);
    windows_run(cx, &first, Command::NewWindow);
    assert_eq!(asked.load(SeqCst), 1, "the picker was shown");
    assert_eq!(windows_count(cx), 1, "cancelled: no window");
    let asked = windows_picker(cx, Some(two.path().to_path_buf()));
    windows_run(cx, &first, Command::NewWindow);
    windows_settle(cx, 2);
    assert_eq!(asked.load(SeqCst), 1);
    let second = windows_on(cx, two.path());
    assert_eq!(root_dir(&second, cx), std::fs::canonicalize(two.path()).unwrap());
}

/// Close Window asks about unsaved files in its own window only: Cancel keeps it open, Discard
/// closes it and leaves the other window.
#[gpui::test]
fn gui_windows_b_close_window_asks_and_closes_only_itself(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = windows_open(cx, one.path());
    cx.update(|cx| crate::windows::open_workspace(two.path().to_path_buf(), None, cx));
    windows_settle(cx, 2);
    let second = windows_on(cx, two.path());
    windows_dirty(cx, &second);
    windows_run(cx, &second, Command::CloseWindow);
    assert!(windows_closing(cx, &second), "the save prompt is up");
    windows_press(cx, &second, 'c');
    assert!(!windows_closing(cx, &second), "cancelled");
    assert_eq!(windows_count(cx), 2, "the window stays");
    windows_run(cx, &second, Command::CloseWindow);
    windows_press(cx, &second, 'd');
    windows_settle(cx, 1);
    assert!(cx.update(|cx| first.read(cx).is_ok()), "the other window is left");
}

/// The title bar's close button goes through the prompt: the window stays until Discard.
#[gpui::test]
fn gui_windows_b_title_bar_close_goes_through_the_prompt(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = windows_open(cx, one.path());
    cx.update(|cx| crate::windows::open_workspace(two.path().to_path_buf(), None, cx));
    windows_settle(cx, 2);
    let second = windows_on(cx, two.path());
    windows_dirty(cx, &second);
    let mut vcx = gpui::VisualTestContext::from_window(second.into(), cx);
    assert!(!vcx.simulate_close(), "the window isn't closed by the button itself");
    assert!(windows_closing(cx, &second), "the save prompt is up");
    assert_eq!(windows_count(cx), 2);
    windows_press(cx, &second, 'd');
    windows_settle(cx, 1);
    assert!(cx.update(|cx| first.read(cx).is_ok()));
}

/// Quit walks the windows one at a time, each asking about its own unsaved files; a Cancel stops
/// the walk and leaves the rest as they are, and a later Quit starts again.
#[gpui::test]
fn gui_windows_b_quit_walks_the_windows_and_a_cancel_stops_it(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = windows_open(cx, one.path());
    cx.update(|cx| crate::windows::open_workspace(two.path().to_path_buf(), None, cx));
    windows_settle(cx, 2);
    let second = windows_on(cx, two.path());
    windows_dirty(cx, &first);
    windows_dirty(cx, &second);
    // Quit as a command (Cmd+Q, the palette): a request the walk answers.
    windows_run(cx, &first, Command::Quit);
    assert!(windows_closing(cx, &first), "the first window asks");
    assert!(!windows_closing(cx, &second), "the second waits its turn");
    // A Quit while the walk waits is ignored, even from another window: the walk doesn't restart
    // from the now-active second window (which would ask there at once).
    cx.update(|cx| second.update(cx, |_, window, _| window.activate_window()).unwrap());
    cx.update(crate::windows::quit);
    cx.run_until_parked();
    assert!(windows_closing(cx, &first), "still asking in the first");
    assert!(!windows_closing(cx, &second), "the second still waits its turn");
    windows_press(cx, &first, 'd');
    windows_settle(cx, 1);
    assert!(windows_closing(cx, &second), "then the second asks");
    windows_press(cx, &second, 'c');
    assert!(!windows_closing(cx, &second), "cancelled");
    assert_eq!(windows_count(cx), 1, "the walk stopped: the second window is open");
    // The walk is over: a new Quit asks again, and discarding closes the last window.
    cx.update(crate::windows::quit);
    cx.run_until_parked();
    assert!(windows_closing(cx, &second));
    windows_press(cx, &second, 'd');
    windows_settle(cx, 0);
}

/// A window closed by hand while the walk waits on it lets the walk go on to the next one (it
/// isn't stuck "running"), and a window with nothing unsaved closes at once without asking.
#[gpui::test]
fn gui_windows_b_quit_walk_goes_on_when_a_window_is_closed_by_hand(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let dirs: Vec<_> = (0..4).map(|_| tempfile::tempdir().unwrap()).collect();
    let first = windows_open(cx, dirs[0].path());
    for dir in &dirs[1..] {
        cx.update(|cx| crate::windows::open_workspace(dir.path().to_path_buf(), None, cx));
        windows_settle(cx, windows_count(cx) + 1);
    }
    let [second, third, fourth] = [1, 2, 3].map(|i| windows_on(cx, dirs[i].path()));
    // The first and the third are clean; the second and the fourth have unsaved files.
    windows_dirty(cx, &second);
    windows_dirty(cx, &fourth);
    cx.update(|cx| first.update(cx, |_, window, _| window.activate_window()).unwrap());
    windows_run(cx, &first, Command::Quit);
    // The clean first window closed at once; the walk now waits on the second.
    windows_settle(cx, 3);
    assert!(windows_closing(cx, &second), "the second asks");
    assert!(!windows_closing(cx, &fourth));
    // Closed by hand (not through the prompt): the walk goes on, past the clean third window.
    cx.update(|cx| second.update(cx, |_, window, _| window.remove_window()).unwrap());
    windows_settle(cx, 1);
    cx.run_until_parked();
    assert!(windows_closing(cx, &fourth), "the fourth asks");
    assert!(
        cx.update(|cx| third.read(cx).is_err()),
        "the clean third window closed unasked"
    );
    windows_press(cx, &fourth, 'c');
    assert!(!windows_closing(cx, &fourth));
    assert_eq!(windows_count(cx), 1);
    // The walk is over, not stuck: a new Quit asks again.
    windows_run(cx, &fourth, Command::Quit);
    assert!(windows_closing(cx, &fourth));
}

// gui_windows-c: single instance (the hand-off's routing; the socket is tested in jed).

/// Settles on `root`'s active buffer being the file `name`.
fn windows_shows(cx: &mut TestAppContext, root: &gpui::WindowHandle<Root>, name: &str) {
    for _ in 0..1000 {
        let shown = cx
            .update(|cx| {
                root.update(cx, |root, _, _| {
                    root.app.pump_app_events();
                    root.app
                        .active_buffer()
                        .and_then(|b| b.path.file_name().map(|n| n.to_string_lossy().into_owned()))
                })
            })
            .unwrap();
        if shown.as_deref() == Some(name) {
            return;
        }
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("{name} never shown");
}

/// A request for a folder with a window focuses it and opens nothing.
#[gpui::test]
fn gui_windows_c_a_folder_with_a_window_is_focused(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = windows_open(cx, one.path());
    cx.update(|cx| crate::windows::open_workspace(two.path().to_path_buf(), None, cx));
    windows_settle(cx, 2);
    let second = windows_on(cx, two.path());
    cx.update(|cx| second.update(cx, |_, window, _| window.activate_window()).unwrap());
    let target = std::fs::canonicalize(one.path()).unwrap();
    cx.update(|cx| crate::windows::route(target, None, cx));
    for _ in 0..100 {
        cx.run_until_parked();
        if cx.update(|cx| crate::windows::active_root(cx)) == Some(first) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(cx.update(|cx| crate::windows::active_root(cx)), Some(first));
    assert_eq!(windows_count(cx), 2, "no new window");
}

/// A file under two nested open roots opens in the deepest one's window.
#[gpui::test]
fn gui_windows_c_a_file_goes_to_the_deepest_root(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let outer = tempfile::tempdir().unwrap();
    let inner = outer.path().join("inner");
    std::fs::create_dir(&inner).unwrap();
    std::fs::write(inner.join("deep.txt"), "deep\n").unwrap();
    let outer_window = windows_open(cx, outer.path());
    cx.update(|cx| crate::windows::open_workspace(inner.clone(), None, cx));
    windows_settle(cx, 2);
    let inner_window = windows_on(cx, &inner);
    let file = std::fs::canonicalize(inner.join("deep.txt")).unwrap();
    cx.update(|cx| crate::windows::route(file, Some((1, 1)), cx));
    windows_shows(cx, &inner_window, "deep.txt");
    assert_eq!(windows_count(cx), 2, "no new window");
    let outer_shows = cx.update(|cx| {
        outer_window
            .update(cx, |root, _, _| root.app.active_buffer().map(|b| b.path.clone()))
            .unwrap()
    });
    assert!(
        outer_shows.is_none_or(|p| !p.ends_with("deep.txt")),
        "not the outer window"
    );
}

/// A file outside every root opens a window on its folder.
#[gpui::test]
fn gui_windows_c_a_file_outside_every_root_opens_a_window(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    windows_open(cx, one.path());
    std::fs::write(two.path().join("far.txt"), "far\n").unwrap();
    let file = std::fs::canonicalize(two.path().join("far.txt")).unwrap();
    cx.update(|cx| crate::windows::route(file.clone(), None, cx));
    windows_settle(cx, 2);
    let new = windows_on(cx, two.path());
    windows_shows(cx, &new, "far.txt");
}

/// A file asked for while its folder is still loading is opened once the window is there.
#[gpui::test]
fn gui_windows_c_a_file_for_a_loading_folder_waits_for_it(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    windows_open(cx, one.path());
    std::fs::write(two.path().join("first.txt"), "first\n").unwrap();
    std::fs::write(two.path().join("later.txt"), "later\n").unwrap();
    let folder = std::fs::canonicalize(two.path()).unwrap();
    let first = (folder.join("first.txt"), None);
    cx.update(|cx| crate::windows::open_workspace(folder.clone(), Some(first), cx));
    assert!(cx.update(|cx| cx.global::<crate::windows::Windows>().is_loading(&folder)));
    // Still loading (nothing ran in between): this file is queued, and opened after the first.
    let later = (folder.join("later.txt"), None);
    cx.update(|cx| crate::windows::open_workspace(folder.clone(), Some(later), cx));
    windows_settle(cx, 2);
    let new = windows_on(cx, two.path());
    windows_shows(cx, &new, "later.txt");
    assert_eq!(windows_count(cx), 2, "one window for both requests");
}

// gpui_crates: gpui 0.3.0 opens windows asynchronously.

/// A second request for a folder whose load has finished but whose window isn't there yet (gpui
/// creates it on a later poll) opens no second window: the folder stays loading until the window
/// exists, and both files are opened in it.
#[gpui::test]
fn gui_gpui_crates_a_request_in_the_window_gap_joins_the_window(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    windows_open(cx, one.path());
    std::fs::write(two.path().join("first.txt"), "first\n").unwrap();
    std::fs::write(two.path().join("later.txt"), "later\n").unwrap();
    let folder = std::fs::canonicalize(two.path()).unwrap();
    let first = (folder.join("first.txt"), None);
    cx.update(|cx| crate::windows::open_workspace(folder.clone(), Some(first), cx));
    // Step the executors until the load is over and the window is being made: it is not
    // registered yet, so the folder still counts as loading.
    let mut gap = false;
    for _ in 0..100_000 {
        cx.executor().tick();
        let loading = cx.update(|cx| cx.global::<crate::windows::Windows>().is_loading(&folder));
        let registered = cx.update(|cx| cx.global::<crate::windows::Windows>().window_for(&folder, cx).is_some());
        if registered {
            break;
        }
        if loading && windows_count(cx) == 2 {
            gap = true;
            break;
        }
    }
    assert!(gap, "the window exists before it is registered");
    let later = (folder.join("later.txt"), None);
    cx.update(|cx| crate::windows::open_workspace(folder.clone(), Some(later), cx));
    windows_settle(cx, 2);
    let new = windows_on(cx, two.path());
    windows_shows(cx, &new, "later.txt");
    assert_eq!(windows_count(cx), 2, "one window for both requests");
    let tabs = cx.update(|cx| new.read(cx).unwrap().app.groups.active_group().tabs.len());
    assert_eq!(tabs, 2, "both files are open in it");
}

/// Runs the executors until `folder` is no longer loading (capped).
fn windows_loaded(cx: &mut TestAppContext, folder: &std::path::Path) {
    for _ in 0..100_000 {
        cx.run_until_parked();
        if !cx.update(|cx| cx.global::<crate::windows::Windows>().is_loading(folder)) {
            return;
        }
    }
    panic!("{} still loading", folder.display());
}

/// A load that fails leaves the folder not loading, so a later request for it loads again.
#[gpui::test]
fn gui_gpui_crates_a_failed_load_does_not_block_the_folder(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let failing = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let flag = failing.clone();
    let loader: crate::windows::Loader = std::sync::Arc::new(move |path, file| {
        if flag.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("no such workspace".to_string());
        }
        Loaded::scratch(&path, file.as_ref().map(|(f, _)| f.as_path()))
    });
    windows_open_with(cx, one.path(), loader);
    let folder = std::fs::canonicalize(two.path()).unwrap();
    cx.update(|cx| crate::windows::open_workspace(folder.clone(), None, cx));
    windows_loaded(cx, &folder);
    assert_eq!(windows_count(cx), 1, "the failed load opened no window");
    failing.store(false, std::sync::atomic::Ordering::SeqCst);
    cx.update(|cx| crate::windows::open_workspace(folder.clone(), None, cx));
    windows_settle(cx, 2);
}

/// A folder that already has a window, asked for under another spelling (`sub/..`), is found
/// only once loaded; the file requested meanwhile is opened in that window too, and no second
/// window opens.
#[gpui::test]
fn gui_gpui_crates_a_respelled_open_folder_gets_every_file_in_its_window(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let one = tempfile::tempdir().unwrap();
    let existing = windows_open(cx, one.path());
    std::fs::create_dir(one.path().join("sub")).unwrap();
    std::fs::write(one.path().join("first.txt"), "first\n").unwrap();
    std::fs::write(one.path().join("later.txt"), "later\n").unwrap();
    let spelled = one.path().join("sub").join("..");
    let tabs_before = cx.update(|cx| existing.read(cx).unwrap().app.groups.active_group().tabs.len());
    let first = (spelled.join("first.txt"), None);
    cx.update(|cx| crate::windows::open_workspace(spelled.clone(), Some(first), cx));
    let spelled = std::path::absolute(&spelled).unwrap();
    assert!(cx.update(|cx| cx.global::<crate::windows::Windows>().is_loading(&spelled)));
    let later = (spelled.join("later.txt"), None);
    cx.update(|cx| crate::windows::open_workspace(spelled.clone(), Some(later), cx));
    windows_loaded(cx, &spelled);
    windows_shows(cx, &existing, "later.txt");
    assert_eq!(windows_count(cx), 1, "no second window");
    let tabs = cx.update(|cx| existing.read(cx).unwrap().app.groups.active_group().tabs.len());
    assert_eq!(tabs, tabs_before + 2, "both files are open in the existing window");
}

/// A Dock click does nothing while a window is open.
#[test]
fn gui_windows_c_reopen_only_without_windows() {
    assert!(crate::windows::reopen_wanted(false));
    assert!(!crate::windows::reopen_wanted(true));
}

// gui_windows-d: Open Recent through the registry.

/// Opens a second window whose `App` has a state dir with `recent` (most recent first) in
/// `recent.toml`, so its Open Recent lists them.
fn windows_open_with_recent(
    cx: &mut TestAppContext,
    dir: &std::path::Path,
    state: &std::path::Path,
    recent: &[&std::path::Path],
) -> gpui::WindowHandle<Root> {
    std::fs::create_dir_all(state).unwrap();
    let list: Vec<String> = recent
        .iter()
        .rev()
        .map(|p| format!("[[workspace]]\npath = {:?}\n", p.to_str().unwrap()))
        .collect();
    std::fs::write(state.join("recent.toml"), list.join("\n")).unwrap();
    let mut app = Loaded::scratch(dir, None).unwrap().into_app_gui();
    app.state_dir = Some(state.to_path_buf());
    app.begin();
    let opening = cx.update(|cx| crate::windows::open_window(app, None, cx));
    cx.foreground_executor().block_test(opening).unwrap()
}

/// Ctrl+R in `root`, waits for the picker, and returns its entries as (path, has a window mark).
fn windows_recent_marks(cx: &mut TestAppContext, root: &gpui::WindowHandle<Root>) -> Vec<(std::path::PathBuf, bool)> {
    windows_run(cx, root, Command::OpenRecentWorkspace);
    for _ in 0..1000 {
        cx.run_until_parked();
        let marks = cx.update(|cx| {
            root.update(cx, |r, _, _| {
                r.app.pump_app_events();
                r.app
                    .recent
                    .picker
                    .as_ref()
                    .map(|p| p.iter().map(|e| (e.path.clone(), e.gui_window)).collect::<Vec<_>>())
            })
            .unwrap()
        });
        if let Some(marks) = marks {
            return marks;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the recent picker never opened");
}

/// Picks `name`'s row in the open picker (filter, Enter).
fn windows_recent_pick(cx: &mut TestAppContext, root: &gpui::WindowHandle<Root>, name: &str) {
    let mut vcx = gpui::VisualTestContext::from_window((*root).into(), cx);
    vcx.simulate_input(name);
    vcx.simulate_keystrokes("enter");
    vcx.run_until_parked();
}

/// Open Recent in a window: the picker marks the workspaces the registry has windows for; picking
/// one with a window focuses it and opens nothing, picking another opens a new window with its
/// own `App` on that folder. Every window's `App` has its own root.
#[gpui::test]
fn gui_windows_d_open_recent_focuses_or_opens(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let base = tempfile::tempdir().unwrap();
    let make = |n: &str| {
        let p = base.path().join(n);
        std::fs::create_dir_all(&p).unwrap();
        std::fs::canonicalize(&p).unwrap()
    };
    let (a, b, c, d) = (make("alpha"), make("bravo"), make("charlie"), make("delta"));
    let first = windows_open(cx, &a);
    let second = windows_open_with_recent(cx, &b, &base.path().join("state"), &[&a, &c, &d]);
    assert_ne!(
        root_dir(&first, cx),
        root_dir(&second, cx),
        "each window has its own workspace"
    );
    cx.update(|cx| crate::windows::open_workspace(c.clone(), None, cx));
    windows_settle(cx, 3);
    let marks = windows_recent_marks(cx, &second);
    let has = |p: &std::path::Path| marks.iter().find(|(m, _)| m == p).map(|(_, w)| *w);
    assert_eq!(has(&a), Some(true));
    assert_eq!(has(&c), Some(true));
    assert_eq!(has(&d), Some(false));
    assert_eq!(has(&b), None, "the current workspace isn't listed");

    // A workspace with a window: focused, no new window.
    windows_recent_pick(cx, &second, "alpha");
    for _ in 0..100 {
        cx.run_until_parked();
        if cx.update(|cx| crate::windows::active_root(cx)) == Some(first) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(cx.update(|cx| crate::windows::active_root(cx)), Some(first));
    assert_eq!(windows_count(cx), 3, "focused, not opened");

    // One without: a new window.
    let _ = windows_recent_marks(cx, &second);
    windows_recent_pick(cx, &second, "delta");
    windows_settle(cx, 4);
    let opened = windows_on(cx, &d);
    assert_eq!(root_dir(&opened, cx), d);

    // A window closed: the next listing no longer marks its workspace.
    let on_c = windows_on(cx, &c);
    windows_run(cx, &on_c, Command::CloseWindow);
    windows_settle(cx, 3);
    let marks = windows_recent_marks(cx, &second);
    let has = |p: &std::path::Path| marks.iter().find(|(m, _)| m == p).map(|(_, w)| *w);
    assert_eq!(has(&c), Some(false), "its window is gone");
    assert_eq!(has(&a), Some(true));
    assert_eq!(has(&d), Some(true));
}

/// A closed window's `Root` (and so its `App`) is freed: nothing registered at open (the app-quit
/// hook, the close handler) keeps it alive.
#[gpui::test]
fn gui_windows_d_a_closed_window_frees_its_root(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let _first = windows_open(cx, one.path());
    cx.update(|cx| crate::windows::open_workspace(two.path().to_path_buf(), None, cx));
    windows_settle(cx, 2);
    let second = windows_on(cx, two.path());
    let weak = cx.update(|cx| second.entity(cx).unwrap().downgrade());
    windows_run(cx, &second, Command::CloseWindow);
    windows_settle(cx, 1);
    for _ in 0..1000 {
        cx.run_until_parked();
        if weak.upgrade().is_none() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the closed window's Root is still alive");
}

/// Close Window removes the window at once and shuts its `App` down in the background, once: the
/// shutdown is held here, yet the window is gone and the other keeps working; released, it runs
/// to its end and nothing is left for the program's end to wait for.
#[gpui::test]
fn gui_windows_d_close_does_not_wait_for_the_shutdown(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = windows_open(cx, one.path());
    cx.update(|cx| crate::windows::open_workspace(two.path().to_path_buf(), None, cx));
    windows_settle(cx, 2);
    let second = windows_on(cx, two.path());
    let hold: crate::windows::Hold = std::rc::Rc::new(std::cell::RefCell::new((true, None)));
    cx.update(|cx| crate::windows::hold_shutdowns(hold.clone(), cx));
    windows_run(cx, &second, Command::CloseWindow);
    windows_settle(cx, 1);
    assert_eq!(
        cx.update(|cx| crate::windows::pending_shutdowns(cx)),
        1,
        "still shutting down"
    );
    windows_run(cx, &first, Command::NewUntitledFile);
    assert_eq!(windows_count(cx), 1, "the other window works meanwhile");
    let waker = {
        let mut gate = hold.borrow_mut();
        gate.0 = false;
        gate.1.take()
    };
    waker.expect("the shutdown is waiting").wake();
    for _ in 0..1000 {
        cx.run_until_parked();
        if cx.update(|cx| crate::windows::pending_shutdowns(cx)) == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(
        cx.update(|cx| crate::windows::pending_shutdowns(cx)),
        0,
        "the shutdown finished"
    );
    assert_eq!(cx.update(crate::windows::wait_shutdowns), 0, "nothing left to wait for");
}

/// A repository with 60 commits, opened with its Git History section showing.
fn side_padding_repo(cx: &mut TestAppContext) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    side_padding_repo_with(cx, false)
}

/// `side_padding_repo`, with `a.txt` changed after the last commit when `dirty` (it shows a git letter).
fn side_padding_repo_with(
    cx: &mut TestAppContext,
    dirty: bool,
) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let root_dir = dir.path();
    git(root_dir, &["init", "-q", "-b", "main"]);
    std::fs::write(root_dir.join("a.txt"), "0\n").unwrap();
    git(root_dir, &["add", "-A"]);
    for i in 0..60 {
        std::fs::write(root_dir.join("a.txt"), format!("{i}\n")).unwrap();
        git(
            root_dir,
            &["commit", "-qa", "-m", &format!("commit {i}"), "--allow-empty"],
        );
    }
    if dirty {
        std::fs::write(root_dir.join("a.txt"), "changed\n").unwrap();
    }
    let (root, mut cx) = open_dir(cx, root_dir, &root_dir.join("a.txt"));
    until(&root, &mut cx, |a| {
        !a.git.running() && a.git.status.is_some() && a.git_history.commits.len() >= 60
    });
    cx.run_until_parked();
    (root, cx, dir)
}

/// A history section's divider is a 1 px line on its header's top edge: a press on the line (or
/// within the grab band around it) starts a divider drag, and one just below the band hits the
/// header, which collapses the section.
#[gpui::test]
fn gui_side_padding_the_divider_line_drags_and_the_header_below_it_collapses(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = side_padding_repo(cx);
    let g = region_of(&root, &cx, |k| matches!(k, side::RegionKind::GitHistory { .. }));
    let line = divider_point(&root, &cx, g.first);
    press(&mut cx, line, 1);
    assert!(
        root.read_with(&cx, |r, _| r.app.side_dragging()),
        "a press on the line starts the divider drag"
    );
    release(&mut cx, line);
    cx.run_until_parked();
    assert!(
        !root.read_with(&cx, |r, _| r.app.git_history.collapsed()),
        "and does not toggle"
    );
    // The band's upper half overflows into the list above: it takes the press too.
    let above = line - point(gpui::px(0.), gpui::px(crate::style::SASH_GRAB / 2. - 1.));
    press(&mut cx, above, 1);
    assert!(
        root.read_with(&cx, |r, _| r.app.side_dragging()),
        "a press in the band's upper half starts the drag, not a list row's click"
    );
    release(&mut cx, above);
    cx.run_until_parked();
    // `target_at` agrees, 1 px above the line (inside the region above) for both sections.
    let s = side_state(&root, &cx);
    let file = region_of(&root, &cx, |k| matches!(k, side::RegionKind::FileHistory { .. }));
    let above = |n: usize| {
        let at = divider_point(&root, &cx, n);
        s.layout.target_at(at - point(gpui::px(0.), gpui::px(1.)), &s)
    };
    assert_eq!(above(g.first), jed::gui::MouseTarget::HistoryDivider);
    assert_eq!(above(file.first), jed::gui::MouseTarget::FileHistoryDivider);
    let below = line + point(gpui::px(0.), gpui::px(crate::style::SASH_GRAB / 2. + 1.));
    click_at(&mut cx, below);
    assert!(
        root.read_with(&cx, |r, _| r.app.git_history.collapsed()),
        "just below the band is the header"
    );
}

/// The first history row is directly under the 22 px header, with no divider row between.
#[gpui::test]
fn gui_side_padding_the_first_history_row_is_under_the_header(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = side_padding_repo(cx);
    let g = region_of(&root, &cx, |k| matches!(k, side::RegionKind::GitHistory { .. }));
    let s = side_state(&root, &cx);
    let top = s.layout.body_top + gpui::px(ROW_H * g.first as f32);
    let x = s.layout.left + gpui::px(40.);
    let at = |dy: f32| s.layout.target_at(point(x, top + gpui::px(dy)), &s);
    assert_eq!(at(ROW_H - 1.), jed::gui::MouseTarget::HistoryHeader);
    assert_eq!(at(ROW_H + 1.), jed::gui::MouseTarget::HistoryRow(0));
    let h = root.update(&mut cx, |r, _| r.app.side_explorer(s.layout.rows).history.unwrap());
    assert_eq!(h.list_rows(), g.rows - 1, "the divider's row went to the list");
}

/// With the list scrolled by a fraction of a row, a row's hit test follows where it is painted:
/// the first row's visible part is the top `ROW_H - shift` px of the list.
#[gpui::test]
fn gui_side_padding_a_pixel_scrolled_row_is_hit_where_it_is_painted(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = side_padding_repo(cx);
    let g = region_of(&root, &cx, |k| matches!(k, side::RegionKind::GitHistory { .. }));
    let at = row_point(&root, &cx, g.first + 3);
    root.update_in(&mut cx, |r, _, cx| r.side_wheel(0., -0.5, at, cx));
    cx.run_until_parked();
    let g = region_of(&root, &cx, |k| matches!(k, side::RegionKind::GitHistory { .. }));
    let side::RegionKind::GitHistory { top, shift, .. } = g.kind else {
        unreachable!()
    };
    assert!(shift > 0, "the wheel scrolled by a fraction of a row");
    let s = side_state(&root, &cx);
    let list = s.layout.body_top + gpui::px(ROW_H * (g.first + 1) as f32);
    let x = s.layout.left + gpui::px(40.);
    let at = |dy: f32| s.layout.target_at(point(x, list + gpui::px(dy)), &s);
    let shift = f32::from(shift);
    assert_eq!(
        at(0.),
        jed::gui::MouseTarget::HistoryRow(top),
        "the row's visible part is at the list's top"
    );
    assert_eq!(at(ROW_H - shift - 1.), jed::gui::MouseTarget::HistoryRow(top));
    assert_eq!(at(ROW_H - shift + 1.), jed::gui::MouseTarget::HistoryRow(top + 1));
    // The painted rows agree: a real click (routed by the drawn row's own listener) just under
    // the first drawn row's bottom opens the second commit, not the unshifted grid's first.
    assert_eq!(top, 0, "the test expects the newest commit first");
    click_at(&mut cx, point(x, list + gpui::px(ROW_H - shift + 1.)));
    // The commit's text loads in the background: settle on the commit expected.
    until(&root, &mut cx, |a| {
        a.active_buffer()
            .is_some_and(|b| b.rope.to_string().contains("commit 58"))
    });
    let text = root.update(&mut cx, |r, _| r.app.active_buffer().unwrap().rope.to_string());
    assert!(
        !text.contains("commit 59"),
        "not the unshifted grid's first row: {text}"
    );
}

/// A divider drag lands the section's top on the row boundary nearest the pointer: a press on
/// the line changes nothing, and dragging to a boundary sets the height to match.
#[gpui::test]
fn gui_side_padding_a_divider_drag_lands_on_the_boundary_under_the_pointer(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = side_padding_repo(cx);
    let g = region_of(&root, &cx, |k| matches!(k, side::RegionKind::GitHistory { .. }));
    let line = divider_point(&root, &cx, g.first);
    let drag_to = |cx: &mut VisualTestContext, to: Point<Pixels>| {
        press(cx, line, 1);
        cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
        release(cx, to);
        cx.run_until_parked();
    };
    // A few px either side of the line: no change.
    drag_to(&mut cx, line + point(gpui::px(0.), gpui::px(3.)));
    assert_eq!(
        region_of(&root, &cx, |k| matches!(k, side::RegionKind::GitHistory { .. })).rows,
        g.rows
    );
    drag_to(&mut cx, line - point(gpui::px(0.), gpui::px(3.)));
    assert_eq!(
        region_of(&root, &cx, |k| matches!(k, side::RegionKind::GitHistory { .. })).rows,
        g.rows
    );
    // Three rows up (a little short of the boundary): the section grew by three rows.
    drag_to(&mut cx, line - point(gpui::px(0.), gpui::px(ROW_H * 3. - 4.)));
    let after = region_of(&root, &cx, |k| matches!(k, side::RegionKind::GitHistory { .. }));
    assert_eq!(after.rows, g.rows + 3);
    assert_eq!(after.first, g.first - 3, "its top edge is where the pointer was");
}

/// A collapsed history section is just its header: no blank row under it, and the row its divider
/// would have taken goes to the tree above.
#[gpui::test]
fn gui_side_padding_a_collapsed_history_section_is_one_row(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = side_padding_repo(cx);
    let is_git = |k: &side::RegionKind| matches!(k, side::RegionKind::GitHistory { .. });
    let is_tree = |k: &side::RegionKind| matches!(k, side::RegionKind::Tree { .. });
    let (tree, git) = (region_of(&root, &cx, is_tree), region_of(&root, &cx, is_git));
    let at = row_point(&root, &cx, git.first);
    click_at(&mut cx, at);
    assert!(root.read_with(&cx, |r, _| r.app.git_history.collapsed()));
    let (tree_after, git_after) = (region_of(&root, &cx, is_tree), region_of(&root, &cx, is_git));
    assert_eq!(git_after.rows, 1, "just the header");
    let file = region_of(&root, &cx, |k| matches!(k, side::RegionKind::FileHistory { .. }));
    assert_eq!(
        tree_after.rows,
        side_state(&root, &cx).layout.rows - file.rows - 1,
        "the tree has every row but File History's and the header"
    );
    assert!(
        tree_after.rows > tree.rows,
        "the collapsed section's rows went to the tree"
    );
    assert_eq!(
        git_after.first + git_after.rows,
        side_state(&root, &cx).layout.rows,
        "the header is the panel's last row"
    );
    // The header is still the toggle: a click on its row opens the section again.
    let at = row_point(&root, &cx, git_after.first);
    click_at(&mut cx, at);
    assert!(!root.read_with(&cx, |r, _| r.app.git_history.collapsed()));
    assert_eq!(region_of(&root, &cx, is_git).rows, git.rows);
}

/// Dragging File History's divider with Git History collapsed under it still lands on the row
/// under the pointer (the drag counts in the core's rows, where a collapsed section is two).
#[gpui::test]
fn gui_side_padding_a_divider_drag_above_a_collapsed_section_lands_under_the_pointer(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = side_padding_repo(cx);
    let is_git = |k: &side::RegionKind| matches!(k, side::RegionKind::GitHistory { .. });
    let is_file = |k: &side::RegionKind| matches!(k, side::RegionKind::FileHistory { .. });
    let git = region_of(&root, &cx, is_git);
    let at = row_point(&root, &cx, git.first);
    click_at(&mut cx, at);
    assert!(root.read_with(&cx, |r, _| r.app.git_history.collapsed()));
    let file = region_of(&root, &cx, is_file);
    let line = divider_point(&root, &cx, file.first);
    press(&mut cx, line, 1);
    let to = line - point(gpui::px(0.), gpui::px(ROW_H * 3. - 4.));
    cx.simulate_mouse_move(to, gpui::MouseButton::Left, Modifiers::default());
    release(&mut cx, to);
    cx.run_until_parked();
    let after = region_of(&root, &cx, is_file);
    assert_eq!(after.first, file.first - 3, "its top edge is where the pointer was");
    assert_eq!(after.rows, file.rows + 3);
    assert_eq!(
        region_of(&root, &cx, is_git).rows,
        1,
        "the collapsed header stays one row"
    );
}

/// The bounds `side::probe` recorded under `name` in `side::PAINTED` on the last frame.
fn painted(name: &str) -> gpui::Bounds<Pixels> {
    side::PAINTED
        .with(|p| p.borrow().get(name).copied())
        .unwrap_or_else(|| panic!("{name} was painted"))
}

/// A nested tree row's name starts 8 px right of its parent's, as painted (`SIDE_INDENT`).
#[gpui::test]
fn gui_side_padding_a_nested_tree_row_is_indented_by_eight_px(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open(cx, "hello");
    until(&root, &mut cx, |a| a.explorer.row_count() == 2);
    let at = row_point(&root, &cx, 0);
    click_at(&mut cx, at);
    until(&root, &mut cx, |a| a.explorer.row_count() == 3);
    // Rows: sub (depth 0), sub/x.txt (depth 1), a.txt (depth 0).
    let dir = painted("explorer-name-0");
    let nested = painted("explorer-name-1");
    let top = painted("explorer-name-2");
    assert_eq!(nested.left() - dir.left(), gpui::px(8.), "one level in");
    assert_eq!(dir.left(), top.left(), "depth-0 names line up");
}

/// A row's trailing mark (the git letter) reaches into the scroll bar's track: the bar overlays
/// the row instead of the row stopping short of it.
#[gpui::test]
fn gui_side_padding_a_rows_trailing_mark_reaches_under_the_scroll_bar(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = side_padding_repo_with(cx, true);
    until(&root, &mut cx, |a| {
        a.git
            .status
            .as_ref()
            .is_some_and(|s| s.decoration(&s.repo.workdir.join("a.txt")).is_some())
    });
    cx.run_until_parked();
    let s = side_state(&root, &cx);
    let letter = painted("explorer-letter-0");
    let right = s.layout.left + s.layout.width;
    let track = gpui::px(crate::style::SASH_W + crate::style::BAR_W);
    assert!(letter.right() > right - track, "the letter ends under the bar's track");
    assert!(right - letter.right() < track);
}

/// The tab bar is as tall as an explorer row (`style::ROW_H`), by definition, not by a second
/// literal that can drift.
#[test]
fn tab_height_is_the_explorer_row_height() {
    assert_eq!(crate::style::TAB_HEIGHT, crate::style::ROW_H);
}

// macos_app-d: files and folders from Finder (`on_open_urls`).

fn file_url(path: &std::path::Path) -> String {
    format!("file://{}", path.display())
}

/// A file URL opens in the window of the workspace holding it (no new window); a folder URL
/// raises its window; a non-file URL does nothing.
#[gpui::test]
fn gui_macos_app_d_file_url_opens_in_its_workspaces_window(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = windows_open(cx, one.path());
    cx.update(|cx| crate::windows::open_workspace(two.path().to_path_buf(), None, cx));
    windows_settle(cx, 2);
    std::fs::write(one.path().join("from_finder.txt"), "hi\n").unwrap();
    let file = std::fs::canonicalize(one.path().join("from_finder.txt")).unwrap();
    let urls = vec![
        "https://example.com/x".to_string(),
        "jed:something".to_string(),
        file_url(&file),
    ];
    cx.update(|cx| crate::windows::open_urls(urls, cx));
    windows_shows(cx, &first, "from_finder.txt");
    assert_eq!(windows_count(cx), 2, "no new window");
    // A folder URL focuses its window.
    let second = windows_on(cx, two.path());
    cx.update(|cx| second.update(cx, |_, window, _| window.activate_window()).unwrap());
    let dir = std::fs::canonicalize(one.path()).unwrap();
    cx.update(|cx| crate::windows::open_urls(vec![file_url(&dir)], cx));
    for _ in 0..100 {
        cx.run_until_parked();
        if cx.update(|cx| crate::windows::active_root(cx)) == Some(first) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(cx.update(|cx| crate::windows::active_root(cx)), Some(first));
    assert_eq!(windows_count(cx), 2);
}

/// Only non-file URLs: nothing opens and nothing panics.
#[gpui::test]
fn gui_macos_app_d_non_file_url_is_ignored(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let one = tempfile::tempdir().unwrap();
    windows_open(cx, one.path());
    let urls = vec![
        "https://example.com/a.txt".to_string(),
        "jed://x".to_string(),
        "x".to_string(),
    ];
    cx.update(|cx| crate::windows::open_urls(urls, cx));
    cx.run_until_parked();
    assert_eq!(windows_count(cx), 1);
}

/// Two files of one folder with no window give one new window, showing both.
#[gpui::test]
fn gui_macos_app_d_two_files_of_one_folder_give_one_window(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    windows_open(cx, one.path());
    std::fs::write(two.path().join("x.txt"), "x\n").unwrap();
    std::fs::write(two.path().join("y.txt"), "y\n").unwrap();
    let dir = std::fs::canonicalize(two.path()).unwrap();
    let urls = vec![file_url(&dir.join("x.txt")), file_url(&dir.join("y.txt"))];
    cx.update(|cx| crate::windows::open_urls(urls, cx));
    windows_settle(cx, 2);
    let new = windows_on(cx, two.path());
    windows_shows(cx, &new, "y.txt");
    let titles = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            new.update(cx, |root, _, _| {
                root.app.pump_app_events();
                let group = root.app.groups.active;
                root.app
                    .tab_bar_model(group)
                    .map(|m| m.tabs.into_iter().map(|t| t.title).collect::<Vec<_>>())
                    .unwrap_or_default()
            })
            .unwrap()
        })
    };
    for _ in 0..1000 {
        if titles(cx).iter().any(|t| t.contains("x.txt")) {
            break;
        }
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let titles = titles(cx);
    assert!(titles.iter().any(|t| t.contains("x.txt")), "x.txt is a tab: {titles:?}");
    assert!(titles.iter().any(|t| t.contains("y.txt")), "y.txt is a tab: {titles:?}");
    // Let any further route finish: still two windows.
    for _ in 0..20 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(windows_count(cx), 2);
}

/// A cold launch with a file URL: one window, the file's workspace; the loaded workspace's
/// `App` is never made. With only non-file URLs the loaded workspace's window opens.
#[gpui::test]
fn gui_macos_app_d_cold_launch_with_urls_gives_one_window(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (loaded, target) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(target.path().join("t.txt"), "t\n").unwrap();
    let file = std::fs::canonicalize(target.path()).unwrap().join("t.txt");
    let loader: crate::windows::Loader =
        std::sync::Arc::new(|path, file| Loaded::scratch(&path, file.as_ref().map(|(f, _)| f.as_path())));
    let loaded_dir = loaded.path().to_path_buf();
    let first = move || (Loaded::scratch(&loaded_dir, None).unwrap().into_app_gui(), None);
    let made = std::rc::Rc::new(std::cell::Cell::new(false));
    let flag = made.clone();
    let tracked = {
        let first = first.clone();
        move || {
            flag.set(true);
            first()
        }
    };
    let task = cx.update(|cx| {
        crate::windows::init(loader.clone(), None, cx);
        crate::windows::launch(vec!["https://example.com".into(), file_url(&file)], tracked, cx)
    });
    assert!(task.is_none(), "the URLs are the first window");
    windows_settle(cx, 1);
    let only = windows_on(cx, target.path());
    windows_shows(cx, &only, "t.txt");
    assert!(!made.get(), "the loaded workspace was not started");
    assert_eq!(windows_count(cx), 1);
}

/// A cold launch whose only URLs are not files opens the loaded workspace's window.
#[gpui::test]
fn gui_macos_app_d_cold_launch_with_other_urls_opens_the_loaded_window(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let loaded = tempfile::tempdir().unwrap();
    let loader: crate::windows::Loader =
        std::sync::Arc::new(|path, file| Loaded::scratch(&path, file.as_ref().map(|(f, _)| f.as_path())));
    let dir = loaded.path().to_path_buf();
    let task = cx.update(|cx| {
        crate::windows::init(loader, None, cx);
        crate::windows::launch(
            vec!["https://example.com".into()],
            move || (Loaded::scratch(&dir, None).unwrap().into_app_gui(), None),
            cx,
        )
    });
    cx.foreground_executor()
        .block_test(task.expect("the loaded window"))
        .unwrap();
    assert_eq!(windows_count(cx), 1);
    let only = windows_on(cx, loaded.path());
    assert_eq!(root_dir(&only, cx), std::fs::canonicalize(loaded.path()).unwrap());
}

/// A cold launch whose file URL's workspace can't load must not leave the program running with
/// no window: it quits (nothing else is loading and no window is open).
#[gpui::test]
fn gui_macos_app_d_failed_url_launch_quits(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let loader: crate::windows::Loader = std::sync::Arc::new(|_, _| Err("no".to_string()));
    let task = cx.update(|cx| {
        crate::windows::init(loader, None, cx);
        crate::windows::launch(
            vec!["file:///no/such/place/a.txt".into()],
            || unreachable!("the URLs are the first window"),
            cx,
        )
    });
    assert!(task.is_none());
    for _ in 0..1000 {
        cx.run_until_parked();
        if cx.update(crate::windows::quits) > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(cx.update(crate::windows::quits), 1);
    assert_eq!(windows_count(cx), 0);
}

/// A cold launch with two URLs: the first workspace fails to load before the second URL has
/// resolved. The program must not quit meanwhile, and the second file's window opens.
#[gpui::test]
fn gui_macos_app_d_failed_first_url_does_not_quit_before_the_second_resolves(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (bad, good) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(bad.path().join("a.txt"), "a\n").unwrap();
    std::fs::write(good.path().join("b.txt"), "b\n").unwrap();
    let bad_dir = std::fs::canonicalize(bad.path()).unwrap();
    let good_file = std::fs::canonicalize(good.path()).unwrap().join("b.txt");
    let (failed_tx, failed_rx) = std::sync::mpsc::channel();
    let failing = bad_dir.clone();
    let loader: crate::windows::Loader = std::sync::Arc::new(move |path, file| {
        if path == failing {
            let _ = failed_tx.send(());
            return Err("no".to_string());
        }
        Loaded::scratch(&path, file.as_ref().map(|(f, _)| f.as_path()))
    });
    let gate = cx.update(|cx| {
        crate::windows::init(loader, None, cx);
        let gate = crate::windows::gate_resolve(good_file.clone(), cx);
        let urls = vec![file_url(&bad_dir.join("a.txt")), file_url(&good_file)];
        let task = crate::windows::launch(urls, || unreachable!("the URLs are the first window"), cx);
        assert!(task.is_none());
        gate
    });
    // The failure has been handled once the loader ran and the executor went idle.
    for _ in 0..1000 {
        cx.run_until_parked();
        if failed_rx.try_recv().is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    for _ in 0..20 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(cx.update(crate::windows::quits), 0, "the second URL is still resolving");
    gate.send(()).unwrap();
    windows_settle(cx, 1);
    let only = windows_on(cx, good.path());
    windows_shows(cx, &only, "b.txt");
    assert_eq!(cx.update(crate::windows::quits), 0);
}

// image_viewer-c: image tabs painted natively. The group shows a `GroupContent::Image`: the core's
// frame converted to BGRA once and painted centred at device resolution (`image::LaidImage`); the
// zoom / pan live in the core's `ImageTab`, so the status bar agrees; Ctrl+wheel (Cmd on macOS) and
// a pinch zoom around the pointer, the wheel and a drag pan.

/// A window with a 4000 x 2000 PNG (half transparent) open in an image tab, drawn.
fn open_image(cx: &mut TestAppContext) -> (Entity<Root>, VisualTestContext, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "x").unwrap();
    let png = dir.path().join("pic.png");
    image::RgbaImage::from_fn(4000, 2000, |x, y| {
        image::Rgba([(x / 16) as u8, (y / 8) as u8, 90, if x < 2000 { 255 } else { 100 }])
    })
    .save(&png)
    .unwrap();
    let (root, mut cx) = open_dir(cx, dir.path(), &file);
    root.update(&mut cx, |r, _| r.app.open_path(png.clone(), None));
    until(&root, &mut cx, |a| {
        a.active_image().is_some_and(|i| i.path == png && i.frame.is_some())
    });
    // A frame this big converts on a blocking thread: the group shows its status until then.
    for _ in 0..30_000 {
        pump_and_paint(&root, &mut cx);
        if root.read_with(&cx, |r, _| !r.img.painted.is_empty()) {
            return (root, cx, dir);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the picture was never painted");
}

/// The image group and where its picture was painted.
fn image_painted(
    root: &Entity<Root>,
    cx: &VisualTestContext,
) -> (jed::gui::GroupId, gpui::Bounds<Pixels>, gpui::Bounds<Pixels>) {
    root.read_with(cx, |r, _| {
        let g = r
            .frame
            .as_ref()
            .unwrap()
            .area
            .groups
            .iter()
            .find(|g| g.content == jed::gui::GroupContent::Image)
            .expect("a group shows the image");
        let p = r.img.painted.get(&g.id).expect("the picture was painted");
        assert_eq!(p.pixels, (4000, 2000));
        (g.id, g.rect, p.picture)
    })
}

fn zoom_label(root: &Entity<Root>, cx: &VisualTestContext) -> String {
    root.read_with(cx, |r, _| r.app.active_image().unwrap().zoom_label())
}

fn ctrl_wheel(cx: &mut VisualTestContext, at: Point<Pixels>, lines: f32) {
    let modifiers = if cfg!(target_os = "macos") {
        Modifiers {
            platform: true,
            ..Default::default()
        }
    } else {
        Modifiers {
            control: true,
            ..Default::default()
        }
    };
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Lines(point(0., lines)),
        modifiers,
        ..Default::default()
    });
    cx.run_until_parked();
}

#[gpui::test]
fn gui_image_viewer_paints_the_picture_fitted_and_centred(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_image(cx);
    let (_, rect, pic) = image_painted(&root, &cx);
    // Fit: the 2:1 picture spans the view's width and is centred vertically.
    assert!((pic.size.width - rect.size.width).abs() < px(1.), "{pic:?} in {rect:?}");
    assert!((pic.size.width / pic.size.height - 2.0).abs() < 0.01);
    assert!((pic.center().y - rect.center().y).abs() < px(1.));
    assert!((pic.center().x - rect.center().x).abs() < px(1.));
    // The status bar's zoom is the one painted.
    let pct = (f32::from(pic.size.width) * cx.update(|w, _| w.scale_factor()) / 4000. * 100.).round();
    assert_eq!(zoom_label(&root, &cx), format!("Fit ({pct}%)"));
}

/// The id of the converted image cached for group `g`.
fn image_render_id(root: &Entity<Root>, cx: &VisualTestContext, g: jed::gui::GroupId) -> Option<usize> {
    root.read_with(cx, |r, _| r.img.render_id(g))
}

#[gpui::test]
fn gui_image_viewer_converts_each_frame_once(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_image(cx);
    let (g, ..) = image_painted(&root, &cx);
    let first = image_render_id(&root, &cx, g).expect("converted");
    pump_and_paint(&root, &mut cx);
    run(&root, &mut cx, Command::ImageActualSize);
    assert_eq!(
        image_render_id(&root, &cx, g),
        Some(first),
        "zooming reuses the conversion"
    );
    // The tab's closing drops it, a few layout passes later: ask for each one, as a pump with
    // nothing to redraw lays out nothing.
    run(&root, &mut cx, Command::CloseTab);
    for _ in 0..4 {
        root.update(&mut cx, |_, cx| cx.notify());
        pump_and_paint(&root, &mut cx);
    }
    assert_eq!(image_render_id(&root, &cx, g), None);
}

#[gpui::test]
fn gui_image_viewer_ctrl_wheel_zooms_around_the_pointer(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_image(cx);
    let (_, rect, fit) = image_painted(&root, &cx);
    let at = rect.center() + point(px(60.), px(20.));
    // The picture's point under the pointer, as fractions of the picture.
    let frac = |p: gpui::Bounds<Pixels>| ((at.x - p.left()) / p.size.width, (at.y - p.top()) / p.size.height);
    let before = frac(fit);
    ctrl_wheel(&mut cx, at, 20.);
    let (_, _, zoomed) = image_painted(&root, &cx);
    assert!(zoomed.size.width > fit.size.width * 2., "zoomed in: {zoomed:?}");
    let after = frac(zoomed);
    assert!(
        (before.0 - after.0).abs() < 0.002 && (before.1 - after.1).abs() < 0.002,
        "{before:?} {after:?}"
    );
    assert!(!zoom_label(&root, &cx).starts_with("Fit"), "{}", zoom_label(&root, &cx));
    ctrl_wheel(&mut cx, at, -10.);
    let (_, _, back) = image_painted(&root, &cx);
    assert!(back.size.width < zoomed.size.width);
}

#[gpui::test]
fn gui_image_viewer_pinch_zooms_around_the_pointer(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_image(cx);
    let (_, rect, fit) = image_painted(&root, &cx);
    let at = rect.center() + point(px(-40.), px(0.));
    // (On an axis the picture still fits, it stays centred: the point under the pointer holds only
    // where it can.)
    let frac = |p: gpui::Bounds<Pixels>| ((at.x - p.left()) / p.size.width, (at.y - p.top()) / p.size.height);
    let before = frac(fit);
    for _ in 0..4 {
        cx.simulate_event(gpui::PinchEvent {
            position: at,
            delta: 0.5,
            ..Default::default()
        });
    }
    cx.run_until_parked();
    let (_, _, zoomed) = image_painted(&root, &cx);
    assert!(zoomed.size.width > fit.size.width * 3., "{zoomed:?}");
    let after = frac(zoomed);
    assert!((before.0 - after.0).abs() < 0.002 && (before.1 - after.1).abs() < 0.002);
}

#[gpui::test]
fn gui_image_viewer_drag_pans_with_the_grab_pointer_and_the_wheel_pans(cx: &mut TestAppContext) {
    let rt = runtime();
    let _entered = rt.enter();
    let (root, mut cx, _dir) = open_image(cx);
    run(&root, &mut cx, Command::ImageActualSize);
    let (_, rect, big) = image_painted(&root, &cx);
    assert!(big.size.width > rect.size.width, "100% is bigger than the view");
    let sf = cx.update(|w, _| w.scale_factor());
    let shape = |root: &Entity<Root>, cx: &VisualTestContext| root.read_with(cx, |r, _| r.pointer);
    let at = rect.center();
    pointer(&root, &mut cx, Pointer::Moved, at);
    assert_eq!(shape(&root, &cx), jed::gui::Pointer::Named("grab"));
    pointer(&root, &mut cx, Pointer::Down, at);
    assert_eq!(shape(&root, &cx), jed::gui::Pointer::Named("grabbing"));
    pointer(&root, &mut cx, Pointer::Drag, at + point(px(-50.), px(-30.)));
    pump_and_paint(&root, &mut cx);
    let (_, _, moved) = image_painted(&root, &cx);
    // The picture followed the pointer (the vertical clamp may hold it: 1000 px fits the view).
    assert!(
        (moved.left() - big.left() + px(50.)).abs() < px(1. / sf),
        "{big:?} -> {moved:?}"
    );
    pointer(&root, &mut cx, Pointer::Up, at + point(px(-50.), px(-30.)));
    assert_eq!(shape(&root, &cx), jed::gui::Pointer::Named("grab"));
    // The wheel pans: plain moves the picture vertically if it can; Shift sideways.
    let x0 = moved.left();
    // Plain wheel: a horizontal delta pans sideways (the picture is wider than the view at 100%).
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(point(px(-40.), px(0.))),
        ..Default::default()
    });
    cx.run_until_parked();
    let (_, _, plain) = image_painted(&root, &cx);
    assert!(plain.left() < x0, "a horizontal wheel delta moved the picture left");
    let (x0, y0) = (plain.left(), plain.top());
    cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-40.))),
        modifiers: Modifiers {
            shift: true,
            ..Default::default()
        },
        ..Default::default()
    });
    cx.run_until_parked();
    let (_, _, panned) = image_painted(&root, &cx);
    assert!(panned.left() < x0, "shift+wheel moved the picture sideways");
    assert_eq!(panned.top(), y0);
}
