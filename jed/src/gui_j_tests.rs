//! gui-j's "Done when", the jed side: gui-j1 — a shell tab in an editor group fits its run
//! through `fit_terminal` and `group_shell` lays its screen out as neutral rows (the terminal
//! cells' colours, the mouse selection, the search bar and the cursor), and keys reach the shell's
//! run; gui-j2 — the bottom panel's neutral model (`App::panel_view`) and the pointer over it
//! (`App::panel_target`), from the same pieces the TUI's `ui::panel` / `ui::task` draw.

use std::path::Path;

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;

use crate::app::App;
use crate::fixes_tests;
use crate::layout::{PanelTab, task_area};
use crate::milestone12_tests;
use crate::mouse_target::{MouseAction, MouseTarget, PanelHit, TermPoint};
use crate::shell_tests::{dirs, draw, screen_text, shell_app};

/// A workspace app with the fake shell open in the active editor group, at its prompt on a
/// 40 x 8 screen.
async fn shell_group(root: &Path, state: &Path) -> App {
    let mut app = shell_app(root, state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    draw(&mut app, 40, 8);
    assert!(
        app.settle(|a| screen_text(a).contains(jterm::testing::FAKE_PROMPT))
            .await,
        "the shell reached its prompt:\n{}",
        screen_text(&app)
    );
    app
}

/// `group_shell` lays the shell's screen out: its rows carry the screen's text, and its cursor
/// sits on the screen's cursor (the group is focused).
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_group_shell_rows_match_the_screen() {
    let (_d, root, state) = dirs();
    let mut app = shell_group(&root, &state).await;
    let id = app.group().active_shell().unwrap().run.id;
    app.fit_terminal(id, 8, 40);
    app.group().active_shell().unwrap().run.write(b"hello");
    assert!(
        app.settle(|a| screen_text(a).contains("hello")).await,
        "the shell echoed the input:\n{}",
        screen_text(&app)
    );
    let (row, col) = app
        .group()
        .active_shell()
        .unwrap()
        .run
        .screen()
        .screen()
        .cursor_position();

    let term = app.group_shell(app.groups.active, 40, 8).expect("a shell tab's rows");
    let drawn: String = term
        .rows
        .iter()
        .flat_map(|row| row.iter().map(|run| run.text.as_str()))
        .collect();
    assert!(drawn.contains("hello"), "{drawn:?}");
    assert_eq!(term.cursor, Some((col, row)), "the terminal cursor, focused");
}

/// A key bound to nothing while a shell tab has the keys goes to the shell (the fake shell echoes
/// it back).
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_keys_reach_the_shell() {
    let (_d, root, state) = dirs();
    let mut app = shell_group(&root, &state).await;
    app.press(KeyCode::Char('x'), KeyModifiers::NONE);
    assert!(
        app.settle(|a| screen_text(a).contains("x")).await,
        "the shell echoed the key:\n{}",
        screen_text(&app)
    );
}

/// A left drag over the shell's editor selects the row it covers: the mouse resolves the shell
/// through `ViewPoint::Terminal` / `DragPoint::Terminal` (no TUI `hits`), and the cell is the
/// editor-local one, not shifted by the editor's origin (below the tab bar).
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_mouse_selects_the_shell() {
    let (_d, root, state) = dirs();
    let mut app = shell_group(&root, &state).await;
    let id = app.group().active_shell().unwrap().run.id;
    app.fit_terminal(id, 8, 40);
    app.group().active_shell().unwrap().run.write(b"echo hi\r\n");
    assert!(
        app.settle(|a| screen_text(a).lines().count() >= 2).await,
        "the prompt moved to a second row:\n{}",
        screen_text(&app)
    );
    let f = app.workspace_frame(40, 8);
    let ed = f.groups[0].editor;
    app.group_shell(f.groups[0].id, ed.width, ed.height);
    let mut mouse = |kind, col: u16, row: u16| {
        let (x, y) = (ed.x + col, ed.y + row);
        app.workspace_mouse(&f, i32::from(x), i32::from(y), MouseAction::new(kind, (x, y)));
    };
    // Drag across the screen's second row (below the prompt row), from column 2 to 6.
    mouse(MouseEventKind::Down(MouseButton::Left), 2, 1);
    mouse(MouseEventKind::Drag(MouseButton::Left), 6, 1);
    mouse(MouseEventKind::Up(MouseButton::Left), 6, 1);
    let sel = app
        .group()
        .active_shell()
        .unwrap()
        .run
        .selection()
        .expect("a drag selects");
    let ((start_line, start_col), (end_line, end_col)) = sel.rows();
    assert_eq!(
        (start_line, end_line),
        (1, 1),
        "the selection is the screen's second row"
    );
    assert_eq!((start_col, end_col), (2, 6), "from column 2 to 6");
}

// ---- gui-j2: the bottom panel ----

/// A workspace app, trusted, with `build` run to completion and shown in the panel.
async fn task_panel() -> (tempfile::TempDir, App, crate::tasks::RunId) {
    let dir = tempfile::tempdir().unwrap();
    let (root, state) = milestone12_tests::dirs(&dir);
    let mut app = milestone12_tests::open_app(
        &root,
        &state,
        Some("[tasks.build]\ncommand = \"printf 'hello\\n'; exit 0\"\n"),
    );
    app.press(KeyCode::Char('t'), KeyModifiers::NONE);
    let id = app.run_task("build").unwrap();
    assert!(milestone12_tests::settle_ended(&mut app, id).await, "the task ended");
    (dir, app, id)
}

/// `panel_view` lays the tab strip and a task tab's frame out: the PROBLEMS tab, the task's name,
/// state mark and `×`, its terminal grid and the info line.
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_panel_view_models_a_task_tab() {
    let (_dir, mut app, id) = task_panel().await;
    assert_eq!(app.ui.panel_tab, PanelTab::Task(id));
    let area = Rect::new(0, 0, 40, 8);
    let view = app.panel_view(area).expect("the panel is shown");
    let strip: String = view.rows[1].iter().map(|r| r.text.as_str()).collect();
    assert!(strip.contains("PROBLEMS"), "{strip:?}");
    assert!(strip.contains("build"), "{strip:?}");
    assert!(strip.contains("✓"), "{strip:?}");
    assert!(strip.contains("×"), "{strip:?}");
    assert_eq!(view.closes.len(), 1, "the task tab's close button");
    assert_eq!(view.closes[0].1, id);
    let term = view.term.expect("the task terminal");
    assert_eq!(term.rows.len(), usize::from(task_area(area).height));
    let (info, info_rect) = view.info.expect("the info line");
    assert_eq!(info, "printf 'hello '; exit 0", "the command, its newline flattened");
    assert_eq!(info_rect.y, 1, "the info line is on the tab strip's row");
    assert_eq!(
        info_rect.x + info_rect.width,
        view.area.right() - 1,
        "the info line hugs the right edge"
    );
}

/// The empty Problems list says so, and the tab strip has only PROBLEMS (no Locations, no tasks).
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_panel_view_models_the_empty_problems_list() {
    let dir = tempfile::tempdir().unwrap();
    let (root, state) = milestone12_tests::dirs(&dir);
    let mut app = milestone12_tests::open_app(&root, &state, None);
    app.ui.panel_visible = true;
    app.ui.panel_tab = PanelTab::Problems;
    let view = app.panel_view(Rect::new(0, 0, 40, 8)).unwrap();
    assert_eq!(view.tabs.len(), 1);
    assert_eq!(view.tabs[0].1, PanelTab::Problems);
    let list: String = view
        .rows
        .iter()
        .skip(2)
        .flat_map(|r| r.iter().map(|r| r.text.as_str()))
        .collect();
    assert!(list.contains("No problems have been detected"), "{list:?}");
}

/// `panel_target` resolves the panel's own cells: a tab, a task tab's `×`, its terminal and the
/// border row.
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_panel_target_resolves_the_panels_hits() {
    let (_dir, mut app, id) = task_panel().await;
    let area = Rect::new(0, 0, 40, 8);
    let view = app.panel_view(area).unwrap();
    let (tab_rect, _) = view.tabs.iter().find(|(_, t)| *t == PanelTab::Task(id)).unwrap();
    assert_eq!(
        app.panel_target(&view, i32::from(tab_rect.x), i32::from(tab_rect.y)),
        MouseTarget::PanelTab(PanelTab::Task(id))
    );
    let (close_rect, close_id) = view.closes[0];
    assert_eq!(close_id, id);
    assert_eq!(
        app.panel_target(&view, i32::from(close_rect.x), i32::from(close_rect.y)),
        MouseTarget::PanelTabClose(id)
    );
    let content = task_area(area);
    let hit = app.panel_target(&view, i32::from(content.x + 2), i32::from(content.y + 1));
    assert_eq!(
        hit,
        MouseTarget::Panel(PanelHit {
            row: None,
            term: Some(TermPoint {
                col: 2,
                row: 1,
                width: content.width,
                height: content.height,
                inside: true,
            }),
        }),
        "the task terminal's cell, counted from the task area's top left"
    );
    assert_eq!(app.panel_target(&view, 0, 0), MouseTarget::PanelBorder);
}

/// The panel region the TUI draws equals `panel_view` painted straight back (the model and the
/// TUI's painting agree, cell for cell).
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_the_panel_paints_identically_from_the_model() {
    let (_dir, mut app, _id) = task_panel().await;
    let tui = draw(&mut app, 60, 16);
    let panel = app.hits.regions.panel.expect("the panel is shown");
    let view = app.panel_view(Rect::new(0, 0, panel.width, panel.height)).unwrap();
    let truecolor = app.theme.truecolor();
    let mut painted = Terminal::new(TestBackend::new(panel.width, panel.height)).unwrap();
    painted
        .draw(|f| {
            let out = f.buffer_mut();
            out.set_style(
                Rect::new(0, 0, panel.width, panel.height),
                view.base.to_ratatui(truecolor),
            );
            for (i, row) in view.rows.iter().enumerate() {
                let y = i as u16;
                for run in row {
                    let x = run.col as u16;
                    let room = panel.width.saturating_sub(x) as usize;
                    out.set_stringn(x, y, &run.text, room, run.style.to_ratatui(truecolor));
                }
            }
            if let Some(term) = &view.term {
                out.set_style(term.area, term.base.to_ratatui(truecolor));
                for (i, row) in term.rows.iter().enumerate() {
                    let y = term.area.y + i as u16;
                    for run in row {
                        let x = term.area.x + run.col as u16;
                        let room = term.area.right().saturating_sub(x) as usize;
                        out.set_stringn(x, y, &run.text, room, run.style.to_ratatui(truecolor));
                    }
                }
            }
        })
        .unwrap();
    let model = painted.backend().buffer();
    let tui_buf = tui.backend().buffer();
    // Row 0 is the border (`borders` draws it after the panel, over the model's base fill).
    for y in 1..panel.height {
        for x in 0..panel.width {
            let a = &tui_buf[(panel.x + x, panel.y + y)];
            let b = &model[(x, y)];
            assert_eq!(
                (a.symbol(), a.fg, a.bg, a.modifier, a.underline_color),
                (b.symbol(), b.fg, b.bg, b.modifier, b.underline_color),
                "panel cell ({x},{y})"
            );
        }
    }
}

/// The full text of row `y` of the panel's model, blank cells filled in (runs carry their column).
fn row_text(view: &crate::panel_rows::PanelView, y: usize) -> String {
    let width = view.area.width as usize;
    let mut cells = vec![' '; width];
    for run in &view.rows[y] {
        for (k, ch) in run.text.chars().enumerate() {
            let col = run.col + k;
            if col < width {
                cells[col] = ch;
            }
        }
    }
    cells.into_iter().collect()
}

/// The Problems list's rows are laid out as the TUI drew them: the badge count on PROBLEMS, a
/// file's name with its count right-aligned, and a problem indented 3 cells whose message is cut
/// with an ellipsis to leave room for its `source(code) [Ln x, Col y]` tail.
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_the_problems_list_formats_its_rows() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _fake, _root) = fixes_tests::fixes_app(dir.path(), false).await;
    app.ui.panel_visible = true;
    app.ui.panel_tab = PanelTab::Problems;
    let view = app.panel_view(Rect::new(0, 0, 60, 12)).unwrap();

    // The tab strip: PROBLEMS with the 5 problems' badge.
    let strip = row_text(&view, 1);
    assert_eq!(strip, format!("{:<60}", " PROBLEMS  5"), "the badge count");

    // The file row: its name, then the count right-aligned in the list (its last column is the
    // scroll bar, taken by `take_column`).
    let file = row_text(&view, 2);
    assert!(file.starts_with(" a.cpp"), "{file:?}");
    assert_eq!(&file[55..58], " 5 ", "the count right-aligned: {file:?}");

    // The first problem: the warning's icon at the 3-cell indent, its message cut (ellipsis at the
    // cut) to leave room for the dimmed `source(code) [Ln x, Col y]` tail.
    let problem = row_text(&view, 3);
    let chars: Vec<char> = problem.chars().collect();
    assert_eq!(chars[3], '⚠', "the icon at the indent: {problem:?}");
    assert_eq!(
        chars[5..17].iter().collect::<String>(),
        "unused varia",
        "the message cut: {problem:?}"
    );
    assert_eq!(chars[17], '…', "the cut's ellipsis: {problem:?}");
    assert_eq!(
        chars[20..58].iter().collect::<String>(),
        "clang(-Wunused-variable) [Ln 6, Col 5]",
        "the tail: {problem:?}"
    );
}
