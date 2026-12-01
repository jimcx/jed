//! gui-k1's "Done when", the jed side: the status bar's neutral model (`status_rows::status_view`,
//! `App::status_view`) lays out the same segments and colours as the TUI — a text tab's name,
//! position, indentation and language, a hex tab's offset and size, a Markdown preview's source and
//! position, `auto`'s hashed colour, the task environment at the right end — and each clickable
//! item's cells resolve through `App::status_target` to the shared `MouseTarget::Status*` handlers.
//! A column too short for the editor, the panel and the terminal area clamps as `layout::compute`
//! does once the status bar's own row is taken off it. The TUI's own status-bar tests, and
//! `gui_k_the_tui_paints_the_models_row`'s cell-for-cell comparison, prove its paint unchanged.

use crossterm::event::{MouseButton, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;

use crate::app::App;
use crate::buffer::Buffer;
use crate::diagnostics::Severity;
use crate::layout::PanelTab;
use crate::mouse_target::{MouseAction, MouseTarget};

/// An app on a scratch workspace with `.workspace` text `config` and `a.txt` (holding `text`) open.
fn app_with(text: &str, config: &str) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let root = crate::workspace::normalize(dir.path());
    std::fs::write(root.join(".workspace"), config).unwrap();
    let path = root.join("a.txt");
    std::fs::write(&path, text).unwrap();
    let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&path).unwrap());
    app.test_start();
    app.test_plain_whitespace();
    (dir, app)
}

/// The bar's runs as text (blank cells between runs put back as spaces).
fn bar_text(view: &crate::status_rows::StatusView) -> String {
    use unicode_width::UnicodeWidthChar;
    let width = usize::from(view.area.width);
    let mut cells = vec![' '; width];
    for row in &view.rows {
        for run in row {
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
    }
    cells.into_iter().collect()
}

/// Paints the TUI at `width` and checks its last row is exactly the model's: the same symbol in
/// every cell, and each run's first cell in that run's colours.
fn assert_tui_paints_the_model(app: &mut App, width: u16) {
    let view = app.status_view(width);
    let truecolor = app.theme.truecolor();
    let mut term = Terminal::new(TestBackend::new(width, 8)).unwrap();
    term.draw(|f| crate::ui::render(f, app)).unwrap();
    let buf = term.backend().buffer();
    let y = buf.area.height - 1;
    assert_eq!(
        bar_text(&view),
        (0..width).map(|x| buf[(x, y)].symbol()).collect::<String>(),
        "width {width}: the TUI paints the model's row"
    );
    for run in &view.rows[0] {
        let want = run.style.to_ratatui(truecolor);
        let cell = &buf[(run.col as u16, y)];
        assert_eq!(
            (cell.fg, cell.bg),
            (
                want.fg.unwrap_or(ratatui::style::Color::Reset),
                want.bg.unwrap_or(ratatui::style::Color::Reset),
            ),
            "width {width}: the run at {} in its colours",
            run.col
        );
    }
}

/// A text tab's bar: its name, position, indentation, encoding, line ending and language, in the
/// base colour, with the indentation and language items clickable.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_a_text_tab_shows_name_position_and_format() {
    let (_d, app) = app_with("hello\n", "");
    let view = app.status_view(80);
    assert_eq!(view.rows.len(), 1, "one row");
    assert_eq!(
        (view.area.x, view.area.y, view.area.width, view.area.height),
        (0, 0, 80, 1)
    );
    let text = bar_text(&view);
    assert!(text.contains(" a.txt"), "{text:?}");
    assert!(text.contains("Ln 1, Col 1"), "{text:?}");
    assert!(text.contains("Spaces: 4"), "{text:?}");
    assert!(text.contains("UTF-8") && text.contains("LF"), "{text:?}");
    assert!(text.contains("Plain Text"), "{text:?}");
    let base = app.theme.neutral("statusBar.blue");
    assert_eq!(view.base, base, "the default colour");
    assert!(view.indentation.is_some(), "the indentation item is clickable");
    assert!(view.language.is_some(), "the language item is clickable");
    assert!(view.environment.is_none(), "single workspace, no environments");
}

/// A hex tab's bar: its name and read-only flag, the cursor's offset and byte, and the file's size.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_a_hex_tab_shows_its_offset_and_size() {
    let (_d, _root, mut app) = crate::hex_tests::hex_app().await;
    crate::hex_tests::quick_open(&mut app, "bin.dat").await;
    assert!(app.active_hex().is_some(), "the hex tab is active");
    let text = bar_text(&app.status_view(80));
    assert!(text.contains("bin.dat") && text.contains("[read-only]"), "{text:?}");
    assert!(text.contains("Offset 0x0 (0)"), "{text:?}");
    assert!(text.contains("0x"), "{text:?}");
}

/// A Markdown preview's bar names its source, says it is read-only, and shows its own cursor.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_a_markdown_preview_names_its_source() {
    let (_d, _root, mut app) = crate::markdown_preview_tests::md_app().await;
    crate::markdown_preview_tests::open_preview(&mut app).await;
    app.test_execute(crate::command::Command::OpenMarkdownPreview);
    assert!(app.active_markdown().is_some(), "the preview is focused");
    let text = bar_text(&app.status_view(80));
    assert!(text.contains("Markdown preview of"), "{text:?}");
    assert!(text.contains("README.md") && text.contains("[read-only]"), "{text:?}");
    assert!(text.contains("Ln 1, Col 1"), "{text:?}");
}

/// `auto`'s colour is a computed background, and the TUI draws exactly the model's base style.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_auto_colour_matches_the_tui() {
    let (_d, mut app) = app_with("hi\n", "[window]\nstatus_bar = \"auto\"\n");
    // The slot is a FNV-1a hash of the root relative to `$HOME`: the colour is the workspace's,
    // not just one of the slots.
    let root = &app.workspace.root;
    let rel = std::env::var_os("HOME")
        .and_then(|h| root.strip_prefix(h).ok())
        .unwrap_or(root.as_path());
    let slot = rel
        .to_string_lossy()
        .bytes()
        .fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    let view = app.status_view(80);
    assert_eq!(view.base, app.theme.status_bar_auto_neutral(slot));
    let mut term = Terminal::new(TestBackend::new(80, 20)).unwrap();
    term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
    let buf = term.backend().buffer();
    let want = view.base.to_ratatui(app.theme.truecolor()).bg.expect("a background");
    assert_eq!(buf[(79, 19)].bg, want, "the TUI paints the model's base colour");
}

/// The TUI's painted row stays the model's at a wide and a narrow bar, with the problem counts,
/// a warning message, and the editor hint's shedding rule: the same symbols and run colours.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_the_tui_paints_the_models_row() {
    let (_d, mut app) = app_with("hello\n", "");
    app.demo_diagnostics();
    app.message = Some(crate::app::Message {
        text: "careful now".into(),
        level: crate::app::Level::Warning,
    });
    for width in [30u16, 41, 80] {
        assert_tui_paints_the_model(&mut app, width);
    }
    app.editor_hint = Some(" Commit message ");
    for width in [30u16, 40, 80] {
        assert_tui_paints_the_model(&mut app, width);
    }
}

/// In editor mode the hint wins: the position stays, then the language, indentation, line ending
/// and encoding only while each fits beside it, in that order; the file name is whole or absent.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_the_editor_hint_sheds_the_right_items() {
    let (_d, mut app) = app_with("hello\n", "");
    app.editor_hint = Some(" Commit message ");
    // `Spaces: 4` is 9 cells, `Plain Text` 10, `LF` 2, `UTF-8` 5; with the position (11) and a
    // 3-cell gap before each item, each width below exactly fits the items named.
    let at = |app: &App, width| bar_text(&app.status_view(width));
    let only = |app: &App, width, item: &str, absent: &[&str]| {
        let text = at(app, width);
        assert!(text.contains(item), "width {width}: {item:?} is shown: {text:?}");
        for item in absent {
            assert!(!text.contains(item), "width {width}: {item:?} is shed: {text:?}");
        }
    };
    only(&app, 17, "   LF", &["Spaces: 4", "Plain Text", "UTF-8"]);
    only(&app, 24, "Spaces: 4", &["   LF", "Plain Text", "UTF-8"]);
    only(&app, 25, "Plain Text", &["Spaces: 4", "   LF", "UTF-8"]);
    only(&app, 30, "Plain Text", &["Spaces: 4", "UTF-8"]);
    assert!(at(&app, 30).contains("   LF"), "{:?}", at(&app, 30));
    only(&app, 37, "Spaces: 4", &["   LF", "UTF-8"]);
    assert!(at(&app, 37).contains("Plain Text"), "{:?}", at(&app, 37));
    only(&app, 42, "   LF", &["UTF-8"]);
    assert!(at(&app, 42).contains("Spaces: 4"), "{:?}", at(&app, 42));
    only(&app, 50, "UTF-8", &[]);
    assert!(at(&app, 50).contains("   LF"), "{:?}", at(&app, 50));

    // The file's name is whole or not at all: room for 4 of its 6 cells hides it, room for 6
    // shows it whole.
    assert!(!at(&app, 54).contains("a.txt"), "{:?}", at(&app, 54));
    assert!(at(&app, 56).contains(" a.txt"), "{:?}", at(&app, 56));
}

/// The problem counts draw in the bar and their cells resolve to `StatusProblems`; a press
/// toggles the Problems panel, as the TUI does.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_the_problem_counts_are_clickable() {
    let (_d, mut app) = app_with("hello\n", "");
    app.demo_diagnostics();
    let view = app.status_view(80);
    let text = bar_text(&view);
    let want = format!("{} 1  {} 1", Severity::Error.icon(), Severity::Warning.icon());
    assert!(text.contains(&want), "{text:?}");
    let rect = view.problems.expect("the counts are clickable");
    assert_eq!(
        app.status_target(&view, i32::from(rect.x), i32::from(rect.y)),
        MouseTarget::StatusProblems
    );
    let action = MouseAction::new(MouseEventKind::Down(MouseButton::Left), (rect.x, rect.y));
    app.mouse_on(MouseTarget::StatusProblems, action);
    assert!(app.ui.panel_visible && app.ui.panel_tab == PanelTab::Problems);
}

/// A warning notification takes the warning colour in the model, whatever the bar's base colour.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_a_warning_message_keeps_its_colour() {
    let (_d, mut app) = app_with("hello\n", "[window]\nstatus_bar = \"red\"\n");
    app.message = Some(crate::app::Message {
        text: "careful".into(),
        level: crate::app::Level::Warning,
    });
    let view = app.status_view(80);
    let warn = app.theme.neutral("statusBar.warning");
    assert_ne!(view.base, warn, "the base is the configured red");
    let run = view.rows[0]
        .iter()
        .find(|run| run.text.contains("careful"))
        .expect("the message's run");
    assert_eq!(run.style, warn, "the message keeps the warning colour");
}

/// The indentation and language items resolve to their `MouseTarget`s; a blank bar cell is
/// `Status`, and a cell outside the bar is `Nothing`.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_the_items_resolve_to_their_targets() {
    let (_d, mut app) = app_with("fn main() {}\n", "");
    let view = app.status_view(80);
    let indent = view.indentation.unwrap();
    assert_eq!(
        app.status_target(&view, i32::from(indent.x), 0),
        MouseTarget::StatusIndentation
    );
    let language = view.language.unwrap();
    assert_eq!(
        app.status_target(&view, i32::from(language.x), 0),
        MouseTarget::StatusLanguage
    );
    assert_eq!(app.status_target(&view, 0, 0), MouseTarget::Status, "the file's name");
    assert_eq!(app.status_target(&view, 0, 1), MouseTarget::Nothing, "below the bar");
    assert_eq!(app.status_target(&view, -1, 0), MouseTarget::Nothing, "left of the bar");

    // The indentation item opens the indentation picker, the language item Change Language Mode.
    let action = MouseAction::new(MouseEventKind::Down(MouseButton::Left), (indent.x, 0));
    app.mouse_on(MouseTarget::StatusIndentation, action);
    assert!(app.palette.is_some(), "the indentation picker opened");
    app.test_execute(crate::command::Command::Palette(crate::command::PaletteCommand::Close));
    let action = MouseAction::new(MouseEventKind::Down(MouseButton::Left), (language.x, 0));
    app.mouse_on(MouseTarget::StatusLanguage, action);
    assert!(app.palette.is_some(), "the language picker opened");
}

/// A prompt swallows the bar's clicks, as the TUI's `handle_mouse` does: `status_target` resolves
/// nothing while one is open.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_a_prompt_makes_the_bar_click_nothing() {
    let (_d, mut app) = app_with("hello\n", "");
    let view = app.status_view(80);
    let indent = view.indentation.expect("the indentation item");
    app.type_text("x");
    app.test_execute(crate::command::Command::CloseTab);
    assert!(app.prompt.is_some(), "the save prompt opened");
    assert_eq!(
        app.status_target(&view, i32::from(indent.x), 0),
        MouseTarget::Nothing,
        "the prompt takes the press"
    );
}

/// The environment item shows at the right end with an environment defined, and a press opens
/// the environment picker.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_the_environment_item_is_clickable() {
    let dir = tempfile::tempdir().unwrap();
    let (root, state) = crate::milestone12_tests::dirs(&dir);
    let mut app =
        crate::milestone12_tests::open_app(&root, &state, Some("[environments.Release]\nPROFILE = \"--release\"\n"));
    let view = app.status_view(80);
    assert!(
        bar_text(&view).trim_end().ends_with("Env: none"),
        "{:?}",
        bar_text(&view)
    );
    let rect = view.environment.expect("the environment item");
    assert_eq!(i32::from(rect.x) + i32::from(rect.width), 80, "at the right end");
    assert_eq!(
        app.status_target(&view, i32::from(rect.x), 0),
        MouseTarget::StatusEnvironment
    );
    app.environment = Some("Release".into());
    let text = bar_text(&app.status_view(80));
    assert!(text.trim_end().ends_with("Env: Release"), "{text:?}");

    let action = MouseAction::new(MouseEventKind::Down(MouseButton::Left), (rect.x, 0));
    app.mouse_on(MouseTarget::StatusEnvironment, action);
    let labels: Vec<_> = app
        .palette
        .as_ref()
        .expect("the environment picker opened")
        .rows
        .iter()
        .map(|r| r.label.clone())
        .collect();
    assert_eq!(labels, ["(none)", "Release"], "{labels:?}");
}

/// A column too short for the editor, the panel and the terminal area clamps as the TUI's
/// `layout::compute` does once the status bar's row is taken off it.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_a_short_window_clamps_like_the_tui() {
    let (_d, mut app) = app_with("hello\n", "");
    app.ui.terminal_visible = true;
    app.ui.terminal_height = 12;
    app.ui.panel_visible = true;
    app.ui.panel_height = 10;
    for rows in [6u16, 12, 30] {
        let regions = crate::layout::compute(
            Rect::new(0, 0, 40, rows),
            false,
            20,
            Some(app.ui.panel_height),
            Some(app.ui.terminal_height),
        );
        let (terminal, panel) = app.column_heights(rows - 1);
        assert_eq!(terminal, regions.terminal.map_or(0, |r| r.height), "rows {rows}");
        assert_eq!(panel, regions.panel.map_or(0, |r| r.height), "rows {rows}");
    }
}
