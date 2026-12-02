//! gui-k1's "Done when", the jed side: the status bar's neutral model (`status_rows::status_view`,
//! `App::status_view`) lays out the same segments and colours as the TUI — a text tab's name,
//! position, indentation and language, a hex tab's offset and size, a Markdown preview's source and
//! position, `auto`'s hashed colour, the task environment at the right end — and each clickable
//! item's cells resolve through `App::status_target` to the shared `MouseTarget::Status*` handlers.
//! A column too short for the editor, the panel and the terminal area clamps as `layout::compute`
//! does once the status bar's own row is taken off it. The TUI's own status-bar tests, and
//! `gui_k_the_tui_paints_the_models_row`'s cell-for-cell comparison, prove its paint unchanged.
//!
//! gui-k3's neutral half: `App::pointer_for` gives each surface's pointer shape (the I-beam over
//! text, resize arrows over borders and dividers, a hand over clickable items), which the GUI
//! maps to gpui's cursor (`editor::cursor_style_for`).

use crossterm::event::{MouseButton, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;

use crate::app::{App, GroupLayouts};
use crate::buffer::Buffer;
use crate::buffer::pos::DisplayCol;
use crate::command::Command;
use crate::diagnostics::Severity;
use crate::disk::BannerAction;
use crate::layout::{PanelTab, ScrollTarget};
use crate::mouse_target::{
    BarPoint, DragPoint, EditorHit, MouseAction, MouseTarget, PanelHit, Special, TermPoint, TextPoint, ViewPoint,
};
use crate::terminal::Pointer;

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
    let action = MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 0);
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
    let action = MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 0);
    app.mouse_on(MouseTarget::StatusIndentation, action);
    assert!(app.palette.is_some(), "the indentation picker opened");
    app.test_execute(crate::command::Command::Palette(crate::command::PaletteCommand::Close));
    let action = MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 0);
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

    let action = MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 0);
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

/// A text tab takes the last column for its bar and one left of it for the marks (always
/// reserved); it takes the last row for the sideways bar only once its widest line is wider than
/// its text area. The bars are target `ScrollTarget::Group` / `Columns` and the rows are laid out
/// in what is left.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_group_bars_take_a_bar_and_the_marks_column() {
    let text: String = (0..200).map(|i| format!("line {i}\n")).collect();
    let (_d, mut app) = app_with(&text, "");
    let id = app.groups.active;
    let area = Rect::new(0, 0, 40, 10);
    let bars = app.group_bar_geometry(id, area).expect("a text tab's bars");
    assert_eq!(bars.content, Rect::new(0, 0, 38, 10), "the bar and marks columns");
    assert!(bars.marks.is_some(), "the marks column is always reserved");
    assert!(bars.horizontal.is_none(), "no line is wider yet");
    let vertical = bars.vertical.expect("a bar");
    assert_eq!(vertical.target, ScrollTarget::Group(id));
    assert_eq!((vertical.area.x, vertical.area.width), (39, 1));
    assert_eq!((vertical.track.y, vertical.track.height), (0, 10));
    assert_eq!(bars.marks.map(|m| (m.x, m.width)), Some((38, 1)), "left of the bar");

    // Lay the rows out as the GUI does, then the bar's scroll and cells.
    let rows = app
        .group_layout(id, usize::from(bars.content.width), usize::from(bars.content.height))
        .expect("the text tab's rows");
    let views = app.group_bar_views(id, &bars, Some((rows.hit.grid.gutter_cols, rows.hit.grid.text_cols)));
    let bar = views.vertical.expect("the bar is drawn");
    assert_eq!(bar.track, vertical.track);
    let thumb = bar.hit.thumb.expect("a long file: a thumb");
    assert_eq!(thumb.start, 0, "at the top");
    assert!(bar.rows.iter().any(|r| !r.is_empty()), "the thumb's cells");
    assert_eq!(views.marks.expect("the marks column").area, bars.marks.unwrap());
}

/// A wide line draws the horizontal bar on the text columns (after the gutter), and scrolling it
/// moves the view sideways through the shared handlers.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_the_horizontal_bar_scrolls_sideways() {
    let (_d, mut app) = app_with(&format!("{}\n", "x".repeat(200)), "");
    let frame = app_frame(&mut app);
    let (id, area) = (frame.groups[0].id, Rect::from(frame.groups[0].editor));
    let bars = app.group_bar_geometry(id, area).expect("bars");
    let first_rows = app
        .group_layout(id, usize::from(bars.content.width), usize::from(bars.content.height))
        .expect("rows");
    // The first layout measured the long line: its views ask for the rows again (the frontend's
    // second pass), and the next geometry keeps the bar's row.
    let first = app.group_bar_views(
        id,
        &bars,
        Some((first_rows.hit.grid.gutter_cols, first_rows.hit.grid.text_cols)),
    );
    assert!(first.relayout, "the measured line asks for the bar's row");
    let bars = app.group_bar_geometry(id, area).expect("bars");
    assert!(bars.hbar && bars.horizontal.is_some(), "the wide line's row");
    let mut layout = app
        .group_layout(id, usize::from(bars.content.width), usize::from(bars.content.height))
        .expect("rows");
    let views = app.group_bar_views(
        id,
        &bars,
        Some((layout.hit.grid.gutter_cols, layout.hit.grid.text_cols)),
    );
    let (bar_target, track, thumb) = {
        let hbar = views.horizontal.as_ref().expect("the sideways bar");
        assert_eq!(hbar.target, ScrollTarget::Columns(id));
        assert_eq!(
            hbar.track.x,
            bars.content.x + layout.hit.grid.gutter_cols as u16,
            "the track starts at the text, after the gutter"
        );
        assert_eq!(hbar.track.width, layout.hit.grid.text_cols as u16);
        (
            hbar.target,
            hbar.track,
            hbar.hit.thumb.expect("the line is wider than the view"),
        )
    };
    layout.hit.bars = Some(views);
    let mut layouts = GroupLayouts::default();
    layouts.push(layout.hit);

    // The sideways row's corner and gutter cells are no one's (the TUI's editor hit stops above
    // the row), so a press there is not a click below the last line.
    let corner = (area.x + area.width - 1, area.y + area.height - 1);
    assert_eq!(
        app.workspace_target(&frame, &layouts, None, i32::from(corner.0), i32::from(corner.1)),
        MouseTarget::Nothing,
        "the bar row's corner is not the editor"
    );

    // A press on its thumb arms the shared drag; moving it scrolls the view's first column.
    let at = (track.x + thumb.start, track.y);
    app.mouse_on(
        MouseTarget::ScrollBar(BarPoint {
            target: bar_target,
            along: thumb.start,
            len: track.width,
            thumb: Some(true),
        }),
        MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 0),
    );
    assert_eq!(app.scrollbar_dragged(), Some(bar_target));
    let point = app.workspace_drag_point(&frame, &layouts, None, None, 0, i32::from(at.0) + 5, i32::from(at.1));
    assert_eq!(
        point,
        DragPoint::ScrollBar {
            along: i32::from(thumb.start) + 5,
            len: track.width
        }
    );
    app.drag_move(
        &MouseTarget::Nothing,
        point,
        MouseAction::new(MouseEventKind::Drag(MouseButton::Left).into(), 0),
    );
    assert!(
        app.groups
            .active_group()
            .active_tab()
            .is_some_and(|t| t.view.left_col > 0),
        "the view scrolled sideways"
    );
}

/// A press on a text tab's vertical bar arms a thumb drag, and `workspace_drag_point` resolves
/// the pointer's cell on its track; dragging scrolls the view and the thumb moves off the top.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_dragging_the_bar_scrolls_the_view() {
    let text: String = (0..200).map(|i| format!("line {i}\n")).collect();
    let (_d, mut app) = app_with(&text, "");
    let frame = app_frame(&mut app);
    let (gid, editor) = (frame.groups[0].id, Rect::from(frame.groups[0].editor));
    let bars = app.group_bar_geometry(gid, editor).expect("the text tab's bars");
    let mut layout = app
        .group_layout(gid, usize::from(bars.content.width), usize::from(bars.content.height))
        .expect("rows");
    let views = app.group_bar_views(
        gid,
        &bars,
        Some((layout.hit.grid.gutter_cols, layout.hit.grid.text_cols)),
    );
    let (track, thumb) = {
        let vertical = views.vertical.as_ref().expect("the bar");
        (vertical.track, vertical.hit.thumb.expect("a thumb"))
    };
    layout.hit.bars = Some(views);
    let mut layouts = GroupLayouts::default();
    layouts.push(layout.hit);

    assert_eq!(thumb.start, 0);
    let (x, y) = (track.x, track.y + thumb.start);
    let target = ScrollTarget::Group(gid);
    app.mouse_on(
        MouseTarget::ScrollBar(BarPoint {
            target,
            along: thumb.start,
            len: track.height,
            thumb: Some(true),
        }),
        MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 0),
    );
    assert_eq!(app.scrollbar_dragged(), Some(target));
    let point = app.workspace_drag_point(&frame, &layouts, None, None, 0, i32::from(x), i32::from(y) + 4);
    assert_eq!(
        point,
        DragPoint::ScrollBar {
            along: 4,
            len: track.height
        }
    );
    app.drag_move(
        &MouseTarget::Nothing,
        point,
        MouseAction::new(MouseEventKind::Drag(MouseButton::Left).into(), 0),
    );
    let top = app.groups.active_group().active_tab().map_or(0, |t| t.view.top_line());
    assert!(top > 0, "the drag scrolled the view: top {top}");
    assert_eq!(app.scrollbar_dragged(), Some(target));
}

/// A repository's unstaged and staged changes each give the marks column their gutter colour (the
/// staged ones their darker sibling), for the lines the quick diff reports.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_marks_show_unstaged_and_staged_lines() {
    use crate::git::test_repo::{commit_all, git, init};

    let dir = tempfile::tempdir().unwrap();
    let root = crate::workspace::normalize(dir.path());
    init(&root);
    std::fs::write(root.join("a.txt"), "one\ntwo\nthree\n").unwrap();
    commit_all(&root, "first");
    // Line 2 staged, line 3 edited (unstaged).
    std::fs::write(root.join("a.txt"), "one\nTWO\nthree\n").unwrap();
    git(&root, &["add", "a.txt"]);
    std::fs::write(root.join("a.txt"), "one\nTWO\nTHREE\n").unwrap();
    let mut app = crate::Loaded::scratch(&root, Some(&root.join("a.txt")))
        .unwrap()
        .into_app_gui();
    app.begin();
    assert!(
        app.settle(|a| {
            !a.git.running()
                && a.active_buffer()
                    .is_some_and(|b| b.quick_diff.marks().iter().any(|m| m.staged))
        })
        .await,
        "the quick diff settled"
    );
    let area = Rect::new(0, 0, 60, 20);
    let bars = app.group_bar_geometry(app.groups.active, area).expect("bars");
    let rows = app
        .group_layout(
            app.groups.active,
            usize::from(bars.content.width),
            usize::from(bars.content.height),
        )
        .expect("rows");
    let views = app.group_bar_views(
        app.groups.active,
        &bars,
        Some((rows.hit.grid.gutter_cols, rows.hit.grid.text_cols)),
    );
    let marks = views.marks.expect("the marks column");
    let colours: Vec<_> = marks.rows.iter().flatten().filter_map(|run| run.style.bg).collect();
    let want: Vec<_> = app
        .active_buffer()
        .unwrap()
        .quick_diff
        .marks()
        .iter()
        .map(|m| app.theme.neutral(m.theme_key()).fg.unwrap())
        .collect();
    for colour in want {
        assert!(colours.contains(&colour), "a mark's colour is drawn: {colour:?}");
    }
    assert!(
        app.active_buffer().unwrap().quick_diff.marks().iter().any(|m| m.staged),
        "a staged mark"
    );
}

/// The frame `App::workspace_frame` gives a window. Its editor groups' `bars` are left `None`,
/// as there: the frontend fills them in prepaint, and these tests set them by hand (the mouse
/// resolves them from the frame).
fn app_frame(app: &mut App) -> crate::app::WorkspaceFrame {
    app.workspace_frame(60, 30)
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

// gui-k3: the pointer's shape over each surface (`App::pointer_for`), the frontend-neutral form
// the GUI maps to its cursor: text is the I-beam, borders resize, clickable items a hand.

/// A text tab's cell under the pointer at line 0, byte 0, `in_text` (the gutter: false).
fn text_point(in_text: bool) -> TextPoint {
    TextPoint {
        line: 0,
        at: crate::buffer::pos::ByteIdx(0),
        col: DisplayCol(0),
        in_text,
        over: in_text,
        at_end: false,
        past_end: false,
        first_row: true,
        marker_col: !in_text,
    }
}

fn editor_target(view: ViewPoint) -> MouseTarget {
    editor_target_in(1, view)
}

/// The same in group `group` (a shell tab's group is the one it was opened in).
fn editor_target_in(group: crate::layout::GroupId, view: ViewPoint) -> MouseTarget {
    MouseTarget::Editor(EditorHit {
        group,
        view,
        special: Special::None,
    })
}

/// A text tab's text and gutter: the I-beam over the text, the default over the gutter; a shell
/// screen is the program's own (the default).
#[tokio::test(flavor = "multi_thread")]
async fn gui_k3_the_editor_gives_an_ibeam_over_text() {
    let (_d, app) = app_with("hello\n", "");
    assert_eq!(
        app.pointer_for(&editor_target(ViewPoint::Text(Some(text_point(true))))),
        Pointer::Text
    );
    assert_eq!(
        app.pointer_for(&editor_target(ViewPoint::Text(Some(text_point(false))))),
        Pointer::Default,
        "the gutter"
    );
    assert_eq!(app.pointer_for(&editor_target(ViewPoint::Text(None))), Pointer::Default);
    let screen = ViewPoint::Terminal(TermPoint {
        col: 0,
        row: 0,
        width: 40,
        height: 8,
        inside: true,
    });
    assert_eq!(app.pointer_for(&editor_target(screen)), Pointer::Default);
}

/// The side panel's edge and the panel's top border resize; a divider takes its direction's
/// arrow (from a real split's layout).
#[tokio::test(flavor = "multi_thread")]
async fn gui_k3_borders_and_dividers_resize() {
    let (_d, mut app) = app_with("hello\n", "");
    assert_eq!(app.pointer_for(&MouseTarget::SideBorder), Pointer::ColResize);
    assert_eq!(app.pointer_for(&MouseTarget::PanelBorder), Pointer::RowResize);
    assert_eq!(app.pointer_for(&MouseTarget::TerminalBorder), Pointer::RowResize);
    app.test_execute(Command::SplitRight);
    let frame = app.workspace_frame(80, 24);
    let divider = frame.dividers.first().expect("a split's divider").clone();
    assert_eq!(
        app.pointer_for(&MouseTarget::Divider(divider)),
        Pointer::ColResize,
        "side by side"
    );
}

/// A scroll bar, a tab, a status item and a banner's button are clickable: a hand.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k3_clickable_items_give_a_hand() {
    let (_d, app) = app_with("hello\n", "");
    let bar = MouseTarget::ScrollBar(BarPoint {
        target: ScrollTarget::Group(1),
        along: 2,
        len: 10,
        thumb: Some(true),
    });
    assert_eq!(app.pointer_for(&bar), Pointer::Named("pointer"));
    assert_eq!(app.pointer_for(&MouseTarget::Tab(1, 0)), Pointer::Named("pointer"));
    assert_eq!(app.pointer_for(&MouseTarget::StatusLanguage), Pointer::Named("pointer"));
    assert_eq!(app.pointer_for(&MouseTarget::Status), Pointer::Default, "blank bar");
    assert_eq!(
        app.pointer_for(&MouseTarget::Banner(1, Some(BannerAction::Reload))),
        Pointer::Named("pointer")
    );
    assert_eq!(app.pointer_for(&MouseTarget::Banner(1, None)), Pointer::Default);
    assert_eq!(
        app.pointer_for(&MouseTarget::Palette(crate::mouse_target::PalettePart::Input(0))),
        Pointer::Text,
        "the palette's input"
    );
}

/// A shell screen is its program's: the shape it asked for (OSC 22) while it runs, back to the
/// terminal's own when it clears it — as the TUI's `pointer_at` shows.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k3_a_shell_screen_shows_its_programs_pointer() {
    use crate::shell_tests::{dirs, run_in_shell, screen_text, shell_app};
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    assert!(
        app.settle(|a| screen_text(a).contains(jterm::testing::FAKE_PROMPT))
            .await,
        "the shell's prompt"
    );
    let group = app.groups.active;
    let screen = || {
        editor_target_in(
            group,
            ViewPoint::Terminal(TermPoint {
                col: 2,
                row: 1,
                width: 40,
                height: 8,
                inside: true,
            }),
        )
    };
    assert_eq!(app.pointer_for(&screen()), Pointer::Default, "the terminal's own");
    run_in_shell(&mut app, "printf '\\033]22;pointer\\007'");
    assert!(
        app.settle(|a| a.pointer_for(&screen()) == Pointer::Named("pointer"))
            .await,
        "{:?}",
        app.pointer_for(&screen())
    );
    run_in_shell(&mut app, "printf '\\033]22;\\007'");
    assert!(
        app.settle(|a| a.pointer_for(&screen()) == Pointer::Default).await,
        "{:?}",
        app.pointer_for(&screen())
    );
}

/// The bottom panel's task screen is a shell too: its program's pointer over it.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k3_a_panel_task_screen_shows_its_programs_pointer() {
    use crate::shell_tests::{dirs, shell_app};
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    let template = crate::tasks::Template {
        name: "pointer".into(),
        task: crate::tasks::Task {
            command: r"printf '\033]22;pointer\007'; sleep 10".into(),
            cwd: None,
            env: Default::default(),
        },
        source: crate::tasks::Source::User,
    };
    let id = app.start_task(&template).expect("the task starts");
    app.ui.panel_tab = PanelTab::Task(id);
    let screen = || {
        MouseTarget::Panel(PanelHit {
            row: None,
            term: Some(TermPoint {
                col: 2,
                row: 1,
                width: 40,
                height: 8,
                inside: true,
            }),
        })
    };
    assert!(
        app.settle(|a| a.pointer_for(&screen()) == Pointer::Named("pointer"))
            .await,
        "{:?}",
        app.pointer_for(&screen())
    );
    app.ui.panel_tab = PanelTab::Problems;
    assert_eq!(
        app.pointer_for(&screen()),
        Pointer::Default,
        "not the shown task's screen"
    );
}

/// The wheel over a diff tab's vertical bar scrolls its rows (the bar's cells are the target,
/// not the diff's text, so `wheel_group` must scroll it itself).
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_the_wheel_over_a_diff_bar_scrolls_the_diff() {
    use crate::git::test_repo::{commit_all, init};

    let dir = tempfile::tempdir().unwrap();
    let root = crate::workspace::normalize(dir.path());
    init(&root);
    let original: String = (0..80).map(|i| format!("line {i}\n")).collect();
    std::fs::write(root.join("a.txt"), &original).unwrap();
    commit_all(&root, "one");
    std::fs::write(
        root.join("a.txt"),
        original
            .replace("line 2\n", "line two\n")
            .replace("line 70\n", "line seventy\n"),
    )
    .unwrap();
    let mut app = crate::Loaded::scratch(&root, Some(&root.join("a.txt")))
        .unwrap()
        .into_app_gui();
    app.begin();
    assert!(
        app.settle(|a| !a.git.running() && a.git.status.is_some()).await,
        "the status loaded"
    );
    app.open_diff(root.join("a.txt"), crate::diff_view::Pair::UNSTAGED);
    assert!(
        app.settle(|a| {
            a.group()
                .active_diff()
                .is_some_and(|d| d.doc.is_some() && d.visual_len() > 20)
        })
        .await,
        "the diff loaded"
    );
    let id = app.groups.active;
    let area = Rect::new(0, 0, 60, 12);
    let bars = app.group_bar_geometry(id, area).expect("the diff's bars");
    let _rows = app
        .group_diff(id, bars.content.width, bars.content.height)
        .expect("the diff's rows");
    let views = app.group_bar_views(id, &bars, None);
    let bar = views.vertical.expect("a bar");
    assert!(bar.hit.thumb.is_some(), "more rows than the view");
    let before = app.group().active_diff().unwrap().top;
    app.mouse_on(
        MouseTarget::ScrollBar(BarPoint {
            target: bar.target,
            along: 1,
            len: bar.track.height,
            thumb: Some(true),
        }),
        MouseAction::new(MouseEventKind::ScrollDown.into(), 0),
    );
    let after = app.group().active_diff().unwrap().top;
    assert!(
        after > before,
        "the wheel over the bar scrolled the diff: {before} -> {after}"
    );
}

/// The wheel over a hex tab's bar scrolls its byte rows, as over its text.
#[tokio::test(flavor = "multi_thread")]
async fn gui_k_the_wheel_over_a_hex_bar_scrolls_the_rows() {
    let (_d, _root, mut app) = crate::hex_tests::hex_app().await;
    crate::hex_tests::quick_open(&mut app, "bin.dat").await;
    let id = app.groups.active;
    let area = Rect::new(0, 0, 60, 12);
    let bars = app.group_bar_geometry(id, area).expect("the hex tab's bars");
    let _rows = app
        .group_hex(id, bars.content.width, bars.content.height)
        .expect("the hex rows");
    let views = app.group_bar_views(id, &bars, None);
    let bar = views.vertical.expect("a bar");
    assert!(bar.hit.thumb.is_some(), "more rows than the view");
    let before = app.active_hex().unwrap().top;
    app.mouse_on(
        MouseTarget::ScrollBar(BarPoint {
            target: bar.target,
            along: 1,
            len: bar.track.height,
            thumb: Some(true),
        }),
        MouseAction::new(MouseEventKind::ScrollDown.into(), 0),
    );
    let after = app.active_hex().unwrap().top;
    assert!(
        after > before,
        "the wheel over the bar scrolled the hex rows: {before} -> {after}"
    );
}
