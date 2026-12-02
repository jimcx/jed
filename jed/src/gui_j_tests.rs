//! gui-j's "Done when", the jed side: gui-j1 — a shell tab in an editor group fits its run
//! through `fit_terminal` and `group_shell` lays its screen out as neutral rows (the terminal
//! cells' colours, the mouse selection, the search bar and the cursor), and keys reach the shell's
//! run; gui-j2 — the bottom panel's neutral model (`App::panel_view`) and the pointer over it
//! (`App::panel_target`), from the same pieces the TUI's `ui::panel` / `ui::task` draw; gui-j3 — the
//! terminal area's model (`App::terminal_frame` / `terminal_target` / `terminal_strip` /
//! `column_heights`) and the pointer / drag over it (`workspace_mouse_with`); gui-j4 — the
//! feature as a whole: a shell in both areas at once, the panel over a diff and a hex tab, the
//! border drags re-fitting the column, keys reaching the area's shell, and the hidden area's
//! strip shade.

use std::path::Path;

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;

use crate::app::tab_drag::TabDrop;
use crate::app::{App, Drag, Focus, GroupContent, GroupLayouts, TerminalFrame};
use crate::command::Command;
use crate::diff_view::Pair;
use crate::fixes_tests;
use crate::group::is_terminal_group;
use crate::hex_tests;
use crate::layout::{PanelTab, task_area};
use crate::milestone12_tests;
use crate::mouse_target::{DragPoint, EditorHit, MouseAction, MouseTarget, PanelHit, TermPoint, ViewPoint};
use crate::shell_tests::{dirs, draw, screen_text, shell_app};
use crate::tab_bar::Op as TabOp;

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

    let layout = app.group_shell(app.groups.active, 40, 8).expect("a shell tab's rows");
    let term = layout.shell_rows().expect("a shell tab's rows");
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
    let mut layouts = GroupLayouts::default();
    if let Some(l) = app.group_shell(f.groups[0].id, ed.width, ed.height) {
        layouts.push(l.hit);
    }
    let mut mouse = |kind: MouseEventKind, col: u16, row: u16| {
        let (x, y) = (ed.x + col, ed.y + row);
        app.workspace_mouse(
            &f,
            &layouts,
            None,
            i32::from(x),
            i32::from(y),
            MouseAction::new(kind.into(), 0),
        );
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

// ---- gui-j3: the terminal area ----

/// The active shell of the terminal area, its run's screen text.
fn area_shell_text(app: &App) -> String {
    app.terminals
        .active_group()
        .active_shell()
        .unwrap()
        .run
        .screen()
        .screen()
        .contents()
}

/// A workspace app with the fake shell open in the terminal area at its prompt (drawn at 40 x 12).
async fn terminal_area(root: &Path, state: &Path) -> App {
    let mut app = shell_app(root, state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.test_execute(Command::NewShell);
    draw(&mut app, 40, 12);
    assert!(
        app.settle(|a| area_shell_text(a).contains(jterm::testing::FAKE_PROMPT))
            .await,
        "the area shell reached its prompt:\n{}",
        area_shell_text(&app)
    );
    app
}

/// `terminal_frame` lays the terminal area's groups out below the border row: each group's tab
/// bar carries its `TERMINAL_KEYS` letter and a `Shell` content, and its dividers are marked
/// `terminal`.
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_terminal_frame_lays_out_the_areas_groups() {
    let (_d, root, state) = dirs();
    let mut app = terminal_area(&root, &state).await;
    app.test_execute(Command::SplitRight);
    app.test_execute(Command::NewShell);
    assert_eq!(app.terminals.len(), 2, "two groups, side by side");
    let frame = app.terminal_frame(40, 12);
    assert_eq!(frame.groups.len(), 2);
    let ids = app.terminals.ids();
    for (i, g) in frame.groups.iter().enumerate() {
        assert_eq!(g.bar.y, 1, "the bar sits on the row below the border: {g:?}");
        assert_eq!(
            g.editor.y,
            g.bar.y + g.bar.height,
            "the editor sits below the bar: {g:?}"
        );
        assert_eq!(g.id, ids[i], "in reading order");
        assert!(is_terminal_group(g.id));
        assert_eq!(g.content, GroupContent::Shell);
        let label: Vec<&str> = g
            .tab_bar
            .ops
            .iter()
            .filter_map(|op| match op {
                TabOp::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert!(label.contains(&["t", "y"][i]), "the key label {i}: {label:?}");
    }
    assert!(frame.dividers.iter().all(|d| d.terminal));
}

/// `group_shell` fetches a terminal-area group's shell from `app.terminals` (its run, laid out,
/// cursor shown while the area is focused).
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_group_shell_fetches_the_areas_shell() {
    let (_d, root, state) = dirs();
    let mut app = terminal_area(&root, &state).await;
    let id = app.terminals.active;
    app.fit_terminal(app.terminals.active_group().active_shell().unwrap().run.id, 12, 40);
    app.terminals.active_group().active_shell().unwrap().run.write(b"hello");
    assert!(
        app.settle(|a| area_shell_text(a).contains("hello")).await,
        "the shell echoed the input:\n{}",
        area_shell_text(&app)
    );
    let layout = app.group_shell(id, 40, 12).expect("the area shell's rows");
    let term = layout.shell_rows().expect("a shell tab's rows");
    let drawn: String = term
        .rows
        .iter()
        .flat_map(|r| r.iter().map(|run| run.text.as_str()))
        .collect();
    assert!(drawn.contains("hello"), "{drawn:?}");
    assert!(term.cursor.is_some(), "focused: the terminal cursor");
}

/// `terminal_target` resolves the area's own cells: the border row, a tab, a divider and a
/// shell's screen.
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_terminal_target_resolves_its_hits() {
    let (_d, root, state) = dirs();
    let mut app = terminal_area(&root, &state).await;
    app.test_execute(Command::SplitRight);
    app.test_execute(Command::NewShell);
    let frame = app.terminal_frame(40, 12);
    assert_eq!(app.terminal_target(&frame, 5, 0), MouseTarget::TerminalBorder);
    let g = &frame.groups[0];
    let t = g.tab_bar.hit.tabs[0];
    assert_eq!(
        app.terminal_target(&frame, i32::from(t.x0 + 1), i32::from(g.bar.y)),
        MouseTarget::Tab(g.id, t.index)
    );
    let d = frame.dividers[0].rect;
    assert!(
        matches!(
            app.terminal_target(&frame, i32::from(d.x), i32::from(d.y)),
            MouseTarget::Divider(_)
        ),
        "the divider"
    );
    let hit = app.terminal_target(&frame, i32::from(g.editor.x + 2), i32::from(g.editor.y + 1));
    let MouseTarget::Editor(EditorHit {
        group,
        view: ViewPoint::Terminal(tp),
        ..
    }) = hit
    else {
        panic!("the shell's screen: {hit:?}");
    };
    assert_eq!(group, g.id);
    assert_eq!(
        (tp.col, tp.row),
        (2, 1),
        "the cell counts from the shell's own top-left, below the border row"
    );
    let screen = g.shell.as_ref().expect("the shell's rows").area;
    assert_eq!((tp.width, tp.height), (screen.width, screen.height));
    assert_eq!(
        screen.width,
        g.editor.width - 1,
        "the scroll bar's column is not a terminal column"
    );
    assert!(tp.inside, "the pointer is inside the shell");
}

/// `column_heights` clamps the terminal area and panel heights as `layout::compute_with` would
/// for a column of those rows (above the status bar): the area is carved off the column's bottom
/// first, then the panel, and the editor keeps `MIN_EDITOR_HEIGHT`.
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_column_heights_clamps_the_areas_heights() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.ui.terminal_visible = true;
    app.ui.terminal_height = 12;
    app.ui.panel_visible = true;
    app.ui.panel_height = 10;
    assert_eq!(app.column_heights(40), (12, 10), "both fit below the editor's minimum");
    assert_eq!(
        app.column_heights(12),
        (7, 0),
        "the terminal takes the bottom; the panel gets none"
    );
    app.ui.terminal_visible = false;
    assert_eq!(
        app.column_heights(12),
        (0, 7),
        "hidden: the panel takes the column's bottom"
    );
    assert_eq!(app.column_heights(40), (0, 10));
    app.ui.panel_visible = false;
    app.ui.terminal_visible = true;
    assert_eq!(
        app.column_heights(10),
        (5, 0),
        "the terminal keeps the editor's minimum height"
    );
    assert_eq!(
        app.column_heights(7),
        (2, 0),
        "below the minimums the editor keeps its height"
    );
}

/// The terminal area's border drag resizes it to the rows below the pointer: the area's bottom
/// is the status bar's row (exclusive), the window's rows less that one row.
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_the_terminal_border_drag_uses_the_windows_bottom() {
    let (_d, root, state) = dirs();
    let mut app = terminal_area(&root, &state).await;
    // The window is one row taller than the editor column: its last row is the status bar.
    app.screen = (40, 13);
    let frame = app.workspace_frame(40, 12);
    let tf = app.terminal_frame(40, 12);
    let terminal_y = 12 - app.terminal_rows(12);
    app.drag_start(Drag::TerminalBorder);
    let point = app.workspace_drag_point(&frame, &GroupLayouts::default(), None, Some(&tf), terminal_y, 5, 6);
    assert_eq!(point, DragPoint::TerminalBorder { row: 6, bottom: 12 });
    app.drag_move(
        &MouseTarget::Nothing,
        point,
        MouseAction::new(MouseEventKind::Drag(MouseButton::Left).into(), 0),
    );
    assert_eq!(
        app.ui.terminal_height, 6,
        "the rows below the pointer, up to the status bar's row"
    );
}

/// A press over the terminal area resolves through `workspace_mouse_with`'s window-row shift: the
/// shell's second row, third column selects that screen cell (a shift off by one selects another
/// row).
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_a_press_over_the_area_selects_the_right_screen_cell() {
    let (_d, root, state) = dirs();
    let mut app = terminal_area(&root, &state).await;
    let frame = app.workspace_frame(40, 12);
    let tf = app.terminal_frame(40, 12);
    let terminal_y = 12 - app.terminal_rows(12);
    let g = &tf.groups[0];
    let (x, y) = (
        i32::from(g.editor.x + 2),
        i32::from(terminal_y) + i32::from(g.editor.y + 1),
    );
    app.workspace_mouse_with(
        &frame,
        &GroupLayouts::default(),
        None,
        Some(&tf),
        terminal_y,
        x,
        y,
        MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 0),
    );
    let sel = app
        .terminals
        .active_group()
        .active_shell()
        .unwrap()
        .run
        .selection()
        .expect("the press seeded a selection");
    assert_eq!(sel.anchor, (1, 2), "the shell's second row, third column");
    assert_eq!(sel.anchor, sel.head, "a press without a drag selects an empty range");
}

/// `fit_terminal` resizes the terminal area's shell (the same run path as an editor-group shell).
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_fit_terminal_resizes_the_areas_shell() {
    let (_d, root, state) = dirs();
    let mut app = terminal_area(&root, &state).await;
    let id = app.terminals.active_group().active_shell().unwrap().run.id;
    app.fit_terminal(id, 7, 33);
    let size = crate::tasks::select::size(
        app.terminals
            .active_group()
            .active_shell()
            .unwrap()
            .run
            .screen()
            .screen(),
    );
    assert_eq!(size, (7, 33));
}

/// A shell dragged (from an editor group) while the area is hidden finds the strip drop target
/// (`TabDrop::TerminalStrip`) over where the area would show.
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_a_shell_drag_finds_the_hidden_areas_strip() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    draw(&mut app, 40, 20);
    assert!(!app.ui.terminal_visible);
    let f = app.workspace_frame(40, 20);
    let tab = f.groups[0].tab_bar.hit.tabs[0];
    let (tx, ty) = (tab.x0 + 1, f.groups[0].bar.y);
    app.workspace_mouse(
        &f,
        &GroupLayouts::default(),
        None,
        i32::from(tx),
        i32::from(ty),
        MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 0),
    );
    assert!(app.dragging_tab(), "the press on the tab arms the drag");
    // The hidden area's strip (its own cells), below the editor's 20 rows in a 24-row column.
    let strip = app.terminal_strip(40, 24).expect("the hidden area's strip");
    let tf = TerminalFrame {
        strip: Some(strip.into()),
        size: (40, strip.height),
        ..TerminalFrame::default()
    };
    let point = app.workspace_drag_point(
        &f,
        &GroupLayouts::default(),
        None,
        Some(&tf),
        f.size.1,
        5,
        i32::from(f.size.1),
    );
    assert_eq!(point, DragPoint::Tab(Some(TabDrop::TerminalStrip)));
}

// ---- gui-j4: the done-when gaps ----

/// A shell in an editor group and one in the terminal area at once: both draw (`group_shell` for
/// the editor group, `terminal_frame` for the area) and both fit through `fit_terminal`.
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_a_shell_in_both_areas_draws_and_fits() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    app.test_execute(Command::NewShell);
    draw(&mut app, 40, 12);
    let both = |a: &App| {
        a.group()
            .active_shell()
            .is_some_and(|s| s.run.screen().screen().contents().contains(jterm::testing::FAKE_PROMPT))
            && a.terminals
                .active_group()
                .active_shell()
                .is_some_and(|s| s.run.screen().screen().contents().contains(jterm::testing::FAKE_PROMPT))
    };
    assert!(app.settle(both).await, "both shells reached their prompts");
    // The editor group's shell draws through `group_shell`.
    let eg = app.groups.active;
    let layout = app.group_shell(eg, 40, 8).expect("the editor group's shell");
    let term = layout.shell_rows().expect("the editor group's shell");
    assert_eq!(term.rows.len(), 8, "one row of runs per editor row");
    // The area's shell draws through `terminal_frame`.
    let tf = app.terminal_frame(40, 12);
    assert!(tf.groups[0].shell.is_some(), "the area's shell grid");
    // Both fit through `fit_terminal` (the one run path, in either area).
    let ed_id = app.group().active_shell().unwrap().run.id;
    let ta_id = app.terminals.active_group().active_shell().unwrap().run.id;
    app.fit_terminal(ed_id, 8, 40);
    app.fit_terminal(ta_id, 7, 33);
    assert_eq!(
        crate::tasks::select::size(app.group().active_shell().unwrap().run.screen().screen()),
        (8, 40)
    );
    assert_eq!(
        crate::tasks::select::size(
            app.terminals
                .active_group()
                .active_shell()
                .unwrap()
                .run
                .screen()
                .screen()
        ),
        (7, 33)
    );
}

/// The panel's rows model and the editor is the rows above them, while the active editor group
/// shows a diff tab.
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_the_panel_models_below_a_diff_tab() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.open_diff(root.join("f.txt"), Pair::UNSTAGED);
    assert!(app.group().active_diff().is_some(), "the diff tab opened");
    app.ui.panel_visible = true;
    assert_panel_below_editor(&mut app, 16);
}

/// The panel's rows model and the editor is the rows above them, while the active editor group
/// shows a hex tab.
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_the_panel_models_below_a_hex_tab() {
    let (_dir, _root, mut app) = hex_tests::hex_app().await;
    hex_tests::quick_open(&mut app, "bin.dat").await;
    assert!(app.active_hex().is_some(), "the hex tab opened");
    app.ui.panel_visible = true;
    assert_panel_below_editor(&mut app, 16);
}

/// With the panel shown over the active tab, its rows model (the PROBLEMS strip) and the editor
/// keeps only the rows above the panel in a `rows`-tall column.
fn assert_panel_below_editor(app: &mut App, rows: u16) {
    let (terminal, panel) = app.column_heights(rows);
    assert_eq!(terminal, 0, "no terminal area");
    assert!(panel > 0, "the panel has rows");
    let view = app.panel_view(Rect::new(0, 0, 40, panel)).expect("the panel models");
    assert!(view.rows.len() >= 2, "the border row and the tab strip");
    let strip: String = view.rows[1].iter().map(|r| r.text.as_str()).collect();
    assert!(strip.contains("PROBLEMS"), "{strip:?}");
    let f = app.workspace_frame(40, rows - panel);
    assert_eq!(
        f.groups[0].editor.y + f.groups[0].editor.height,
        rows - panel,
        "the editor ends where the panel begins"
    );
}

/// The panel border drag sets `panel_height` and the terminal border drag sets `terminal_height`;
/// `column_heights` then re-fits the column (the terminal area off the bottom first, then the
/// panel, the editor keeping its minimum).
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_the_border_drags_refit_the_column() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    // The panel's border drag: its top row follows the pointer, to the window's bottom.
    app.ui.panel_visible = true;
    app.drag_start(Drag::PanelBorder);
    app.drag_move(
        &MouseTarget::Nothing,
        DragPoint::PanelBorder {
            row: 5,
            terminal_top: Some(16),
        },
        MouseAction::new(MouseEventKind::Drag(MouseButton::Left).into(), 0),
    );
    assert_eq!(app.ui.panel_height, 11, "the rows below the pointer");
    // The terminal border drag: its top row follows the pointer, to the window's bottom.
    app.drag_start(Drag::TerminalBorder);
    app.drag_move(
        &MouseTarget::Nothing,
        DragPoint::TerminalBorder { row: 6, bottom: 16 },
        MouseAction::new(MouseEventKind::Drag(MouseButton::Left).into(), 0),
    );
    assert_eq!(app.ui.terminal_height, 10, "the rows below the pointer");
    app.ui.terminal_visible = true;
    assert_eq!(
        app.column_heights(16),
        (10, 1),
        "the terminal area is carved off first, then the panel"
    );
    // The frames reflect the new heights: the editor is the rows above both, the area its rows.
    let (terminal, panel) = app.column_heights(16);
    let editor = app.workspace_frame(40, 16 - terminal - panel);
    assert_eq!(
        editor.groups[0].editor.y + editor.groups[0].editor.height,
        16 - terminal - panel,
        "the editor fills only the rows above the panel"
    );
    let area = app.terminal_frame(40, terminal);
    assert_eq!(area.size, (40, terminal), "the terminal frame is the area's rows");
}

/// A key typed with `Focus::Terminal` reaches the terminal area's shell (mirrors gui-j1's keys
/// test, for the area).
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_keys_reach_a_shell_in_the_terminal_area() {
    let (_d, root, state) = dirs();
    let mut app = terminal_area(&root, &state).await;
    assert_eq!(app.ui.focus, Focus::Terminal);
    app.press(KeyCode::Char('x'), KeyModifiers::NONE);
    assert!(
        app.settle(|a| area_shell_text(a).contains("x")).await,
        "the shell echoed the key:\n{}",
        area_shell_text(&app)
    );
}

/// `terminal_strip_shade(cols, rows)` (the GUI's shade model) returns the hidden area's strip only
/// while a shell drag's target is `TabDrop::TerminalStrip`: no drag, or a drag not yet over the
/// strip, shades nothing.
#[tokio::test(flavor = "multi_thread")]
async fn gui_j_the_strip_shades_only_while_a_shell_drag_targets_it() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    draw(&mut app, 40, 20);
    assert!(!app.ui.terminal_visible);
    let strip = app.terminal_strip(40, 24).expect("the hidden area's strip");
    assert_eq!(app.terminal_strip_shade(40, 24), None, "no shade before a drag");
    // Arm a shell drag on the tab: the drag is a `Drag::Tab` not yet targeting the strip.
    let f = app.workspace_frame(40, 20);
    let tab = f.groups[0].tab_bar.hit.tabs[0];
    let (tx, ty) = (tab.x0 + 1, f.groups[0].bar.y);
    app.workspace_mouse(
        &f,
        &GroupLayouts::default(),
        None,
        i32::from(tx),
        i32::from(ty),
        MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 0),
    );
    assert!(app.dragging_tab(), "the press on the tab arms the drag");
    assert_eq!(
        app.terminal_strip_shade(40, 24),
        None,
        "a drag not yet over the strip shades nothing"
    );
    // The drag moves over the strip: the target becomes the strip, and the shade shows it.
    app.drag_move(
        &MouseTarget::Nothing,
        DragPoint::Tab(Some(TabDrop::TerminalStrip)),
        MouseAction::new(MouseEventKind::Drag(MouseButton::Left).into(), 0),
    );
    assert_eq!(app.terminal_strip_shade(40, 24), Some(strip), "the strip shades");
}
