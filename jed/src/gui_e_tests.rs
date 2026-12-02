//! gui-e, jed's half ("the window, runtime and editor"): what the `jed::gui` facade gives jed-gui.
//! A scratch start (`Loaded::scratch`) builds an `App` without a terminal; the editor's rows come
//! from `App::group_layout` and match what the TUI draws (the TUI paints from the same
//! `editor_rows`); the event loop's pieces (`detach_events`, `deadline`, `handle_wake`,
//! `fire_due_timers`) drive a turn without borrowing the app across an await; `font_family` /
//! `font_size` layer like any setting; UTF-16 offsets convert for the input method.

use std::time::Duration;

use crate::buffer::pos::{self, ByteIdx};
use crate::command::{Command, Motion};
use crate::config::settings::{SettingsOverrides, layer};
use crate::edit::Settings;
use crate::editor_rows::RunKind;
use crate::{Loaded, app::App};

fn scratch_app(text: &str) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, text).unwrap();
    let loaded = Loaded::scratch(dir.path(), Some(&file)).expect("the scratch start loads");
    (dir, loaded.into_app_gui())
}

/// The scratch start has the file open and lays it out: numbered rows of runs, the cursor cell,
/// and a typed command shows up in the next layout.
#[tokio::test(flavor = "multi_thread")]
async fn gui_e_scratch_app_lays_out_the_editor() {
    let (_dir, mut app) = scratch_app("hello\nworld\n");
    app.begin();
    app.before_frame();
    let layout = app
        .group_layout(app.groups.active, 40, 8)
        .expect("a text tab is active");
    let rows = layout.text_rows().expect("a text tab is active");
    assert_eq!(rows.gutter_cols, 5);
    let text: Vec<String> = rows
        .rows
        .iter()
        .map(|r| r.runs.iter().map(|r| r.text.as_str()).collect())
        .collect();
    assert_eq!(&text[..2], ["hello", "world"]);
    assert_eq!(rows.rows[0].number.as_ref().unwrap().0, "   1 ");
    assert_eq!(rows.cursor, Some((0, 0)), "the primary cursor starts at the top");

    for motion in [Motion::Down, Motion::LineEnd] {
        app.test_execute(Command::Move { motion, select: false });
    }
    let layout = app.group_layout(app.groups.active, 40, 20).unwrap();
    let rows = layout.text_rows().expect("a text tab is active");
    assert_eq!(rows.cursor, Some((5, 1)));
    assert!(rows.rows[1].runs.iter().all(|r| r.kind == RunKind::Text));
}

/// A non-text active tab has no editor layout.
#[tokio::test(flavor = "multi_thread")]
async fn gui_e_no_layout_without_a_text_tab() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = Loaded::scratch(dir.path(), None).unwrap().into_app_gui();
    assert!(
        app.group_layout(app.groups.active, 40, 8).is_none(),
        "an empty workspace has no editor"
    );
}

/// The loop's pieces: results arrive through the detached source and go to `handle_wake`; with
/// nothing pending no timer fires.
#[tokio::test(flavor = "multi_thread")]
async fn gui_e_events_and_timers_drive_a_turn_without_borrowing_the_app() {
    let (_dir, mut app) = scratch_app("x\n");
    let mut source = app.detach_events();
    app.begin();
    assert_eq!(app.pump_app_events(), 0, "the receiver left the app");
    let mut woke = 0;
    while woke < 3 {
        let mut deadline = app.deadline();
        match tokio::time::timeout(Duration::from_secs(10), source.wait(&mut deadline)).await {
            Ok(Some(wake)) => {
                app.handle_wake(wake);
                woke += 1;
            }
            other => panic!("no wake within 10 s: {}", other.is_ok()),
        }
        app.before_frame();
    }
    while let Some(wake) = source.try_next() {
        app.handle_wake(wake);
    }
    assert!(app.take_redraw(), "results ask for a frame");
    assert!(!app.take_redraw(), "taking clears it");
    assert!(!app.should_quit());
    app.test_execute(Command::Quit);
    assert!(app.should_quit());
}

/// `fire_due_timers` runs exactly what is due, without waiting, and stops.
#[tokio::test(flavor = "multi_thread")]
async fn gui_e_due_timers_fire_without_waiting() {
    let (_dir, mut app) = scratch_app("x\n");
    app.begin();
    app.fire_due_timers();
    assert_eq!(app.fire_due_timers(), 0, "nothing is due twice");
    app.test_arm_fs_timer_now();
    assert_eq!(
        app.fire_due_timers(),
        1,
        "the due batch timer fires once and disarms itself"
    );
    assert_eq!(app.fire_due_timers(), 0);
}

/// `font_family` and `font_size`: defaults, layered (the workspace wins), clamped, and whole
/// numbers accepted in the file.
#[test]
fn gui_e_font_settings_layer_and_clamp() {
    let s = Settings::default();
    assert_eq!((s.font_family.as_str(), s.font_size), ("monospace", 14.0));
    let parse = |text: &str| -> SettingsOverrides {
        let file: toml::Table = toml::from_str(text).unwrap();
        file["settings"].clone().try_into().unwrap()
    };
    let user = parse("[settings]\nfont_family = \"Menlo\"\nfont_size = 16\n");
    let got = layer(&user, &SettingsOverrides::default());
    assert_eq!(
        (got.font_family.as_str(), got.font_size),
        ("Menlo", 16.0),
        "an integer is a size"
    );
    let ws = parse("[settings]\nfont_size = 12.5\n");
    let got = layer(&user, &ws);
    assert_eq!((got.font_family.as_str(), got.font_size), ("Menlo", 12.5));
    let huge = parse("[settings]\nfont_size = 500\n");
    assert_eq!(layer(&huge, &SettingsOverrides::default()).font_size, 96.0);
}

/// An input method's UTF-16 ranges map onto the buffer: the marked text of a composition round
/// trips through the document's offsets.
#[test]
fn gui_e_utf16_ranges_map_onto_the_buffer() {
    let buf = crate::buffer::Buffer::from_str("a😀é\nb");
    let rope = &buf.rope;
    let zero = ByteIdx(0);
    let end = ByteIdx(rope.len());
    assert_eq!(pos::byte_to_utf16(rope, zero, end), 1 + 2 + 1 + 1 + 1);
    let start = pos::utf16_to_byte(rope, zero, 1);
    let stop = pos::utf16_to_byte(rope, zero, 3);
    assert_eq!(rope.slice(start.0..stop.0).to_string(), "😀");
    assert_eq!(
        pos::utf16_to_byte(rope, zero, 2),
        start,
        "the middle of a surrogate pair"
    );
}

/// The window's layout (80 x 40 cells) with each text group's hit data, for the pointer helpers.
fn grid(app: &mut App) -> (crate::app::WorkspaceFrame, crate::app::GroupLayouts) {
    let frame = app.workspace_frame(80, 40);
    let mut layouts = crate::app::GroupLayouts::default();
    for g in &frame.groups {
        let l = app
            .group_layout(g.id, usize::from(g.editor.width), usize::from(g.editor.height))
            .expect("a text tab");
        layouts.push(l.hit);
    }
    (frame, layouts)
}

/// A click at text column `col`, row `row` of the focused group's editor.
fn click(
    app: &mut App,
    frame: &crate::app::WorkspaceFrame,
    layouts: &crate::app::GroupLayouts,
    col: usize,
    row: usize,
) {
    use crossterm::event::{MouseButton, MouseEventKind};
    let g = frame.group(app.groups.active).unwrap();
    let grid = layouts.get(g.id).expect("a laid-out text tab").grid;
    let at = (g.editor.x + (grid.gutter_cols + col) as u16, g.editor.y + row as u16);
    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    ] {
        let action = crate::mouse_target::MouseAction::new(kind.into(), 0);
        app.workspace_mouse(frame, layouts, None, at.0 as i32, at.1 as i32, action);
    }
}

/// A click asks for a repaint and goes through the same steps as any input: it ends a Cmd+D
/// session (`track_selections`) and a far jump is a Go Back stop.
#[tokio::test(flavor = "multi_thread")]
async fn gui_e_a_click_takes_the_input_steps() {
    let (_dir, mut app) = scratch_app("foo foo foo\n");
    app.begin();
    app.before_frame();
    let (g, layouts) = grid(&mut app);
    app.take_redraw();
    click(&mut app, &g, &layouts, 2, 0);
    assert!(app.take_redraw(), "a click asks for a repaint");
    app.run_command(Command::AddNextMatch);
    app.run_command(Command::AddNextMatch);
    assert_eq!(app.active_mut().unwrap().1.selections.len(), 2, "a Cmd+D session grew");
    click(&mut app, &g, &layouts, 8, 0);
    app.run_command(Command::AddNextMatch);
    assert_eq!(
        app.active_mut().unwrap().1.selections.len(),
        1,
        "the click ended the session: the next Cmd+D starts a new one at the third foo"
    );

    let (_dir, mut app) = scratch_app(&"line\n".repeat(100));
    app.begin();
    app.before_frame();
    let (g, layouts) = grid(&mut app);
    let start = app.ime_selection().unwrap();
    click(&mut app, &g, &layouts, 1, 15);
    assert_ne!(app.ime_selection().unwrap(), start);
    app.run_command(Command::NavBack);
    assert_eq!(app.ime_selection().unwrap(), start, "the click left a back stop");
}

/// The input method's offsets are into the text it sent: on a CRLF file the line breaks it
/// inserts get a `\r`, and the selection it asks for lands after the same characters.
#[tokio::test(flavor = "multi_thread")]
async fn gui_e_ime_selection_offsets_survive_the_crlf_conversion() {
    let (_dir, mut app) = scratch_app("a\r\nb");
    app.begin();
    app.before_frame();
    let placed = app.ime_replace(Some((ByteIdx(0), ByteIdx(0))), "x\ny", Some((2, 3)));
    assert_eq!(placed, Some((ByteIdx(0), ByteIdx(4))));
    assert_eq!(app.active_buffer().unwrap().rope.to_string(), "x\r\nya\r\nb");
    // "x\n" is 3 bytes once converted; the method selected the `y`.
    assert_eq!(app.ime_selection(), Some((ByteIdx(3), ByteIdx(4))));
    assert_eq!(pos::utf16_to_byte_in("a😀", 1), 1);
    assert_eq!(pos::utf16_to_byte_in("a😀", 2), 1, "inside a surrogate pair");
    assert_eq!(pos::utf16_to_byte_in("a😀", 9), 5);
}

/// `binds` asks the current keymap: on macOS Shift+Alt+F and Shift+Alt+I are bound (so an Option
/// keystroke there is a key), Alt+S is not (it types its character); with Linux's keymap Shift+Alt+F
/// is unbound.
#[tokio::test(flavor = "multi_thread")]
async fn gui_e_binds_asks_the_keymap() {
    use crate::config::keymap::{Keymap, Platform};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let (_dir, mut app) = scratch_app("x");
    let shift_alt = KeyModifiers::SHIFT | KeyModifiers::ALT;
    let key = |c: char, m| KeyEvent::new(KeyCode::Char(c), m);
    app.set_keymap(Keymap::default_for(Platform::MacOs), Vec::new());
    assert!(app.binds(&key('f', shift_alt)), "Format Document");
    assert!(app.binds(&key('i', shift_alt)), "Cursors at Line Ends");
    assert!(!app.binds(&key('s', KeyModifiers::ALT)));
    app.set_keymap(Keymap::default_for(Platform::Linux), Vec::new());
    assert!(!app.binds(&key('f', shift_alt)));
    assert!(app.binds(&key('i', shift_alt)));
}

/// Cells wide of a byte range: CJK is two cells for three bytes.
#[tokio::test(flavor = "multi_thread")]
async fn gui_e_cells_between_counts_display_width() {
    let (_dir, mut app) = scratch_app("日本語x\nab\n");
    app.begin();
    assert_eq!(app.editor_cells_between(ByteIdx(0), ByteIdx(6)), 4);
    assert_eq!(app.editor_cells_between(ByteIdx(0), ByteIdx(0)), 0);
    assert_eq!(app.editor_cells_between(ByteIdx(0), ByteIdx(14)), 0, "across lines");
}
