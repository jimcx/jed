//! gui-d ("theme and event loop"): the theme stores neutral RGB styles (`Theme::style`) and gives
//! ratatui ones at the edge (`get`, 24-bit or 256 colours); the event loop's steps are public
//! `App` methods a frontend calls (`before_frame`, `after_frame`, `end_turn`, `handle_event`,
//! `take_title`, `pointer`; `handle_app_event` and `next_timer` / `on_timer` stay private until
//! gui-e adds public wrappers, their types being private). The unit tests of the
//! conversion are in `jtui::theme`; here the jed theme's neutral styles match what the TUI draws,
//! and a turn is driven through the steps one by one.

use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Color;

use crate::buffer::Buffer;
use crate::milestone_tests::test_app;
use crate::theme::Theme;

/// `style` and `get` agree in both colour depths: the neutral style is the RGB the ratatui style
/// was converted from, underline colour and modifiers included.
#[test]
fn gui_d_neutral_styles_match_the_ratatui_ones() {
    for truecolor in [true, false] {
        let theme = Theme::dark_plus(truecolor);
        let editor = theme.style("editor").expect("editor is defined");
        assert_eq!(editor.fg, Some(jtui::style::Rgb(0xD4, 0xD4, 0xD4)));
        assert_eq!(editor.bg, Some(jtui::style::Rgb(0x1E, 0x1E, 0x1E)));
        assert_eq!(theme.get("editor"), editor.to_ratatui(truecolor));
        let got = theme.get("editor");
        if truecolor {
            assert_eq!(got.fg, Some(Color::Rgb(0xD4, 0xD4, 0xD4)));
        } else {
            assert!(matches!(got.fg, Some(Color::Indexed(_))));
        }
        let error = theme.style("editorError.foreground").unwrap();
        assert_eq!(error.underline, Some(jtui::style::Rgb(0xF1, 0x4C, 0x4C)));
        assert!(error.mods.contains(jtui::style::Mods::UNDERLINED));
        // The squiggle keeps the text's own colour: no fg, the colour only on the underline.
        let red = (0xF1, 0x4C, 0x4C);
        assert_eq!(error.fg, None);
        let got = theme.get("editorError.foreground");
        assert_eq!(got.fg, None, "the squiggle's colour isn't the text's");
        assert_eq!(got, error.to_ratatui(truecolor));
        if truecolor {
            assert_eq!(got.underline_color, Some(Color::Rgb(red.0, red.1, red.2)));
        } else {
            assert_eq!(
                got.underline_color,
                Some(Color::Indexed(jtui::theme::to_ansi256(red.0, red.1, red.2)))
            );
        }
        assert!(got.add_modifier.contains(ratatui::style::Modifier::UNDERLINED));
    }
}

/// A turn through the public steps: an event typed, `before_frame`, `after_frame` and `end_turn`
/// run, and the pointer shape and the title are read through accessors.
#[tokio::test(flavor = "multi_thread")]
async fn gui_d_a_turn_runs_through_the_public_steps() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = test_app(dir.path(), Buffer::from_str(""));
    app.test_start();
    app.handle_event(Event::Key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE)));
    app.before_frame();
    app.after_frame();
    app.end_turn();
    assert_eq!(app.active_buffer().unwrap().rope.to_string(), "x");
    assert_eq!(app.pointer(), crate::terminal::Pointer::Default);
    assert_eq!(app.take_title(), None, "nothing changed the title");
}

/// A `.workspace` title change reaches `take_title` once (its text; the TUI wraps it as OSC 2), the
/// background reload arriving through `handle_app_event` / `on_timer` as `settle` drives them.
#[tokio::test(flavor = "multi_thread")]
async fn gui_d_take_title_is_some_once_after_a_title_change() {
    let dir = tempfile::tempdir().unwrap();
    let root = crate::workspace::normalize(dir.path());
    std::fs::write(root.join(".workspace"), "[window]\ntitle = \"api\"\n").unwrap();
    let mut app = test_app(&root, Buffer::from_str("x\n"));
    app.enable_file_watching();
    app.test_start();
    assert_eq!(app.take_title(), None);
    std::fs::write(root.join(".workspace"), "[window]\ntitle = \"web\"\n").unwrap();
    assert!(app.settle(|a| a.identity.title_text().contains("web")).await);
    assert_eq!(app.take_title().as_deref(), Some("jed web"));
    assert_eq!(app.take_title(), None, "once");
    // The TUI's wrapper sends the OSC 2 sequence once as well.
    std::fs::write(root.join(".workspace"), "[window]\ntitle = \"cli\"\n").unwrap();
    assert!(app.settle(|a| a.identity.title_text().contains("cli")).await);
    let mut out = Vec::new();
    app.sync_window_title(&mut out).unwrap();
    assert_eq!(out, b"\x1b]2;jed cli\x1b\\");
    app.sync_window_title(&mut out).unwrap();
    assert_eq!(out.len(), 13, "nothing more once sent");
}

/// `after_frame` asks for the hex pages the frame just drew (they were unknown before it): with
/// it the reads start, without it nothing would until the next turn's `before_frame`.
#[tokio::test(flavor = "multi_thread")]
async fn gui_d_after_frame_starts_the_reads_a_frame_asked_for() {
    use std::os::unix::fs::FileExt;
    let (_d, root, state) = crate::milestone10_tests::dirs();
    let f = std::fs::File::create(root.join("big.bin")).unwrap();
    f.set_len(crate::hex::RESIDENT_MAX + (1 << 20) + 1).unwrap();
    f.write_all_at(b"JEDHEX!", 1).unwrap();
    let mut app = crate::hex_tests::state_app(&root, &state).await;
    crate::hex_tests::quick_open(&mut app, "big.bin").await;
    assert_eq!(
        crate::hex_tests::hex(&app).doc.cached_bytes(),
        0,
        "nothing asked before a frame"
    );
    let _term = crate::hex_tests::draw(&mut app, 100, 12);
    app.after_frame();
    // `plan_reads` hands out what is still to read once: `after_frame` already took it.
    assert!(
        crate::hex_tests::hex(&app).doc.plan_reads().is_empty(),
        "the reads were started"
    );
    assert!(
        app.settle(|a| crate::hex_tests::hex(a).doc.cached_bytes() > 0).await,
        "and their pages arrive"
    );
}

/// `end_turn` refreshes the crash snapshot: an edit is handed to the panic hook's copy, an idle
/// turn leaves it alone.
#[tokio::test(flavor = "multi_thread")]
async fn gui_d_end_turn_refreshes_the_crash_snapshot() {
    let calls = || crate::panic::SET_DIRTY_CALLS.with(|c| c.get());
    let dir = tempfile::tempdir().unwrap();
    let root = crate::workspace::normalize(dir.path());
    std::fs::write(root.join("a.txt"), "hello\n").unwrap();
    let mut app = test_app(&root, Buffer::open(&root.join("a.txt")).unwrap());
    app.state_dir = Some(root.join("state"));
    app.test_start();
    app.end_turn();
    let base = calls();
    app.end_turn();
    assert_eq!(calls(), base, "an idle turn leaves the snapshot alone");
    app.type_text("x");
    app.end_turn();
    assert_eq!(calls(), base + 1, "an edit is snapshotted at the turn's end");
}
