//! gui-i1, jed's half: a diff tab as jed-gui draws it. `App::group_diff` lays the tab out from the
//! same `diff_rows::diff_rows` as the TUI (runs of styled cells per row, the header and
//! buttons included) and the pointer on it goes through `workspace_mouse` with the `DiffHit` the
//! frontend stores in `GroupFrame::diff`. Covers the "done when" of the diff tabs: side by side
//! and inline layouts (titles, line numbers, added / removed rows, word-level highlights, Stage
//! button), the caret, a click, a drag selecting, the wheel and the Stage button through the
//! mouse. jed-gui's `gui_i_*` tests cover the painting.

use std::path::Path;

use crossterm::event::{MouseButton, MouseEventKind};
use unicode_width::UnicodeWidthStr;

use crate::app::{App, GroupContent, WorkspaceFrame};
use crate::diff_rows::DiffRows;
use crate::editor_rows::Run;
use crate::milestone10_tests::{dirs, numbered, open_file_app, repo_with, run_command, settle_diffs, settle_markers};
use crate::mouse_target::MouseAction;

const ORIGINAL: &str = "alpha one\nbeta two\ngamma three\n";
const CHANGED: &str = "alpha one\nbeta TWO\ngamma three\ndelta four\n";

/// An app with the unstaged diff of `f.txt` open (`original` committed, `changed` in the tree).
async fn open(root: &Path, state: &Path, original: &str, changed: &str) -> App {
    repo_with(root, &[("f.txt", original)], &[("f.txt", changed)]);
    let mut app = open_file_app(root, state, "f.txt");
    assert!(settle_markers(&mut app).await);
    run_command(&mut app, "Git: Open Changes");
    assert!(settle_diffs(&mut app).await);
    app
}

/// The workspace in `w` x `h` cells as jed-gui lays it out: each diff group's rows, its `DiffHit`
/// stored in the frame.
fn frame(app: &mut App, w: u16, h: u16) -> (WorkspaceFrame, DiffRows) {
    let mut f = app.workspace_frame(w, h);
    let mut rows = None;
    for g in &mut f.groups {
        if g.content == GroupContent::Diff {
            let d = app
                .group_diff(g.id, g.editor.width, g.editor.height)
                .expect("a diff tab");
            g.diff = Some(d.hit.clone());
            rows = Some(d);
        }
    }
    (f, rows.expect("a group showing a diff"))
}

/// A row's text, the runs at their columns.
fn row_text(runs: &[Run]) -> String {
    let mut out = String::new();
    for r in runs {
        while out.width() < r.col {
            out.push(' ');
        }
        out.push_str(&r.text);
    }
    out
}

fn rows_text(d: &DiffRows) -> Vec<String> {
    d.rows.iter().map(|r| row_text(r)).collect()
}

fn mouse(app: &mut App, f: &WorkspaceFrame, kind: MouseEventKind, (x, y): (u16, u16)) {
    app.workspace_mouse(f, i32::from(x), i32::from(y), MouseAction::new(kind, (x, y)));
}

/// The window cell of the diff's local cell `at` (the editor area's origin added).
fn window(f: &WorkspaceFrame, at: (u16, u16)) -> (u16, u16) {
    let g = f.groups.iter().find(|g| g.content == GroupContent::Diff).unwrap();
    (g.editor.x + at.0, g.editor.y + at.1)
}

/// The local cell of the row showing `needle` after its line number (column of the text).
fn find(d: &DiffRows, needle: &str) -> (u16, u16) {
    for (y, text) in rows_text(d).iter().enumerate() {
        if let Some(byte) = text.find(needle) {
            return (text[..byte].width() as u16, y as u16);
        }
    }
    panic!("{needle:?} not in {:?}", rows_text(d));
}

fn diff(app: &App) -> &crate::diff_view::DiffTab {
    app.group().active_diff().expect("a diff tab")
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_i_side_by_side_rows_have_titles_numbers_and_highlights() {
    let (_d, root, state) = dirs();
    let mut app = open(&root, &state, ORIGINAL, CHANGED).await;
    let (f, d) = frame(&mut app, 120, 24);
    assert_eq!(f.groups[0].content, GroupContent::Diff);
    assert_eq!(d.rows.len(), usize::from(f.groups[0].editor.height));
    let text = rows_text(&d);
    // The header: the sides' titles, the number of changes and the Open File button.
    assert!(
        text[0].contains("Index") && text[0].contains("Working Tree"),
        "{}",
        text[0]
    );
    assert!(text[0].contains("change"), "{}", text[0]);
    assert!(d.hit.open_file.is_some());
    // Two columns: old text left, new right, on one row.
    assert!(d.hit.divider.is_some());
    let row = text.iter().find(|t| t.contains("beta two")).expect("the changed row");
    assert!(row.contains("beta TWO"), "{row}");
    assert!(row.find("beta two") < row.find("beta TWO"));
    assert!(text.iter().any(|t| t.contains("delta four")));
    // Line numbers (1-based) lead each side.
    assert!(
        text.iter()
            .any(|t| t.trim_start().starts_with('1') && t.contains("alpha one"))
    );
    // The changed word is on the text background, its row on the line background.
    let theme = &app.theme;
    let inserted_text = theme.neutral("diffEditor.insertedTextBackground").bg;
    let inserted_line = theme.neutral("diffEditor.insertedLineBackground").bg;
    let y = text.iter().position(|t| t.contains("beta TWO")).unwrap();
    let word = d.rows[y]
        .iter()
        .find(|r| r.text.contains("TWO"))
        .expect("a run with the word");
    assert_eq!(word.style.bg, inserted_text);
    let line = d.rows[y].iter().rfind(|r| r.text.contains("beta")).unwrap();
    assert!(line.style.bg == inserted_line || line.style.bg == inserted_text);
    // A Stage button on the change's first row, in the hit data and as a run.
    assert!(!d.hit.buttons.is_empty());
    assert!(text.iter().any(|t| t.contains(" Stage ")));
    // The unstaged diff's Revert button, at the left column's right end.
    assert!(!d.hit.reverts.is_empty());
    assert!(text.iter().any(|t| t.contains(" Revert ")));
    // The caret is in view on the changed row's right side.
    assert!(d.cursor.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_i_narrow_diff_is_inline() {
    let (_d, root, state) = dirs();
    let mut app = open(&root, &state, ORIGINAL, CHANGED).await;
    let (_f, d) = frame(&mut app, 60, 24);
    assert_eq!(d.hit.divider, None);
    assert_eq!(d.hit.text_x[0], d.hit.text_x[1]);
    let text = rows_text(&d);
    let old = text
        .iter()
        .position(|t| t.contains("beta two"))
        .expect("the removed line");
    let new = text
        .iter()
        .position(|t| t.contains("beta TWO"))
        .expect("the added line");
    assert!(old < new && !text[old].contains("beta TWO"));
    // Inline: Revert sits left of Stage on the change's first row.
    let (rect, _) = d.hit.reverts[0];
    let stage = d.hit.buttons[0].0;
    assert!(rect.x < stage.x && rect.y == stage.y, "{rect:?} {stage:?}");
    let removed = app.theme.neutral("diffEditor.removedLineBackground").bg;
    assert!(d.rows[old].iter().any(|r| r.style.bg == removed));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_i_click_moves_the_caret_and_a_drag_selects() {
    let (_d, root, state) = dirs();
    let mut app = open(&root, &state, ORIGINAL, CHANGED).await;
    let (f, d) = frame(&mut app, 120, 24);
    // `gamma` on the right side: the second occurrence of the text on its row.
    let (x, y) = find(&d, "gamma three");
    let row = &rows_text(&d)[usize::from(y)];
    let right_x = row.rfind("gamma three").unwrap() as u16;
    assert!(right_x > x);
    let at = window(&f, (right_x + 3, y));
    mouse(&mut app, &f, MouseEventKind::Down(MouseButton::Left), at);
    mouse(&mut app, &f, MouseEventKind::Up(MouseButton::Left), at);
    let caret = diff(&app).caret;
    assert_eq!((caret.right, caret.head), (true, (2, 3)));
    // Drag from the start of `alpha` (right side) to column 4 selects them.
    let (f, d) = frame(&mut app, 120, 24);
    let (_, y) = find(&d, "alpha one");
    let row = &rows_text(&d)[usize::from(y)];
    let ax = row.rfind("alpha one").unwrap() as u16;
    mouse(
        &mut app,
        &f,
        MouseEventKind::Down(MouseButton::Left),
        window(&f, (ax, y)),
    );
    mouse(
        &mut app,
        &f,
        MouseEventKind::Drag(MouseButton::Left),
        window(&f, (ax + 4, y)),
    );
    mouse(
        &mut app,
        &f,
        MouseEventKind::Up(MouseButton::Left),
        window(&f, (ax + 4, y)),
    );
    let caret = diff(&app).caret;
    assert_eq!((caret.anchor, caret.head), ((0, 0), (0, 4)));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_i_wheel_scrolls_the_rows() {
    let (_d, root, state) = dirs();
    let original = numbered(80);
    let changed = original.replacen("line 0\n", "line zero\n", 1);
    let mut app = open(&root, &state, &original, &changed).await;
    let (f, d) = frame(&mut app, 120, 24);
    assert_eq!(diff(&app).top, 0);
    let inside = window(&f, (d.hit.text_x[1] + 2, 5));
    mouse(&mut app, &f, MouseEventKind::ScrollDown, inside);
    assert!(diff(&app).top > 0);
    let (_f, d) = frame(&mut app, 120, 24);
    assert!(!rows_text(&d).iter().any(|t| t.contains("line zero")));
}

#[tokio::test(flavor = "multi_thread")]
async fn gui_i_stage_button_stages_the_change() {
    let (_d, root, state) = dirs();
    let mut app = open(&root, &state, ORIGINAL, CHANGED).await;
    let (f, d) = frame(&mut app, 120, 24);
    let (rect, _) = d.hit.buttons[0];
    let at = window(&f, (rect.x + 1, rect.y));
    mouse(&mut app, &f, MouseEventKind::Down(MouseButton::Left), at);
    mouse(&mut app, &f, MouseEventKind::Up(MouseButton::Left), at);
    assert!(settle_diffs(&mut app).await);
    // Two changes were there; the staged one is gone from the unstaged diff.
    let doc = diff(&app).doc.as_ref().unwrap();
    assert_eq!(doc.hunks.len(), 1);
}

/// The rows' colours are the theme's neutral styles exactly (no round trip through the terminal's
/// colour depth): the header's background, the Stage button's foreground and a line's number.
#[tokio::test(flavor = "multi_thread")]
async fn gui_i_colours_are_the_themes_neutral_styles() {
    let (_d, root, state) = dirs();
    let mut app = open(&root, &state, ORIGINAL, CHANGED).await;
    // A 256-colour theme: what the terminal would downgrade must stay exact here.
    app.theme = crate::theme::Theme::dark_plus(false);
    let (_f, d) = frame(&mut app, 120, 24);
    let theme = &app.theme;
    assert_eq!(d.base, theme.neutral("editor"));
    assert_eq!(d.rows[0][0].style.bg, theme.neutral("diffEditor.header").bg);
    let stage = d
        .rows
        .iter()
        .flatten()
        .find(|r| r.text == " Stage ")
        .expect("a Stage run");
    assert_eq!(stage.style.fg, theme.neutral("quickDiff.action").fg);
    let gutter = d
        .rows
        .iter()
        .flatten()
        .find(|r| r.text.trim() == "1")
        .expect("a line number");
    assert_eq!(gutter.style.fg, theme.neutral("gutter").fg);
}

/// Only the focused editor shows the caret: with focus in the side panel the diff reports no caret
/// cell, and it comes back with the focus.
#[tokio::test(flavor = "multi_thread")]
async fn gui_i_the_caret_shows_only_while_the_editor_has_focus() {
    let (_d, root, state) = dirs();
    let mut app = open(&root, &state, ORIGINAL, CHANGED).await;
    let (f, d) = frame(&mut app, 120, 24);
    assert!(d.cursor.is_some());
    let id = f.groups[0].id;
    let (w, h) = (f.groups[0].editor.width, f.groups[0].editor.height);
    app.test_execute(crate::command::Command::FocusExplorer);
    let unfocused = app.group_diff(id, w, h).expect("a diff tab");
    assert_eq!(unfocused.cursor, None);
    app.test_execute(crate::command::Command::FocusGroup(1));
    assert!(app.group_diff(id, w, h).expect("a diff tab").cursor.is_some());
}
