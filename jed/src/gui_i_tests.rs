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

use crate::app::{App, GroupContent, GroupLayouts, GroupRows, WorkspaceFrame};
use crate::diff_rows::DiffRows;
use crate::editor_rows::Run;
use crate::milestone10_tests::{dirs, numbered, open_file_app, repo_with, run_command, settle_diffs, settle_markers};
use crate::mouse_target::MouseAction;

const ORIGINAL: &str = "alpha one\nbeta two\ngamma three\n";
const CHANGED: &str = "alpha one\nbeta TWO\ngamma three\ndelta four\n";

/// A drawn workspace: the frame and the hit data its `group_*` calls gave.
struct Drawn {
    frame: WorkspaceFrame,
    layouts: GroupLayouts,
}

impl std::ops::Deref for Drawn {
    type Target = WorkspaceFrame;
    fn deref(&self) -> &WorkspaceFrame {
        &self.frame
    }
}

/// An app with the unstaged diff of `f.txt` open (`original` committed, `changed` in the tree).
async fn open(root: &Path, state: &Path, original: &str, changed: &str) -> App {
    repo_with(root, &[("f.txt", original)], &[("f.txt", changed)]);
    let mut app = open_file_app(root, state, "f.txt");
    assert!(settle_markers(&mut app).await);
    run_command(&mut app, "Git: Open Changes");
    assert!(settle_diffs(&mut app).await);
    app
}

/// The workspace in `w` x `h` cells as jed-gui lays it out: each diff group's rows, its hit data
/// kept for the pointer.
fn frame(app: &mut App, w: u16, h: u16) -> (Drawn, DiffRows) {
    let f = app.workspace_frame(w, h);
    let mut layouts = GroupLayouts::default();
    let mut rows = None;
    for g in &f.groups {
        if g.content == GroupContent::Diff {
            let l = app
                .group_diff(g.id, g.editor.width, g.editor.height)
                .expect("a diff tab");
            layouts.push(l.hit.clone());
            rows = Some(match l.rows {
                GroupRows::Diff(d) => d,
                _ => unreachable!("a diff tab's rows"),
            });
        }
    }
    (Drawn { frame: f, layouts }, rows.expect("a group showing a diff"))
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

fn mouse(app: &mut App, f: &WorkspaceFrame, layouts: &GroupLayouts, kind: MouseEventKind, (x, y): (u16, u16)) {
    app.workspace_mouse(
        f,
        layouts,
        None,
        i32::from(x),
        i32::from(y),
        MouseAction::new(kind.into(), 0),
    );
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
    mouse(&mut app, &f, &f.layouts, MouseEventKind::Down(MouseButton::Left), at);
    mouse(&mut app, &f, &f.layouts, MouseEventKind::Up(MouseButton::Left), at);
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
        &f.layouts,
        MouseEventKind::Down(MouseButton::Left),
        window(&f, (ax, y)),
    );
    mouse(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::Drag(MouseButton::Left),
        window(&f, (ax + 4, y)),
    );
    mouse(
        &mut app,
        &f,
        &f.layouts,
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
    mouse(&mut app, &f, &f.layouts, MouseEventKind::ScrollDown, inside);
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
    mouse(&mut app, &f, &f.layouts, MouseEventKind::Down(MouseButton::Left), at);
    mouse(&mut app, &f, &f.layouts, MouseEventKind::Up(MouseButton::Left), at);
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
    assert_eq!(unfocused.diff_rows().expect("a diff tab").cursor, None);
    app.test_execute(crate::command::Command::FocusGroup(1));
    assert!(
        app.group_diff(id, w, h)
            .expect("a diff tab")
            .diff_rows()
            .expect("a diff tab")
            .cursor
            .is_some()
    );
}

// gui-i2: review threads, the find widget and popups over a diff tab.

/// The find widget is laid out over a diff tab: the frame has its view and the diff keeps its
/// rows (the widget covers the top ones).
#[tokio::test(flavor = "multi_thread")]
async fn gui_i_the_find_widget_is_laid_out_over_a_diff_tab() {
    let (_d, root, state) = dirs();
    let mut app = open(&root, &state, ORIGINAL, CHANGED).await;
    let (before, _) = frame(&mut app, 120, 24);
    app.test_execute(crate::command::Command::OpenFind);
    let (f, _) = frame(&mut app, 120, 24);
    let v = f.find.as_ref().expect("a find view over the diff");
    assert_eq!(f.groups[0].editor, before.groups[0].editor);
    assert_eq!(v.rect.y, f.groups[0].editor.y);
}

/// A review diff's thread block takes a press on its Reply button through the frame's hit and
/// opens the comment box.
#[tokio::test(flavor = "multi_thread")]
async fn gui_i_a_thread_buttons_press_opens_the_comment_box() {
    let (_d, root, state) = dirs();
    repo_with_a(&root);
    let mut app = open_file_app(&root, &state, "a.txt");
    let head = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&root)
        .output()
        .unwrap();
    app.test_execute(crate::command::Command::FocusScm);
    assert!(app.settle(|a| a.git.status.is_some()).await);
    app.demo_review_diff(String::from_utf8(head.stdout).unwrap().trim());
    assert!(
        app.settle(|a| a.group().active_diff().is_some_and(|d| d.doc.is_some()))
            .await,
        "the review diff loads"
    );
    let (f, _) = frame(&mut app, 120, 30);
    let hit = f.layouts.get(f.groups[0].id).and_then(|h| h.diff.clone()).unwrap();
    assert_eq!(hit.blocks.len(), 1);
    let b = &hit.blocks[0];
    let at = window(&f, (b.rect.x + 3, b.rect.y + b.rect.height - 2));
    mouse(&mut app, &f, &f.layouts, MouseEventKind::Down(MouseButton::Left), at);
    assert_eq!(app.test_composer_text().as_deref(), Some(""));
}

fn repo_with_a(root: &Path) {
    crate::milestone10_tests::repo_with(root, &[("a.txt", "one\ntwo\n")], &[]);
}

/// The floating Comment button on a review diff's selection: a press on it, through the frame's
/// `DiffHit`, opens a new comment box.
#[tokio::test(flavor = "multi_thread")]
async fn gui_i_the_comment_button_opens_a_comment_box() {
    use crate::mr_review_tests::drafts::{boot, select, world};
    let dir = tempfile::tempdir().unwrap();
    let (root, _main, server) = world(dir.path());
    let mut app = boot(&root, &server, Some(dir.path().join("state"))).await;
    select(&mut app, true, 1, 2, 2);
    let (f, _) = frame(&mut app, 120, 30);
    let r = f
        .layouts
        .get(f.groups[0].id)
        .and_then(|h| h.diff.as_ref())
        .unwrap()
        .comment
        .expect("the Comment button is drawn");
    assert_eq!(app.test_composer_text(), None);
    mouse(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::Down(MouseButton::Left),
        window(&f, (r.x + 2, r.y)),
    );
    assert_eq!(app.test_composer_text().as_deref(), Some(""));
    // With the box open the button is gone.
    let (f, _) = frame(&mut app, 120, 30);
    assert!(
        f.layouts
            .get(f.groups[0].id)
            .and_then(|h| h.diff.as_ref())
            .unwrap()
            .comment
            .is_none()
    );
}

/// A thread's buttons, pressed through the frame's `DiffHit`: Resolve posts the resolve request,
/// Delete asks to confirm, Edit opens the box with the comment's text.
#[tokio::test(flavor = "multi_thread")]
async fn gui_i_a_threads_resolve_delete_and_edit_buttons_press_through_the_frame() {
    use crate::mr_review_tests::write::{boot, repo, requests, server};
    let dir = tempfile::tempdir().unwrap();
    let (root, head, main) = repo(dir.path());
    let server = server(&main, &head, &head, crate::forge::fake::Reply::json("{}"));
    let mut app = boot(&root, &server, None).await;
    let (f, d) = frame(&mut app, 120, 30);
    // Resolve posts the thread's resolve request.
    let at = find(&d, "[Resolve]");
    mouse(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::Down(MouseButton::Left),
        window(&f, (at.0 + 2, at.1)),
    );
    assert!(
        app.settle(|_| requests(&server, "POST").iter().any(|r| r.target.ends_with("/resolve")))
            .await
    );
    assert!(app.settle(|a| !a.review.writing).await);
    let (f, d) = frame(&mut app, 120, 30);
    let at = find(&d, "[Delete]");
    mouse(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::Down(MouseButton::Left),
        window(&f, (at.0 + 2, at.1)),
    );
    assert!(matches!(
        app.prompt,
        Some(crate::app::Prompt::ConfirmDeleteComment { .. })
    ));
    app.press(crossterm::event::KeyCode::Esc, crossterm::event::KeyModifiers::NONE);
    let (f, d) = frame(&mut app, 120, 30);
    let at = find(&d, "[Edit]");
    mouse(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::Down(MouseButton::Left),
        window(&f, (at.0 + 2, at.1)),
    );
    assert!(
        app.test_composer_text().is_some_and(|t| !t.is_empty()),
        "the box holds the comment"
    );
}

/// A review diff's inline blame hash, as `diff_rows` lays it out into the frame, opens its
/// commit on a press through `workspace_mouse`.
#[tokio::test(flavor = "multi_thread")]
async fn gui_i_a_blame_hash_press_opens_the_commit() {
    use crate::blame::Want;
    use crate::mr_review_tests::{open_file, shown};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _server, _main) = shown(dir.path()).await;
    open_file(&mut app, "mod.txt").await;
    let file = |a: &App| {
        a.buffers
            .iter()
            .find(|(_, b)| b.has_file())
            .map(|(_, b)| b.blame.running())
    };
    assert!(app.settle(|a| file(a).is_some()).await);
    app.test_execute(crate::command::Command::ToggleBlame);
    assert!(
        app.settle(|a| a
            .buffers
            .iter()
            .find(|(_, b)| b.has_file())
            .is_some_and(|(_, b)| !b.blame.running()
                && !b.blame.walking()
                && b.blame.want(b.revision()) == Want::Nothing))
            .await
    );
    // The caret on the changed line (the second row is its deleted line).
    app.press(crossterm::event::KeyCode::Down, crossterm::event::KeyModifiers::NONE);
    let (f, _) = frame(&mut app, 120, 30);
    let (rect, id) = f
        .layouts
        .get(f.groups[0].id)
        .and_then(|h| h.blame_hash.clone())
        .expect("the hash's cells are in the frame");
    assert!(!id.is_empty());
    let ed = f.groups[0].editor;
    mouse(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::Down(MouseButton::Left),
        (ed.x + rect.x, ed.y + rect.y),
    );
    assert!(
        app.active_buffer().is_some_and(|b| b.commit.is_some()),
        "a commit tab is active"
    );
}

// FLAKE: 2026-12-01, `app.buffers` had no file buffer once in a full workspace run (the setup
// hadn't loaded the reviewed file yet); it passed on every re-run. The failing path below dumps
// what was loaded so the next occurrence can be told apart from a real setup break.
/// `popup_place::diff_cell_of` puts a diff's anchor in the right side's text column, on the row
/// showing its line. A review diff is always inline (both columns coincide), so the hit's
/// columns are set apart by hand.
#[tokio::test(flavor = "multi_thread")]
async fn gui_i_a_diff_anchor_cell_is_in_the_right_sides_text_column() {
    use crate::mr_review_tests::drafts::{boot, world};
    let dir = tempfile::tempdir().unwrap();
    let (root, _main, server) = world(dir.path());
    let mut app = boot(&root, &server, Some(dir.path().join("state"))).await;
    let (f, d) = frame(&mut app, 120, 30);
    let mut hit = f.layouts.get(f.groups[0].id).and_then(|h| h.diff.clone()).unwrap();
    hit.text_x = [hit.text_x[0], hit.text_x[0] + 40];
    let buf = app
        .buffers
        .iter()
        .find(|(_, b)| b.has_file())
        .map(|(_, b)| b)
        .unwrap_or_else(|| {
            eprintln!(
                "FLAKE gui_i_a_diff_anchor_cell_is_in_the_right_sides_text_column: no file buffer; \
                 loaded: {:?}",
                app.buffers
                    .iter()
                    .map(|(id, b)| (id, b.path.display().to_string(), b.has_file()))
                    .collect::<Vec<_>>()
            );
            panic!("no loaded file buffer")
        });
    let at = crate::buffer::pos::line_start(&buf.rope, 2);
    let (x, y) = crate::popup_place::diff_cell_of(&buf.rope, diff(&app), &hit, at, 4).expect("the row is shown");
    assert_eq!(x, hit.text_x[1]);
    let (_, row) = find(&d, "m3");
    assert_eq!(y, row);
}

// ---- gui-i3: hex tabs ----

mod hex {
    use super::*;
    use crate::command::Command;
    use crate::editor_rows::Run;
    use crate::hex::{self, ByteOrder, Column};
    use crate::hex_rows::HexRows;
    use crate::hex_tests::{hex_app, quick_open, settle_count};

    /// The workspace in `w` x `h` cells as jed-gui lays it out: each hex group's rows, its hit
    /// data kept for the pointer.
    fn frame(app: &mut App, w: u16, h: u16) -> (Drawn, HexRows) {
        let f = app.workspace_frame(w, h);
        let mut layouts = GroupLayouts::default();
        let mut rows = None;
        for g in &f.groups {
            if g.content == GroupContent::Hex {
                let l = app.group_hex(g.id, g.editor.width, g.editor.height).expect("a hex tab");
                layouts.push(l.hit.clone());
                rows = Some(match l.rows {
                    GroupRows::Hex(r) => r,
                    _ => unreachable!("a hex tab's rows"),
                });
            }
        }
        (Drawn { frame: f, layouts }, rows.expect("a group showing a hex tab"))
    }

    async fn open() -> (tempfile::TempDir, App) {
        let (d, _root, mut app) = hex_app().await;
        quick_open(&mut app, "bin.dat").await;
        assert!(app.active_hex().is_some());
        (d, app)
    }

    fn text(r: &HexRows) -> Vec<String> {
        r.rows.iter().map(|row| row_text(row)).collect()
    }

    fn origin(f: &WorkspaceFrame) -> (u16, u16) {
        let g = f.groups.iter().find(|g| g.content == GroupContent::Hex).unwrap();
        (g.editor.x, g.editor.y)
    }

    fn hex_tab(app: &App) -> &hex::HexTab {
        app.active_hex().expect("a hex tab")
    }

    fn run_at(r: &HexRows, row: usize, col: usize) -> &Run {
        r.rows[row]
            .iter()
            .find(|run| run.col <= col && col < run.col + run.text.width())
            .unwrap_or_else(|| panic!("no run at {row},{col}"))
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn gui_i_hex_rows_have_offsets_hex_and_ascii_in_theme_styles() {
        let (_d, mut app) = open().await;
        let (f, r) = frame(&mut app, 120, 24);
        assert_eq!(f.groups[0].content, GroupContent::Hex);
        assert_eq!(r.rows.len(), usize::from(f.groups[0].editor.height));
        assert_eq!(r.text.width, r.area.width, "no inspector: the rows take the area");
        let t = text(&r);
        assert!(t[0].starts_with("00000000"), "{}", t[0]);
        assert!(t[0].contains("7f 45 4c 46"), "{}", t[0]);
        assert!(t[0].contains("|.ELF"), "{}", t[0]);
        let theme = &app.theme;
        assert_eq!(run_at(&r, 0, 0).style.fg, theme.neutral("hexEditor.offset").fg);
        // The DEL byte is not printable: its hex digits are dimmed.
        let dim = theme.neutral("hexEditor.nonPrintable").fg;
        assert_eq!(
            run_at(&r, 0, r.text.x as usize + hex_tab(&app).layout.hex_col(0))
                .style
                .fg,
            dim
        );
        // The border bars.
        let bar = hex_tab(&app).layout.bar_col();
        assert_eq!(run_at(&r, 0, bar).style.fg, theme.neutral("hexEditor.border").fg);
        // The caret: one cell in the hex column (focused), the ascii column shows the other cursor.
        let (cx, cy) = r.cursor.expect("focused caret");
        assert_eq!((cx as usize, cy), (hex_tab(&app).layout.hex_col(0), 0));
        let other = theme.neutral("editor.cursor.secondary").mods;
        assert!(
            run_at(&r, 0, hex_tab(&app).layout.ascii_col(0))
                .style
                .mods
                .contains(other)
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn gui_i_hex_caret_only_when_focused_and_selection_runs() {
        let (_d, mut app) = open().await;
        app.test_execute(Command::OpenFind);
        // (An open widget takes the keyboard: no caret.)
        let (_f, r) = frame(&mut app, 120, 24);
        assert!(r.cursor.is_none());
        app.test_execute(Command::Find(crate::command::FindCommand::Close));
        let (_f, r) = frame(&mut app, 120, 24);
        assert!(r.cursor.is_some());
        let h = app.groups.get_mut(app.groups.active).unwrap().active_hex_mut().unwrap();
        h.move_to(2, false);
        h.move_to(5, true);
        let sel = h.selection().expect("a selection");
        assert_eq!(sel, 2..6);
        let (_f, r) = frame(&mut app, 120, 24);
        let selection = app.theme.neutral("editor.selection").bg;
        let l = hex_tab(&app).layout;
        for i in 2..6 {
            assert_eq!(run_at(&r, 0, l.hex_col(i)).style.bg, selection, "hex {i}");
            assert_eq!(run_at(&r, 0, l.ascii_col(i)).style.bg, selection, "ascii {i}");
        }
        // The gap between two selected bytes' hex is selected too; outside it isn't.
        assert_eq!(run_at(&r, 0, l.hex_col(2) + 2).style.bg, selection);
        assert_ne!(run_at(&r, 0, l.ascii_col(7)).style.bg, selection);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn gui_i_hex_inspector_panel_and_its_toggle_through_the_mouse() {
        let (_d, mut app) = open().await;
        app.test_execute(Command::HexToggleInspector);
        let (f, r) = frame(&mut app, 120, 30);
        let hit = r.hit.clone().expect("the inspector's hit data");
        assert!(r.text.width < r.area.width, "the rows leave room for the panel");
        assert!(text(&r)[0].contains("Data Inspector"));
        assert!(!hit.rows.is_empty() && hit.toggle.width > 0);
        assert_eq!(app.hex_order(), ByteOrder::Little);
        let (ox, oy) = origin(&f);
        let at = (ox + hit.toggle.x + 1, oy + hit.toggle.y);
        mouse(&mut app, &f, &f.layouts, MouseEventKind::Down(MouseButton::Left), at);
        mouse(&mut app, &f, &f.layouts, MouseEventKind::Up(MouseButton::Left), at);
        assert_eq!(app.hex_order(), ByteOrder::Big);
        // A click on a row selects it (Copy Value's source).
        let (rect, kind) = hit.rows[1];
        let at = (ox + rect.x + 2, oy + rect.y);
        mouse(&mut app, &f, &f.layouts, MouseEventKind::Down(MouseButton::Left), at);
        mouse(&mut app, &f, &f.layouts, MouseEventKind::Up(MouseButton::Left), at);
        assert_eq!(hex_tab(&app).inspected_row.map(|(k, _)| k), Some(kind));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn gui_i_hex_click_drag_and_wheel() {
        let (_d, mut app) = open().await;
        let (f, r) = frame(&mut app, 120, 24);
        let l = hex_tab(&app).layout;
        let n = l.bytes_per_row();
        let (ox, oy) = origin(&f);
        // A click on byte 5's hex cell, in row 1: the cursor and the hex column.
        let at = (ox + l.hex_col(5) as u16, oy + 1);
        mouse(&mut app, &f, &f.layouts, MouseEventKind::Down(MouseButton::Left), at);
        assert_eq!(hex_tab(&app).cursor, n + 5);
        assert_eq!(hex_tab(&app).column, Column::Hex);
        // A drag onto the ascii cell of byte 2 in row 2 selects up to it, wherever the pointer is.
        let to = (ox + l.ascii_col(2) as u16, oy + 2);
        mouse(&mut app, &f, &f.layouts, MouseEventKind::Drag(MouseButton::Left), to);
        mouse(&mut app, &f, &f.layouts, MouseEventKind::Up(MouseButton::Left), to);
        assert_eq!(hex_tab(&app).selection(), Some(n + 5..2 * n + 3));
        // The wheel scrolls without moving the cursor.
        let top = hex_tab(&app).top;
        let cursor = hex_tab(&app).cursor;
        mouse(&mut app, &f, &f.layouts, MouseEventKind::ScrollDown, at);
        assert!(hex_tab(&app).top > top);
        assert_eq!(hex_tab(&app).cursor, cursor);
        let _ = r;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn gui_i_hex_find_widget_pads_the_rows_and_marks_the_match() {
        let (_d, mut app) = open().await;
        let (f0, _) = frame(&mut app, 120, 24);
        let plain = f0.groups[0].editor;
        app.test_execute(Command::OpenFind);
        app.type_text("ELF");
        settle_count(&mut app).await;
        let (f, r) = frame(&mut app, 120, 24);
        assert!(f.find.is_some(), "the widget is laid out over the hex tab");
        let e = f.groups[0].editor;
        assert_eq!(
            (e.y, e.height),
            (plain.y + 1, plain.height - 1),
            "the rows start under it"
        );
        // The selected match (bytes 1..4) is in the find colour in both columns.
        let l = hex_tab(&app).layout;
        let find = app.theme.neutral("editor.findMatch").bg;
        assert_eq!(hex_tab(&app).selection(), Some(1..4));
        assert_eq!(run_at(&r, 0, l.hex_col(1)).style.bg, find);
        assert_eq!(run_at(&r, 0, l.ascii_col(3)).style.bg, find);
    }
}

// gui-i4: Markdown preview tabs, jed's half. `markdown::parse` gives the width-independent
// block model jed-gui typesets; the terminal's `render` is unchanged.
mod markdown_blocks {
    use crate::markdown::{self, Blocks};
    use crate::markdown_blocks::{Align, Block, inline_text};
    use crate::markdown_preview_tests::README;

    fn parsed() -> Blocks {
        markdown::parse(README)
    }

    #[test]
    fn gui_i_blocks_hold_every_block_kind_of_the_readme() {
        let b = parsed();
        let kinds: Vec<String> = b
            .blocks
            .iter()
            .map(|b| match b {
                Block::Heading { level, inlines, .. } => format!("h{level} {}", inline_text(inlines)),
                Block::Paragraph { .. } => "p".into(),
                Block::Code { lang, .. } => format!("code {lang}"),
                Block::Table { .. } => "table".into(),
                Block::List { .. } => "list".into(),
                _ => "other".into(),
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "h1 One",
                "h2 Two",
                "h3 Three",
                "h4 Four",
                "h5 Five",
                "h6 Six",
                "p",
                "code rust",
                "code ",
                "table",
                "list"
            ]
        );
        // Source lines: the H1 is line 0, the paragraph line 12.
        assert_eq!(b.blocks[0].line(), 0);
        assert_eq!(b.blocks[6].line(), 12);
        assert_eq!(b.block_at_line(13), 6);
    }

    #[test]
    fn gui_i_blocks_carry_inline_flags_code_highlights_tables_and_tasks() {
        let b = parsed();
        let Block::Paragraph { inlines, .. } = &b.blocks[6] else {
            panic!()
        };
        let em = inlines.iter().find(|i| i.text == "emphasis").unwrap();
        assert!(em.style.italic && !em.style.bold);
        let code = inlines.iter().find(|i| i.text == "code").unwrap();
        assert_eq!(code.style.key, "markdown.code");
        let Block::Code { lines, .. } = &b.blocks[7] else {
            panic!()
        };
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].iter().any(|s| s.style.key != "markdown.codeblock"),
            "the Rust line is highlighted"
        );
        assert!(lines[0].iter().all(|s| s.style.block));
        let Block::Table {
            aligns, header, rows, ..
        } = &b.blocks[9]
        else {
            panic!()
        };
        assert_eq!(aligns, &[Align::Left, Align::Right, Align::Center]);
        assert_eq!(header.len(), 3);
        assert_eq!(rows.len(), 2);
        assert_eq!(inline_text(&rows[0][2]), "\u{4e2d}\u{6587}");
        let Block::List { start, items, .. } = &b.blocks[10] else {
            panic!()
        };
        assert_eq!(*start, None);
        assert_eq!(
            items.iter().map(|i| i.task).collect::<Vec<_>>(),
            [Some(true), Some(false)]
        );
    }

    #[test]
    fn gui_i_blocks_nest_quotes_lists_links_strikes_rules_and_front_matter() {
        let b = markdown::parse(
            "---\ntitle: x\n---\n\n> quoted **bold** ~~gone~~\n\n1. one\n   - nested [link](http://e.x/)\n2. two\n\n---\n\n<div>hi</div>\n",
        );
        assert!(matches!(&b.blocks[0], Block::FrontMatter { text, .. } if text == "title: x"));
        let Block::Quote { blocks, .. } = &b.blocks[1] else {
            panic!()
        };
        let Block::Paragraph { inlines, .. } = &blocks[0] else {
            panic!()
        };
        assert!(inlines.iter().any(|i| i.text == "bold" && i.style.bold));
        assert!(inlines.iter().any(|i| i.text == "gone" && i.style.strike));
        let Block::List { start, items, .. } = &b.blocks[2] else {
            panic!()
        };
        assert_eq!(*start, Some(1));
        assert_eq!(items.len(), 2);
        let Block::List { items: inner, .. } = &items[0].blocks[1] else {
            panic!()
        };
        let Block::Paragraph { inlines, .. } = &inner[0].blocks[0] else {
            panic!()
        };
        let link = inlines.iter().find(|i| i.text == "link").unwrap();
        assert_eq!(link.url.as_deref(), Some("http://e.x/"));
        assert_eq!(link.style.key, "markdown.link");
        assert!(matches!(b.blocks[3], Block::Rule { .. }));
        assert!(matches!(&b.blocks[4], Block::Html { text, .. } if text.contains("<div>")));
    }

    #[test]
    fn gui_i_plain_text_is_every_leaf_and_the_terminal_render_is_unchanged() {
        let b = parsed();
        let plain = b.plain_text();
        assert!(plain.starts_with("One\nTwo\nThree\n"));
        assert!(plain.contains("fn main() {}\n"));
        assert!(plain.contains("Some emphasis and code text.\n"));
        // The terminal's cell layout still reads the same document.
        let doc = markdown::render(README, 80);
        assert!(doc.lines.iter().any(|l| l.text().contains("fn main() {}")));
        assert_eq!(doc.lines[0].text(), "One");
    }
}

/// gui-i5: the changed-on-disk banner as `workspace_frame` lays it out for jed-gui.
mod banner {
    use super::*;
    use crate::command::Command;
    use crate::disk::BannerAction;
    use crate::milestone10_tests::{dirs, open_file_app};
    use std::fs;

    /// A dirty `a.txt` whose file changed on disk.
    async fn conflict() -> (tempfile::TempDir, App) {
        let (d, root, state) = dirs();
        let path = root.join("a.txt");
        fs::write(&path, "one\n").unwrap();
        let mut app = open_file_app(&root, &state, "a.txt");
        app.type_text("mine ");
        fs::write(&path, "theirs\n").unwrap();
        assert!(app.settle(|a| a.active_buffer().unwrap().disk_conflict.is_some()).await);
        (d, app)
    }

    fn press(app: &mut App, f: &WorkspaceFrame, action: BannerAction) {
        let b = f.groups[0].banner.as_ref().expect("banner");
        let r = b.hit.actions.iter().find(|(_, a)| *a == action).unwrap().0;
        mouse(
            app,
            f,
            &GroupLayouts::default(),
            MouseEventKind::Down(MouseButton::Left),
            (r.x + 1, r.y),
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn gui_i_banner_takes_the_editors_first_row_and_its_buttons_resolve_it() {
        let (_d, mut app) = conflict().await;
        let f = app.workspace_frame(100, 30);
        let g = &f.groups[0];
        let b = g.banner.as_ref().expect("banner over the editor");
        assert_eq!(b.hit.row.y, g.editor.y - 1, "the editor starts below it");
        assert!(b.message.starts_with("a.txt has changed on disk, and you have unsaved"));
        assert_eq!(b.hit.actions.len(), 3);
        // A press beside the buttons only focuses; on one, it runs.
        let at = (b.hit.row.x + 4, b.hit.row.y);
        assert_eq!(
            app.workspace_target(&f, &GroupLayouts::default(), None, i32::from(at.0), i32::from(at.1)),
            crate::mouse_target::MouseTarget::Banner(g.id, None)
        );
        press(&mut app, &f, BannerAction::ShowDiff);
        assert!(app.group().active_diff().is_some());
        assert!(app.settle(|a| a.diffs_settled()).await);
        let f = app.workspace_frame(100, 30);
        assert!(f.groups[0].banner.is_some(), "a diff tab of the file shows it too");
        app.test_execute(Command::CloseTab);
        let f = app.workspace_frame(100, 30);
        press(&mut app, &f, BannerAction::KeepMine);
        let buf = app.active_buffer().unwrap();
        assert!(buf.disk_conflict.is_none() && buf.is_dirty());
        assert!(app.workspace_frame(100, 30).groups[0].banner.is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn gui_i_banner_reload_takes_the_file_and_a_one_row_editor_has_none() {
        let (_d, mut app) = conflict().await;
        assert!(
            app.workspace_frame(100, 2).groups[0].banner.is_none(),
            "it leaves the editor a row"
        );
        assert!(app.workspace_frame(100, 3).groups[0].banner.is_some());
        let f = app.workspace_frame(100, 30);
        press(&mut app, &f, BannerAction::Reload);
        assert!(app.settle(|a| a.active_buffer().unwrap().rope == "theirs\n").await);
        assert!(app.workspace_frame(100, 30).groups[0].banner.is_none());
    }

    /// A width change lays the blocks out again; it does not parse again.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_i_a_width_change_does_not_parse_again() {
        use crate::markdown_blocks::PARSES;
        use crate::markdown_preview_tests::{draw, md_app, open_preview};
        let (_d, _root, mut app) = md_app().await;
        open_preview(&mut app).await;
        draw(&mut app, 120, 30);
        let parsed = PARSES.with(|p| p.get());
        let width = |app: &crate::app::App| app.active_markdown().map(|m| m.width);
        app.test_execute(crate::command::Command::FocusNextGroup);
        let before = width(&app);
        draw(&mut app, 60, 30);
        assert_ne!(width(&app), before, "the preview was laid out at a new width");
        assert_eq!(PARSES.with(|p| p.get()), parsed, "no new parse");
    }
}
