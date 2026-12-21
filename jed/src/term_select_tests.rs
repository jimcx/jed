//! Mouse selection in a terminal (`term_select`): over a shell and a task tab whose program
//! hasn't asked for the mouse, a left drag highlights the cells it covers and Cmd+C (Linux:
//! Ctrl+Shift+C; its Ctrl+C stays the program's SIGINT) copies exactly that text (trailing spaces trimmed, soft-wrapped rows joined), also when the view is
//! scrolled back (`term_select_scrollback`: the selection moves with its text through any scroll
//! and copies in full, in view or not); a click clears it; new output keeps it on its text
//! (`term_select_keep_*`: scrolled up with it, clamped / dropped at the scrollback cap, cleared
//! when output rewrites its rows, the anchor followed mid-drag) while a resize and Clear clear it;
//! a program that asked for the mouse still gets every event and nothing is selected, scrolled
//! back too. A focused terminal is what is copied whatever tab the editor above shows
//! (`term_select_copy_over_editor_tabs`). The copy's normalisation and windowing are `tasks::select`'s unit tests.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use ratatui::style::Color;
use vt100::MouseProtocolMode;

use crate::app::{App, Focus};
use crate::clipboard::Copied;
use crate::command::{Command, ShellCommand, TaskCommand};
use crate::config::keymap::{Context, Keymap, Platform};
use crate::layout;
use crate::shell_tests::{COUNT_TO_200, dirs, draw, screen_text, scrollback, shell_app};
use crate::tasks::RunId;

/// Presses the copy key of the focused terminal (a shell tab or the task panel): where the
/// context binds one (Ctrl+Shift+C on Linux) that key, else the editor's copy key, which a
/// terminal with a selection takes over (Cmd+C on macOS).
fn press_terminal_copy(app: &mut App) {
    let bound = app
        .keymap
        .context_bindings(app.context())
        .iter()
        .any(|(_, c)| *c == Command::Copy);
    if bound {
        app.press_bound(Command::Copy);
    } else {
        app.press_field_key(Command::Copy);
    }
}

/// The scroll-back-a-line / forward-a-line command of the focused terminal's context.
fn scroll(app: &App, up: bool) -> Command {
    match (app.context() == Context::Task, up) {
        (true, true) => Command::Task(TaskCommand::ScrollUp),
        (true, false) => Command::Task(TaskCommand::ScrollDown),
        (false, true) => Command::Shell(ShellCommand::ScrollUp),
        (false, false) => Command::Shell(ShellCommand::ScrollDown),
    }
}

/// The copy key with nothing selected leaves the clipboard alone.
fn assert_copy_without_selection_keeps_clipboard(app: &mut App) {
    app.clipboard.write(Copied {
        text: "keep".into(),
        whole_line: false,
        pieces: Vec::new(),
    });
    press_terminal_copy(app);
    assert_eq!(app.clipboard.read().unwrap(), "keep", "no selection: nothing to copy");
}

/// The visible row whose text is exactly `line` (trailing blanks trimmed).
fn row_of(text: &str, line: &str) -> u16 {
    text.lines()
        .position(|l| l.trim_end() == line)
        .unwrap_or_else(|| panic!("no {line:?} row in:\n{text}")) as u16
}

/// A left drag from cell `from` to cell `to` of a terminal drawn in `area` (a cell is
/// `(row, col)`, with the run at the live screen: no `top_row` shift).
fn drag(app: &mut App, area: Rect, from: (u16, u16), to: (u16, u16)) {
    let at = |(row, col): (u16, u16)| (area.x + col, area.y + row);
    let (x, y) = at(from);
    app.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
    let (x, y) = at(to);
    app.mouse(MouseEventKind::Drag(MouseButton::Left), x, y);
    app.mouse(MouseEventKind::Up(MouseButton::Left), x, y);
}

/// A click (press and release on one cell).
fn click(app: &mut App, x: u16, y: u16) {
    app.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
    app.mouse(MouseEventKind::Up(MouseButton::Left), x, y);
}

/// The drawn background of the cell at `x`, `y`.
fn bg(term: &Terminal<TestBackend>, x: u16, y: u16) -> Color {
    term.backend().buffer()[(x, y)].bg
}

/// `command` (else nothing), then the shell's `printf` turning the mouse on in `modes`
/// (`CSI ? n h`) and `cat`, which echoes every byte the mouse sends at it (ESC as `^[`).
fn echo_mouse(command: Option<&str>, modes: &[u16]) -> Vec<u8> {
    let modes: String = modes.iter().map(|m| format!("\\033[?{m}h")).collect();
    let command = command.map(|c| format!("{c}; ")).unwrap_or_default();
    format!("{command}printf '{modes}'; cat\n").into_bytes()
}

/// The task run's screen text.
fn task_text(app: &App, id: RunId) -> String {
    app.tasks.get(id).unwrap().screen().screen().contents()
}

/// Waits for the active shell's first prompt (its only output before a command runs), so a command
/// written next echoes after it and its own output starts at column 0 rather than interleaving with
/// a prompt that arrives once the shell finishes starting.
async fn shell_prompt(app: &mut App) {
    assert!(
        app.settle(|a| !screen_text(a).trim().is_empty()).await,
        "the shell printed its prompt:\n{}",
        screen_text(app)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_shell_drag_highlights_and_copy() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    shell_prompt(&mut app).await;
    assert!(
        app.group()
            .active_shell()
            .unwrap()
            .run
            .write(b"printf 'alpha   \\nbeta\\n'\n")
    );
    assert!(
        app.settle(|a| screen_text(a).lines().any(|l| l.trim_end() == "beta"))
            .await,
        "the command printed both lines:\n{}",
        screen_text(&app)
    );
    let text = screen_text(&app);
    let (alpha, beta) = (row_of(&text, "alpha"), row_of(&text, "beta"));

    drop(draw(&mut app, 100, 30));
    let area = app.hits.group(app.groups.active).unwrap().editor;
    drag(&mut app, area, (alpha, 0), (beta, 4));
    assert_eq!(
        app.group().active_shell().unwrap().run.selection(),
        Some(crate::tasks::select::Selection {
            anchor: (alpha as isize, 0),
            head: (beta as isize, 4),
        }),
        "the drag selected the cells it covered"
    );

    // The cells are painted in the editor's selection background over the terminal's colours.
    let selected = app.theme.get("editor.selection").bg.unwrap();
    let term = draw(&mut app, 100, 30);
    for (row, col) in [(alpha, 0), (alpha, 6), (beta, 0), (beta, 3)] {
        assert_eq!(
            bg(&term, area.x + col, area.y + row),
            selected,
            "the selected cell ({row}, {col}) is highlighted"
        );
    }
    assert_ne!(
        bg(&term, area.x, area.y + alpha.saturating_sub(1)),
        selected,
        "the row above the selection isn't painted"
    );
    drop(term);

    // The copy key copies exactly the covered text: trailing spaces trimmed per line.
    press_terminal_copy(&mut app);
    assert_eq!(app.clipboard.read().unwrap(), "alpha\nbeta");

    // Linux's Ctrl+C (its editor copy) stays the shell's SIGINT with a selection too: nothing
    // copied, and the shell gets the interrupt and draws a fresh prompt.
    let new_prompt = |a: &App| {
        let text = screen_text(a);
        text.contains("^C") && text.lines().last().is_some_and(|l| l.trim_end() == "$")
    };
    app.keymap = Keymap::default_for(Platform::Linux);
    keep_clipboard(&mut app);
    app.press(KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert_eq!(app.clipboard.read().unwrap(), "keep", "Ctrl+C doesn't copy a terminal");
    assert!(
        app.settle(new_prompt).await,
        "the shell got Ctrl+C:\n{}",
        screen_text(&app)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_task_drag_highlights_and_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (root, state) = crate::milestone12_tests::dirs(&dir);
    let mut app = crate::milestone12_tests::open_app(
        &root,
        &state,
        Some("[tasks.select]\ncommand = '''printf 'alpha   \\nbeta\\n'; sleep 60'''\n"),
    );
    // A frame first, as the app always has: the run starts at its tab's size.
    drop(draw(&mut app, 100, 30));
    let id = app.run_task("select").unwrap();
    assert!(
        app.settle(|a| task_text(a, id).lines().any(|l| l.trim_end() == "beta"))
            .await,
        "the task printed both lines:\n{}",
        task_text(&app, id)
    );
    let text = task_text(&app, id);
    let (alpha, beta) = (row_of(&text, "alpha"), row_of(&text, "beta"));

    drop(draw(&mut app, 100, 30));
    let area = layout::task_area(app.hits.regions.panel.unwrap());
    app.ui.focus = Focus::Editor;
    drag(&mut app, area, (alpha, 0), (beta, 4));
    assert_eq!(
        app.tasks.get(id).unwrap().selection(),
        Some(crate::tasks::select::Selection {
            anchor: (alpha as isize, 0),
            head: (beta as isize, 4),
        }),
        "the drag selected the cells it covered"
    );
    assert_eq!(app.ui.focus, Focus::Panel, "the press focused the task tab");

    let selected = app.theme.get("editor.selection").bg.unwrap();
    let term = draw(&mut app, 100, 30);
    for (row, col) in [(alpha, 0), (beta, 0), (beta, 3)] {
        assert_eq!(
            bg(&term, area.x + col, area.y + row),
            selected,
            "the selected cell ({row}, {col}) is highlighted"
        );
    }
    drop(term);

    // No shell tab has the editor's keys: the shown task is the terminal copied.
    press_terminal_copy(&mut app);
    assert_eq!(app.clipboard.read().unwrap(), "alpha\nbeta");
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_ended_task_drag_uses_the_drawn_rows() {
    let dir = tempfile::tempdir().unwrap();
    let (root, state) = crate::milestone12_tests::dirs(&dir);
    let mut app = crate::milestone12_tests::open_app(
        &root,
        &state,
        Some(
            "[tasks.ended]\ncommand = '''printf 'one\\ntwo\\nthree\\nfour\\nfive\\nsix\\nseven\\neight\\nnine\\nten\\n''''\n",
        ),
    );
    drop(draw(&mut app, 100, 30));
    let id = app.run_task("ended").unwrap();
    assert!(
        crate::milestone12_tests::settle_ended(&mut app, id).await,
        "the task ended and its note was written:\n{}",
        task_text(&app, id)
    );

    // A panel shorter than the ended run's screen: it is drawn from `select::top_row` down, and a
    // drag's cells must be the screen rows it shows, not the rows from 0.
    app.ui.panel_height = layout::MIN_PANEL_HEIGHT;
    drop(draw(&mut app, 100, 30));
    let area = layout::task_area(app.hits.regions.panel.unwrap());
    let (top, width) = {
        let run = app.tasks.get(id).unwrap();
        let screen = run.screen();
        (
            crate::tasks::select::top_row(screen.screen(), area.height),
            screen.screen().size().1.get(),
        )
    };
    assert!(top > 0, "the ended screen is taller than its area");
    let screen_row = |row: u16| -> String {
        let run = app.tasks.get(id).unwrap();
        let screen = run.screen();
        (0..width)
            .map(|col| {
                screen
                    .screen()
                    .cell(row, col)
                    .map_or(String::from(" "), |cell| cell.contents().to_string())
            })
            .collect::<String>()
            .trim_end()
            .to_string()
    };

    let expected = format!(
        "{}\n{}",
        screen_row(top),
        screen_row(top + 1).chars().take(4).collect::<String>().trim_end()
    );

    drag(&mut app, area, (0, 0), (1, 4));
    assert_eq!(
        app.tasks.get(id).unwrap().selection().map(|s| s.anchor),
        Some((top as isize, 0)),
        "the first drawn row is screen row `top`"
    );

    // The highlight is painted at the top of the drawn area, not shifted down by `top`.
    let selected = app.theme.get("editor.selection").bg.unwrap();
    let term = draw(&mut app, 100, 30);
    assert_eq!(
        bg(&term, area.x, area.y),
        selected,
        "the first drawn row (screen row `top`) is highlighted at the top of the area"
    );
    drop(term);

    press_terminal_copy(&mut app);
    assert_eq!(app.clipboard.read().unwrap(), expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_click_clears_and_copy_leaves_the_clipboard_alone() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    shell_prompt(&mut app).await;
    assert!(
        app.group()
            .active_shell()
            .unwrap()
            .run
            .write(b"printf 'alpha   \\nbeta\\n'\n")
    );
    assert!(
        app.settle(|a| screen_text(a).lines().any(|l| l.trim_end() == "beta"))
            .await,
        "the command printed both lines:\n{}",
        screen_text(&app)
    );
    let text = screen_text(&app);
    let (alpha, beta) = (row_of(&text, "alpha"), row_of(&text, "beta"));
    drop(draw(&mut app, 100, 30));
    let area = app.hits.group(app.groups.active).unwrap().editor;
    drag(&mut app, area, (alpha, 0), (beta, 4));
    press_terminal_copy(&mut app);
    assert_eq!(app.clipboard.read().unwrap(), "alpha\nbeta");

    // A click without a drag clears the selection: nothing is highlighted and Cmd/Ctrl+C finds
    // nothing to copy, so the clipboard stays as it was.
    click(&mut app, area.x + 1, area.y + alpha);
    assert_eq!(
        app.group().active_shell().unwrap().run.selection(),
        None,
        "a click leaves no selection"
    );
    let term = draw(&mut app, 100, 30);
    assert_ne!(
        bg(&term, area.x, area.y + alpha),
        app.theme.get("editor.selection").bg.unwrap(),
        "the highlight is gone"
    );
    drop(term);
    assert_copy_without_selection_keeps_clipboard(&mut app);
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_mouse_reporting_keeps_every_event() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    assert!(
        app.group()
            .active_shell()
            .unwrap()
            .run
            .write(&echo_mouse(Some(COUNT_TO_200), &[1000, 1002, 1006]))
    );
    assert!(
        app.settle(|a| {
            let run = &a.group().active_shell().unwrap().run;
            run.screen().screen().mouse_protocol_mode() == MouseProtocolMode::ButtonMotion
        })
        .await,
        "FLAKE(term_select_mouse_reporting): the program asked for the mouse:\n{}",
        screen_text(&app)
    );
    let text = screen_text(&app);
    let one_ninety_nine = row_of(&text, "199");

    drop(draw(&mut app, 100, 30));
    let area = app.hits.group(app.groups.active).unwrap().editor;
    drag(&mut app, area, (one_ninety_nine, 0), (one_ninety_nine, 3));
    assert_eq!(
        app.group().active_shell().unwrap().run.selection(),
        None,
        "a program that reports the mouse selects nothing"
    );
    assert!(
        app.settle(|a| {
            let text = screen_text(a);
            text.contains("^[[<0;1;") && text.contains("^[[<32;4;")
        })
        .await,
        "FLAKE(term_select_mouse_reporting): the program got the press and the drag:\n{}",
        screen_text(&app)
    );
    let term = draw(&mut app, 100, 30);
    let selected = app.theme.get("editor.selection").bg.unwrap();
    for (row, col) in [(one_ninety_nine, 0), (one_ninety_nine, 2)] {
        assert_ne!(
            bg(&term, area.x + col, area.y + row),
            selected,
            "nothing is highlighted while the program reports the mouse"
        );
    }
    drop(term);

    // A double-click on a path character is the program's too: both presses reach it and
    // nothing is selected.
    let (x, y) = (area.x + 1, area.y + one_ninety_nine);
    click(&mut app, x, y);
    click(&mut app, x, y);
    assert_eq!(
        app.group().active_shell().unwrap().run.selection(),
        None,
        "a double-click over a program that reports the mouse selects nothing"
    );
    let press = format!("^[[<0;2;{}M", one_ninety_nine + 1);
    assert!(
        app.settle(|a| screen_text(a).matches(&press).count() >= 2).await,
        "the program got both presses of the double-click ({press}):\n{}",
        screen_text(&app)
    );
    // A drag from a double-click's press is the program's too: no word-wise selection.
    let (x, y) = (area.x + 2, area.y + one_ninety_nine);
    click(&mut app, x, y);
    app.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
    app.mouse(MouseEventKind::Drag(MouseButton::Left), area.x + 6, y);
    app.mouse(MouseEventKind::Up(MouseButton::Left), area.x + 6, y);
    assert_eq!(
        app.group().active_shell().unwrap().run.selection(),
        None,
        "a double-click drag over a program that reports the mouse selects nothing"
    );
    // Its release too, the last event sent: the tty echoes each report as it arrives, and a
    // late echo that wraps the line would scroll the screen while the view below is scrolled
    // back (which then follows it up a line).
    let motion = format!("^[[<32;7;{}M", one_ninety_nine + 1);
    let release = format!("^[[<0;7;{}m", one_ninety_nine + 1);
    assert!(
        app.settle(|a| {
            let text = screen_text(a);
            text.contains(&motion) && text.contains(&release)
        })
        .await,
        "the program got the double-click's drag ({motion}) and its release ({release}):\n{}",
        screen_text(&app)
    );

    // Scrolled back (the scroll keys still scroll; the wheel is the program's), a drag still
    // selects nothing and leaves the view where it is.
    {
        let c = scroll(&app, true);
        app.press_bound(c);
    }
    {
        let c = scroll(&app, true);
        app.press_bound(c);
    }
    assert_eq!(
        scrollback(&app),
        2,
        "FLAKE(term_select_mouse_reporting): Ctrl+Shift+Up scrolled back:\n{}",
        screen_text(&app)
    );
    drag(&mut app, area, (2, 0), (3, 3));
    assert_eq!(
        app.group().active_shell().unwrap().run.selection(),
        None,
        "scrolled back, a program that reports the mouse still selects nothing"
    );
    assert_eq!(
        scrollback(&app),
        2,
        "FLAKE(term_select_mouse_reporting): the drag left the view scrolled back:\n{}",
        screen_text(&app)
    );
    click(&mut app, area.x + 1, area.y + 2);
    click(&mut app, area.x + 1, area.y + 2);
    assert_eq!(
        app.group().active_shell().unwrap().run.selection(),
        None,
        "scrolled back, a double-click over a program that reports the mouse selects nothing"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_output_keeps_and_the_wheel_moves_the_selection() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    assert!(
        app.group()
            .active_shell()
            .unwrap()
            .run
            .write(format!("{COUNT_TO_200}\n").as_bytes())
    );
    assert!(
        app.settle(|a| screen_text(a).lines().any(|l| l.trim_end() == "199"))
            .await,
        "the command's output arrived:\n{}",
        screen_text(&app)
    );
    drop(draw(&mut app, 100, 30));
    let area = app.hits.group(app.groups.active).unwrap().editor;
    // After the draw: it resizes the screen, which moves the rows.
    let text = app.group().active_shell().unwrap().run.screen().screen().contents();
    let one_ninety_nine = row_of(&text, "199");
    drag(&mut app, area, (one_ninety_nine, 0), (one_ninety_nine, 3));
    assert!(
        app.group().active_shell().unwrap().run.selection().is_some(),
        "the drag selected the row"
    );

    // New output scrolls the rows: the selection follows its text up into the scrollback.
    let before = app.group().active_shell().unwrap().run.selection().unwrap();
    assert!(app.group().active_shell().unwrap().run.write(b"printf 'after\\n'\n"));
    assert!(
        app.settle(|a| screen_text(a).lines().any(|l| l.trim_end() == "after"))
            .await,
        "the second command's output arrived:\n{}",
        screen_text(&app)
    );
    let run = &app.group().active_shell().unwrap().run;
    let selection = run.selection().expect("new output kept the selection");
    assert!(selection.anchor.0 < before.anchor.0, "it moved up with its text");
    assert_eq!(run.copy_selection().as_deref(), Some("199"));

    // A wheel scroll does not: the selection moves with its text.
    let text = screen_text(&app);
    let after = row_of(&text, "after");
    let term = draw(&mut app, 100, 30);
    let area = app.hits.group(app.groups.active).unwrap().editor;
    drop(term);
    drag(&mut app, area, (after, 0), (after, 5));
    let selected = app.group().active_shell().unwrap().run.selection();
    assert!(
        selected.is_some(),
        "the second drag selected the row (it stays until an event pumps)"
    );
    app.mouse(MouseEventKind::ScrollUp, area.x, area.y + after);
    assert_eq!(scrollback(&app), 3, "the wheel scrolled the scrollback");
    assert_eq!(
        app.group().active_shell().unwrap().run.selection(),
        selected,
        "the wheel kept the selection on its text"
    );
}

fn run_of(app: &App, id: Option<RunId>) -> &crate::tasks::Run {
    match id {
        Some(id) => app.tasks.get(id).unwrap(),
        None => &app.group().active_shell().unwrap().run,
    }
}

fn visible_lines(app: &App, id: Option<RunId>) -> Vec<String> {
    let contents = run_of(app, id).screen().screen().contents();
    contents.lines().map(String::from).collect()
}

/// Scrolled back over `COUNT_TO_200`-style numbered output: a drag over two older rows
/// highlights and copies them, the highlight follows the text through the wheel, and the copy
/// stays whole once it is out of view and back on the live screen.
fn scrolled_back_scenario(app: &mut App, id: Option<RunId>, area: Rect) {
    let (x, y) = (area.x + 1, area.y + 1);
    for _ in 0..4 {
        app.mouse(MouseEventKind::ScrollUp, x, y);
    }
    drop(draw(app, 100, 30));
    let back = run_of(app, id).screen().screen().scrollback();
    assert_eq!(back, 12, "the wheel scrolled back");
    let lines = visible_lines(app, id);
    let (l2, l3) = (lines[2].trim_end().to_string(), lines[3].trim_end().to_string());
    assert!(
        l2.parse::<u32>().is_ok() && l3.parse::<u32>().is_ok(),
        "numbered rows: {lines:?}"
    );
    let expected = format!("{l2}\n{}", &l3[..1]);

    drag(app, area, (2, 0), (3, 1));
    let selection = run_of(app, id).selection().unwrap();
    assert_eq!(
        selection.anchor,
        (2 - back as isize, 0),
        "the cells are scroll-independent"
    );
    let selected = app.theme.get("editor.selection").bg.unwrap();
    let term = draw(app, 100, 30);
    assert_eq!(bg(&term, area.x, area.y + 2), selected, "the older row is highlighted");
    assert_eq!(bg(&term, area.x, area.y + 3), selected);
    assert_ne!(bg(&term, area.x, area.y + 4), selected);
    drop(term);
    press_terminal_copy(app);
    assert_eq!(
        app.clipboard.read().unwrap(),
        expected,
        "copies exactly the older lines"
    );

    // One wheel notch (3 rows) up: the highlight is 3 rows lower, the selection unchanged.
    app.mouse(MouseEventKind::ScrollUp, x, y);
    assert_eq!(
        run_of(app, id).selection(),
        Some(selection),
        "the wheel kept the selection"
    );
    let term = draw(app, 100, 30);
    assert_eq!(
        bg(&term, area.x, area.y + 5),
        selected,
        "the highlight moved with its text"
    );
    assert_ne!(bg(&term, area.x, area.y + 2), selected);
    drop(term);

    // Back to the live screen: far out of view, the copy is the same whole text.
    for _ in 0..8 {
        app.mouse(MouseEventKind::ScrollDown, x, y);
    }
    assert_eq!(run_of(app, id).screen().screen().scrollback(), 0);
    assert_eq!(run_of(app, id).selection(), Some(selection));
    drop(draw(app, 100, 30));
    press_terminal_copy(app);
    assert_eq!(
        app.clipboard.read().unwrap(),
        expected,
        "copies the selection scrolled out of view"
    );
    assert_eq!(
        run_of(app, id).screen().screen().scrollback(),
        0,
        "the copy restores the scroll"
    );

    // A click scrolled back clears it and copies nothing.
    app.mouse(MouseEventKind::ScrollUp, x, y);
    click(app, x, y);
    assert_eq!(run_of(app, id).selection(), None);
    assert_copy_without_selection_keeps_clipboard(app);

    // The wheel mid-drag: the anchor stays on its text, the head is where the pointer is in
    // the view scrolled further back, and the copy runs between them.
    let before = run_of(app, id).screen().screen().scrollback();
    let at = |(row, col): (u16, u16)| (area.x + col, area.y + row);
    let (px, py) = at((2, 0));
    app.mouse(MouseEventKind::Down(MouseButton::Left), px, py);
    app.mouse(MouseEventKind::ScrollUp, px, py);
    let now = run_of(app, id).screen().screen().scrollback();
    assert_eq!(now, before + 3, "the wheel scrolled mid-drag");
    let (hx, hy) = at((3, 1));
    app.mouse(MouseEventKind::Drag(MouseButton::Left), hx, hy);
    app.mouse(MouseEventKind::Up(MouseButton::Left), hx, hy);
    let selection = run_of(app, id).selection().unwrap();
    assert_eq!(
        selection.anchor,
        (2 - before as isize, 0),
        "the anchor stayed on its text"
    );
    assert_eq!(selection.head, (3 - now as isize, 1));
    // In the current view the anchor's line is row 5: rows 3 (from column 1) to 5 (none of it).
    let lines = visible_lines(app, id);
    let expected = format!("{}\n{}\n", &lines[3].trim_end()[1..], lines[4].trim_end());
    press_terminal_copy(app);
    assert_eq!(
        app.clipboard.read().unwrap(),
        expected,
        "copies across the mid-drag scroll"
    );

    // The scroll keys (Ctrl+Shift+Up / Down, the tab having the keys after the drag) scroll the
    // scrollback too, and leave the selection on its text.
    {
        let c = scroll(app, true);
        app.press_bound(c);
    }
    assert_eq!(
        run_of(app, id).screen().screen().scrollback(),
        now + 1,
        "Ctrl+Shift+Up scrolled the scrollback"
    );
    {
        let c = scroll(app, false);
        app.press_bound(c);
    }
    {
        let c = scroll(app, false);
        app.press_bound(c);
    }
    assert_eq!(
        run_of(app, id).screen().screen().scrollback(),
        now - 1,
        "Ctrl+Shift+Down"
    );
    assert_eq!(run_of(app, id).selection(), Some(selection));
    let term = draw(app, 100, 30);
    let selected = app.theme.get("editor.selection").bg.unwrap();
    // One row further down than before the keys: rows 2 (from column 1) to 4 (none of it).
    assert_ne!(bg(&term, area.x, area.y + 2), selected, "column 0 of the head's row");
    assert_eq!(
        bg(&term, area.x + 1, area.y + 2),
        selected,
        "the head's row from column 1"
    );
    assert_eq!(bg(&term, area.x, area.y + 3), selected);
    assert_ne!(
        bg(&term, area.x, area.y + 4),
        selected,
        "the anchor's column is excluded"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_scrollback_shell() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    drop(draw(&mut app, 100, 30));
    shell_prompt(&mut app).await;
    assert!(
        app.group()
            .active_shell()
            .unwrap()
            .run
            .write(format!("{COUNT_TO_200}\n").as_bytes())
    );
    assert!(
        app.settle(|a| screen_text(a).lines().any(|l| l.trim_end() == "199"))
            .await,
        "output arrived:\n{}",
        screen_text(&app)
    );
    drop(draw(&mut app, 100, 30));
    let area = app.hits.group(app.groups.active).unwrap().editor;
    scrolled_back_scenario(&mut app, None, area);
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_scrollback_task() {
    let dir = tempfile::tempdir().unwrap();
    let (root, state) = crate::milestone12_tests::dirs(&dir);
    let mut app = crate::milestone12_tests::open_app(
        &root,
        &state,
        Some(&format!("[tasks.count]\ncommand = '''{COUNT_TO_200}; sleep 60'''\n")),
    );
    drop(draw(&mut app, 100, 30));
    let id = app.run_task("count").unwrap();
    assert!(
        app.settle(|a| task_text(a, id).lines().any(|l| l.trim_end() == "199"))
            .await,
        "output arrived:\n{}",
        task_text(&app, id)
    );
    drop(draw(&mut app, 100, 30));
    let area = layout::task_area(app.hits.regions.panel.unwrap());
    scrolled_back_scenario(&mut app, Some(id), area);
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_copy_elsewhere_is_unaffected_by_a_lingering_selection() {
    let dir = tempfile::tempdir().unwrap();
    let (root, state) = crate::milestone12_tests::dirs(&dir);
    let mut app = crate::milestone12_tests::open_app(
        &root,
        &state,
        Some("[tasks.select]\ncommand = '''printf 'alpha   \\nbeta\\n'; sleep 60'''\n"),
    );
    // An editor with its own text, so its copy must not copy the task's selection.
    app.test_open(crate::buffer::Buffer::new_file(&root.join("a.txt")));
    app.type_text("hello");
    drop(draw(&mut app, 100, 30));
    let id = app.run_task("select").unwrap();
    assert!(
        app.settle(|a| task_text(a, id).lines().any(|l| l.trim_end() == "beta"))
            .await,
        "the task printed both lines:\n{}",
        task_text(&app, id)
    );
    let text = task_text(&app, id);
    let (alpha, beta) = (row_of(&text, "alpha"), row_of(&text, "beta"));

    // A drag over the task selects its cells; the selection lingers once the editor takes focus.
    drop(draw(&mut app, 100, 30));
    let area = layout::task_area(app.hits.regions.panel.unwrap());
    drag(&mut app, area, (alpha, 0), (beta, 4));
    assert!(
        app.tasks.get(id).unwrap().selection().is_some(),
        "the drag selected the task"
    );

    // Back in the editor, its own copy wins: the task's selection must not hijack it.
    app.ui.focus = Focus::Editor;
    app.test_execute(Command::SelectAll);
    app.test_execute(Command::Copy);
    assert_eq!(
        app.clipboard.read().unwrap(),
        "hello",
        "copy elsewhere is unaffected by a lingering terminal selection"
    );
}

/// Puts "keep" on the clipboard, to see whether a copy replaced it.
fn keep_clipboard(app: &mut App) {
    app.clipboard.write(Copied {
        text: "keep".into(),
        whole_line: false,
        pieces: Vec::new(),
    });
}

/// Double-clicks `(x, y)` (two quick clicks on one cell).
fn double_click(app: &mut App, x: u16, y: u16) {
    click(app, x, y);
    click(app, x, y);
}

type Sel = Option<crate::tasks::select::Selection>;

/// Checks double-clicks over `row`, which reads `~/src/jed-0.1 ok`: the run `~/src/jed-0.1`
/// (cols 0..13) is selected, highlighted and copied; a blank selects nothing; a third click and a
/// single click clear; a drag from a double-click's press extends word-wise (to the end or start
/// of the run under the pointer, the cell itself off a run); a single-click drag still selects
/// exactly to the pointer. No sleeps: a click on another cell restarts the count (`ClickTracker`), so
/// each double-click starts on a cell other than the last click's.
fn double_click_checks(app: &mut App, area: Rect, row: u16, selection: impl Fn(&App) -> Sel) {
    let at = |col: u16| (area.x + col, area.y + row);
    let path = Some(crate::tasks::select::Selection {
        anchor: (row as isize, 0),
        head: (row as isize, 13),
    });
    let (x, y) = at(5);
    double_click(app, x, y);
    assert_eq!(selection(app), path, "a double-click selects the path run");
    let selected = app.theme.get("editor.selection").bg.unwrap();
    let term = draw(app, 100, 30);
    for col in [0, 12] {
        assert_eq!(bg(&term, at(col).0, at(col).1), selected, "col {col} highlighted");
    }
    assert_ne!(bg(&term, at(13).0, at(13).1), selected, "nor the blank");
    drop(term);
    // Every platform's copy key copies it, whichever this host is: Cmd+C on macOS, Ctrl+Shift+C
    // (the terminal emulator's copy key, VS Code's terminal copy) on Linux.
    for platform in [Platform::MacOs, Platform::Linux] {
        app.keymap = Keymap::default_for(platform);
        keep_clipboard(app);
        press_terminal_copy(app);
        assert_eq!(app.clipboard.read().unwrap(), "~/src/jed-0.1", "{platform:?} copies");
    }
    app.keymap = Keymap::default_for(Platform::current());

    // A third click on the cell is a plain click: it clears.
    click(app, x, y);
    assert_eq!(selection(app), None, "a triple click clears");

    // A double-click on a non-path character selects nothing.
    let (x, y) = at(13);
    double_click(app, x, y);
    assert_eq!(selection(app), None, "a blank selects nothing");
    // With nothing selected the copy keys copy nothing (nor the editor's text behind a task).
    for platform in [Platform::MacOs, Platform::Linux] {
        app.keymap = Keymap::default_for(platform);
        keep_clipboard(app);
        press_terminal_copy(app);
        assert_eq!(app.clipboard.read().unwrap(), "keep", "{platform:?}: nothing to copy");
    }
    app.keymap = Keymap::default_for(Platform::current());

    // A single click on a path character clears the double-click's selection.
    let (x, y) = at(5);
    double_click(app, x, y);
    assert_eq!(selection(app), path);
    let (x, y) = at(6);
    click(app, x, y);
    assert_eq!(selection(app), None, "a single click clears");

    // The second press of a double-click seeds the run; a drag from it extends word-wise: the
    // run stays selected, the head rounds to the end (forwards) or start (backwards) of the
    // run under the pointer, or to the cell on a non-path cell.
    let (x, y) = at(9);
    click(app, x, y);
    app.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
    assert_eq!(selection(app), path, "the second press selects the run");
    let (x, y) = at(11);
    app.mouse(MouseEventKind::Drag(MouseButton::Left), x, y);
    assert_eq!(selection(app), path, "a drag inside the run keeps it whole");
    let (x, y) = at(13);
    app.mouse(MouseEventKind::Drag(MouseButton::Left), x, y);
    assert_eq!(
        selection(app).map(|s| (s.anchor, s.head)),
        Some(((row as isize, 0), (row as isize, 13))),
        "a drag onto a non-path cell ends at that cell"
    );
    let (x, y) = at(15);
    app.mouse(MouseEventKind::Drag(MouseButton::Left), x, y);
    app.mouse(MouseEventKind::Up(MouseButton::Left), x, y);
    assert_eq!(
        selection(app).map(|s| (s.anchor, s.head)),
        Some(((row as isize, 0), (row as isize, 16))),
        "a drag into the next run ends at its end"
    );

    // Backwards: from the "ok" run, dragging into the first run reaches that run's start.
    let (x, y) = at(15);
    click(app, x, y);
    app.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
    let (x, y) = at(4);
    app.mouse(MouseEventKind::Drag(MouseButton::Left), x, y);
    app.mouse(MouseEventKind::Up(MouseButton::Left), x, y);
    assert_eq!(
        selection(app).map(|s| (s.anchor, s.head)),
        Some(((row as isize, 16), (row as isize, 0))),
        "a drag back keeps the anchor run and ends at the start of the run under the pointer"
    );

    drag(app, area, (row, 1), (row, 5));
    assert_eq!(
        selection(app).map(|s| (s.anchor.1, s.head.1)),
        Some((1, 5)),
        "a drag still selects"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_double_click_shell() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    shell_prompt(&mut app).await;
    assert!(
        app.group()
            .active_shell()
            .unwrap()
            .run
            .write(b"printf '~/src/jed-0.1 ok\\n'\n")
    );
    assert!(
        app.settle(|a| screen_text(a).lines().any(|l| l.trim_end() == "~/src/jed-0.1 ok"))
            .await,
        "{}",
        screen_text(&app)
    );
    let row = row_of(&screen_text(&app), "~/src/jed-0.1 ok");
    drop(draw(&mut app, 100, 30));
    let area = app.hits.group(app.groups.active).unwrap().editor;
    double_click_checks(&mut app, area, row, |a| {
        a.group().active_shell().unwrap().run.selection()
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_double_click_task() {
    let dir = tempfile::tempdir().unwrap();
    let (root, state) = crate::milestone12_tests::dirs(&dir);
    let mut app = crate::milestone12_tests::open_app(
        &root,
        &state,
        Some("[tasks.select]\ncommand = '''printf '~/src/jed-0.1 ok\\n'; sleep 60'''\n"),
    );
    drop(draw(&mut app, 100, 30));
    let id = app.run_task("select").unwrap();
    assert!(
        app.settle(|a| task_text(a, id).lines().any(|l| l.trim_end() == "~/src/jed-0.1 ok"))
            .await,
        "{}",
        task_text(&app, id)
    );
    let row = row_of(&task_text(&app, id), "~/src/jed-0.1 ok");
    drop(draw(&mut app, 100, 30));
    let area = layout::task_area(app.hits.regions.panel.unwrap());
    app.ui.focus = Focus::Editor;
    double_click_checks(&mut app, area, row, |a| a.tasks.get(id).unwrap().selection());
}

// ---- term_select_keep: new output keeps the selection on its text ----

/// A shell (`None`) or a task tab (`Some`, a fake shell after the count) that printed `COUNT_TO_200`,
/// drawn, with the area its terminal is drawn in.
async fn count_run(scrollback: Option<usize>, task: bool) -> (tempfile::TempDir, App, Option<RunId>, Rect) {
    let (guard, mut app, id) = if task {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = crate::milestone12_tests::dirs(&dir);
        let mut app = crate::milestone12_tests::open_app(
            &root,
            &state,
            Some(&format!(
                "[tasks.count]\ncommand = '''{COUNT_TO_200}; exec '{}''''\n",
                jterm::testing::fake_shell().display()
            )),
        );
        if let Some(n) = scrollback {
            app.settings.scrollback = n;
        }
        drop(draw(&mut app, 100, 30));
        let id = app.run_task("count").unwrap();
        (dir, app, Some(id))
    } else {
        let (dir, root, state) = dirs();
        let mut app = shell_app(&root, &state);
        app.tasks.shell = jterm::testing::fake_shell();
        if let Some(n) = scrollback {
            app.settings.scrollback = n;
        }
        app.new_shell_in_editor();
        assert!(
            app.group()
                .active_shell()
                .unwrap()
                .run
                .write(format!("{COUNT_TO_200}\n").as_bytes())
        );
        (dir, app, None)
    };
    assert!(
        app.settle(|a| text_of(a, id).lines().any(|l| l.trim_end() == "199"))
            .await,
        "output arrived:\n{}",
        text_of(&app, id)
    );
    // Wait for the prompt too: a shell that starts late would otherwise print after the tests have
    // picked rows, scrolling them by more than they expect.
    at_prompt(&mut app, id).await;
    drop(draw(&mut app, 100, 30));
    let area = area_of(&app, id);
    (guard, app, id, area)
}

fn text_of(app: &App, id: Option<RunId>) -> String {
    run_of(app, id).screen().screen().contents()
}

fn area_of(app: &App, id: Option<RunId>) -> Rect {
    match id {
        Some(_) => layout::task_area(app.hits.regions.panel.unwrap()),
        None => app.hits.group(app.groups.active).unwrap().editor,
    }
}

fn selection_of(app: &App, id: Option<RunId>) -> Option<crate::tasks::select::Selection> {
    run_of(app, id).selection()
}

/// Selects the visible "199" row and returns the selection.
fn select_199(app: &mut App, id: Option<RunId>, area: Rect) -> crate::tasks::select::Selection {
    let row = row_of(&text_of(app, id), "199");
    drag(app, area, (row, 0), (row, 3));
    let selection = selection_of(app, id).expect("the drag selected the row");
    assert_eq!(run_of(app, id).copy_selection().as_deref(), Some("199"));
    selection
}

fn send(app: &App, id: Option<RunId>, bytes: &[u8]) {
    assert!(run_of(app, id).write(bytes));
}

/// Waits for the shell's prompt on the last row (the output before it is all in).
async fn at_prompt(app: &mut App, id: Option<RunId>) {
    assert!(
        app.settle(|a| text_of(a, id).lines().last().is_some_and(|l| l.trim_end() == "$"))
            .await,
        "{}",
        text_of(app, id)
    );
}

/// Output that scrolls the screen moves the highlight up with its text; Cmd/Ctrl+C copies exactly
/// it; a prompt redrawn under it (rows unchanged) leaves it.
async fn keep_scrolls(task: bool) {
    let (_d, mut app, id, area) = count_run(None, task).await;
    let before = select_199(&mut app, id, area);
    send(&app, id, b"printf 'a\\nb\\n'\n");
    assert!(
        app.settle(|a| text_of(a, id).lines().any(|l| l.trim_end() == "b"))
            .await,
        "{}",
        text_of(&app, id)
    );
    at_prompt(&mut app, id).await;
    let after = selection_of(&app, id).expect("new output kept the selection");
    assert!(after.anchor.0 < before.anchor.0, "it moved up with its text: {after:?}");
    assert_eq!(after.anchor.0 - before.anchor.0, after.head.0 - before.head.0);
    assert_eq!(run_of(&app, id).copy_selection().as_deref(), Some("199"));
    press_terminal_copy(&mut app);
    assert_eq!(app.clipboard.read().unwrap(), "199", "copies exactly the selected text");
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_keep_output_scrolls_it_shell() {
    keep_scrolls(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_keep_output_scrolls_it_task() {
    keep_scrolls(true).await;
}

/// Output that rewrites the selected rows in place (here an erase of the screen) clears it.
async fn keep_rewrite_clears(task: bool) {
    let (_d, mut app, id, area) = count_run(None, task).await;
    select_199(&mut app, id, area);
    send(&app, id, b"printf '\\033[2J\\033[H'\n");
    assert!(
        app.settle(|a| selection_of(a, id).is_none()).await,
        "overwriting the rows cleared it"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_keep_rewrite_clears_shell() {
    keep_rewrite_clears(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_keep_rewrite_clears_task() {
    keep_rewrite_clears(true).await;
}

/// Output that writes the selected row in place: the same text again (a prompt redraw that leaves
/// the row as it was) keeps the selection, other text clears it.
async fn keep_row_rewrite(task: bool, same: bool) {
    let (_d, mut app, id, area) = count_run(None, task).await;
    // Wait for the prompt first: a shell that starts late would otherwise echo and redraw after
    // the row is picked, scrolling it by more than the one line Enter's echo does below.
    at_prompt(&mut app, id).await;
    select_199(&mut app, id, area);
    let (rows, _) = crate::tasks::select::size(run_of(&app, id).screen().screen());
    // Enter's echo scrolls the screen a line before printf runs: the "199" row is then at the
    // 1-based row its 0-based row was. Back to the (blank) last row afterwards, for "done".
    let row = row_of(&text_of(&app, id), "199");
    let with = if same { "199" } else { "XYZ" };
    send(
        &app,
        id,
        format!("printf '\\033[{row};1H{with}\\033[{rows};1H'; echo done\n").as_bytes(),
    );
    assert!(
        app.settle(|a| text_of(a, id).lines().any(|l| l.trim_end() == "done"))
            .await,
        "{}",
        text_of(&app, id)
    );
    at_prompt(&mut app, id).await;
    if same {
        assert!(selection_of(&app, id).is_some(), "the unchanged row kept it");
        assert_eq!(run_of(&app, id).copy_selection().as_deref(), Some("199"));
    } else {
        assert_eq!(selection_of(&app, id), None, "the rewritten row cleared it");
        let text = text_of(&app, id);
        assert!(
            text.lines().any(|l| l.trim_end() == "XYZ"),
            "the row was rewritten:\n{text}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_keep_row_rewrite_shell() {
    keep_row_rewrite(false, true).await;
    keep_row_rewrite(false, false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_keep_row_rewrite_task() {
    keep_row_rewrite(true, true).await;
    keep_row_rewrite(true, false).await;
}

/// With `scrollback = 50`: a selection in the oldest kept rows is clamped as output pushes it out
/// (the copy keeps the text that is left), and one pushed out entirely is dropped.
async fn keep_scrollback_cap(task: bool) {
    let (_d, mut app, id, area) = count_run(Some(50), task).await;
    // The oldest kept rows: viewed scrolled to the top.
    run_of(&app, id).screen().screen_mut().set_scrollback(usize::MAX);
    drop(draw(&mut app, 100, 30));
    let kept = run_of(&app, id).screen().screen().scrollback_len() as isize;
    drag(&mut app, area, (0, 0), (area.height - 1, 2));
    let before = selection_of(&app, id).unwrap();
    assert_eq!(before.anchor.0, -kept);
    run_of(&app, id).screen().screen_mut().set_scrollback(0);
    // 8 lines scroll past the cap.
    send(&app, id, b"printf 'a\\nb\\nc\\nd\\ne\\nf\\n'\n");
    assert!(
        app.settle(|a| text_of(a, id).lines().any(|l| l.trim_end() == "f"))
            .await
    );
    at_prompt(&mut app, id).await;
    assert_eq!(run_of(&app, id).screen().screen().scrollback_len(), 50);
    let after = selection_of(&app, id).expect("a part is still in the scrollback");
    assert_eq!(after.anchor, (-50, 0), "the start clamps to the oldest row");
    assert!(
        after.head.0 < before.head.0 && after.head.0 >= -50,
        "the end follows its text"
    );
    let text = run_of(&app, id).copy_selection().unwrap();
    assert!(!text.is_empty(), "{text:?}");

    // 200 more lines push all of it out.
    send(&app, id, format!("{COUNT_TO_200}; echo done\n").as_bytes());
    assert!(
        app.settle(|a| text_of(a, id).lines().any(|l| l.trim_end() == "done"))
            .await
    );
    assert_eq!(selection_of(&app, id), None, "wholly gone: dropped");
    assert_eq!(run_of(&app, id).copy_selection(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_keep_scrollback_cap_shell() {
    keep_scrollback_cap(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_keep_scrollback_cap_task() {
    keep_scrollback_cap(true).await;
}

/// Output arriving while the button is held: the anchor stays on its text, the head on its screen
/// cell, and the next drag event continues from the moved anchor.
async fn keep_mid_drag(task: bool) {
    let (_d, mut app, id, area) = count_run(None, task).await;
    let row = row_of(&text_of(&app, id), "199");
    let at = |row: u16, col: u16| (area.x + col, area.y + row);
    let (x, y) = at(row, 0);
    app.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
    let (x, y) = at(row + 1, 2);
    app.mouse(MouseEventKind::Drag(MouseButton::Left), x, y);
    let before = selection_of(&app, id).unwrap();
    send(&app, id, b"printf 'a\\nb\\n'\n");
    assert!(
        app.settle(|a| text_of(a, id).lines().any(|l| l.trim_end() == "b"))
            .await,
        "{}",
        text_of(&app, id)
    );
    let moved = selection_of(&app, id).expect("output kept the held selection");
    assert!(
        moved.anchor.0 < before.anchor.0,
        "the anchor followed its text: {moved:?}"
    );
    assert_eq!(moved.head, before.head, "the head stayed on its screen cell");
    // The pointer moves on: the head is the cell under it, the anchor is still on "199".
    let (x, y) = at(row + 1, 4);
    app.mouse(MouseEventKind::Drag(MouseButton::Left), x, y);
    app.mouse(MouseEventKind::Up(MouseButton::Left), x, y);
    let end = selection_of(&app, id).unwrap();
    assert_eq!(end.anchor, moved.anchor);
    assert_eq!(end.head, (row as isize + 1, 4));
    let text = run_of(&app, id).copy_selection().unwrap();
    assert!(
        text.starts_with("199\n"),
        "the copy starts at the anchor's text: {text:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_keep_mid_drag_shell() {
    keep_mid_drag(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_keep_mid_drag_task() {
    keep_mid_drag(true).await;
}

/// A resize, a click and "Terminal: Clear" still clear a kept selection.
async fn keep_other_clears(task: bool) {
    let (_d, mut app, id, area) = count_run(None, task).await;
    select_199(&mut app, id, area);
    let (rows, cols) = crate::tasks::select::size(run_of(&app, id).screen().screen());
    run_of(&app, id).resize(rows - 1, cols);
    assert_eq!(selection_of(&app, id), None, "a resize clears it");

    drop(draw(&mut app, 100, 30));
    let area = area_of(&app, id);
    select_199(&mut app, id, area);
    click(&mut app, area.x + 5, area.y + 1);
    assert_eq!(selection_of(&app, id), None, "a click clears it");

    select_199(&mut app, id, area);
    match id {
        Some(_) => app.test_execute(Command::Task(crate::command::TaskCommand::Clear)),
        None => app.test_execute(Command::Shell(crate::command::ShellCommand::Clear)),
    }
    assert_eq!(selection_of(&app, id), None, "Clear clears it");
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_keep_resize_click_clear_shell() {
    keep_other_clears(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_keep_resize_click_clear_task() {
    keep_other_clears(true).await;
}

/// A resize mid-drag drops the selection, and the next drag event must not rebuild one from the
/// drag's stale anchor (a column past the narrower screen made copying panic; found by the fuzzer).
async fn resize_mid_drag(task: bool) {
    let (_d, mut app, id, area) = count_run(None, task).await;
    let (rows, cols) = crate::tasks::select::size(run_of(&app, id).screen().screen());
    app.mouse(MouseEventKind::Down(MouseButton::Left), area.x + cols - 1, area.y + 2);
    app.mouse(MouseEventKind::Drag(MouseButton::Left), area.x + 3, area.y + 4);
    assert!(selection_of(&app, id).is_some(), "the drag selects");
    run_of(&app, id).resize(rows, cols / 2);
    assert_eq!(selection_of(&app, id), None, "a resize clears it");
    app.mouse(MouseEventKind::Drag(MouseButton::Left), area.x + 2, area.y + 5);
    assert_eq!(selection_of(&app, id), None, "the stale drag selects nothing");
    assert_eq!(run_of(&app, id).copy_selection(), None);
    app.mouse(MouseEventKind::Up(MouseButton::Left), area.x + 2, area.y + 5);
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_resize_mid_drag_shell() {
    resize_mid_drag(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn term_select_resize_mid_drag_task() {
    resize_mid_drag(true).await;
}

/// With a terminal focused (the terminal area's shell, a task in the panel), copy takes its
/// selection, or with none leaves the clipboard alone, on both platforms' keymaps and whichever kind
/// of editor tab is active: most kinds have a copy of their own. One case per `group::Tab` variant.
#[tokio::test(flavor = "multi_thread")]
async fn term_select_copy_over_editor_tabs() {
    let dir = tempfile::tempdir().unwrap();
    let (root, state) = crate::milestone12_tests::dirs(&dir);
    std::fs::write(root.join("bytes.bin"), b"\0\x01\x02\xff").unwrap();
    std::fs::write(root.join("notes.md"), "# Notes\n").unwrap();
    image::RgbaImage::new(2, 2).save(root.join("dot.png")).unwrap();
    let tasks = "[tasks.select]\ncommand = '''printf 'alpha\\n'; sleep 60'''\n";
    let mut app = crate::milestone12_tests::open_app(&root, &state, Some(tasks));
    app.tasks.shell = jterm::testing::fake_shell();
    drop(draw(&mut app, 100, 60));
    let task = app.run_task("select").unwrap();
    app.test_execute(Command::NewShell);
    // The task's run, else the terminal area's shell.
    fn run(a: &App, task: Option<RunId>) -> &crate::tasks::Run {
        match task {
            Some(id) => a.tasks.get(id).unwrap(),
            None => &a.terminals.active_group().active_shell().expect("a shell").run,
        }
    }
    let text = |a: &App, task| run(a, task).screen().screen().contents();
    assert!(app.settle(|a| !text(a, None).trim().is_empty()).await, "the prompt");
    assert!(run(&app, None).write(b"printf 'alpha\\n'\n"));
    for t in [None, Some(task)] {
        assert!(
            app.settle(|a| text(a, t).lines().any(|l| l.trim_end() == "alpha"))
                .await,
            "the command printed its line:\n{}",
            text(&app, t)
        );
    }

    for kind in ["text", "diff", "hex", "markdown", "image", "shell"] {
        match kind {
            "text" => app.test_open_file(root.join("notes.md")),
            "diff" => app.open_diff(root.join("notes.md"), crate::diff_view::Pair::SAVED),
            "hex" => app.test_open_file(root.join("bytes.bin")),
            "markdown" => {
                app.test_open_file(root.join("notes.md"));
                assert!(app.settle(|a| a.active_buffer().is_some()).await, "notes.md is active");
                app.test_execute(Command::OpenMarkdownPreview);
                if app.active_markdown().is_none() {
                    app.test_execute(Command::FocusNextGroup);
                }
            }
            "image" => app.test_open_file(root.join("dot.png")),
            _ => app.new_shell_in_editor(),
        }
        let shown = app
            .settle(|a| match kind {
                "text" => a.active_buffer().is_some(),
                "diff" => a.group().active_diff().is_some(),
                "hex" => a.active_hex().is_some(),
                "markdown" => a.active_markdown().is_some(),
                "image" => a.active_image().is_some(),
                _ => a.group().active_shell().is_some(),
            })
            .await;
        assert!(shown, "the {kind} tab is active");

        for (platform, t) in [
            (Platform::MacOs, None),
            (Platform::MacOs, Some(task)),
            (Platform::Linux, None),
            (Platform::Linux, Some(task)),
        ] {
            let case = format!("{kind} tab, {platform:?}, task: {}", t.is_some());
            app.keymap = Keymap::default_for(platform);
            drop(draw(&mut app, 100, 60));
            let row = row_of(&text(&app, t), "alpha");
            let (area, focus) = match t {
                Some(_) => (layout::task_area(app.hits.regions.panel.unwrap()), Focus::Panel),
                None => (app.hits.group(app.terminals.active).unwrap().editor, Focus::Terminal),
            };
            drag(&mut app, area, (row, 0), (row, 5));
            assert_eq!(app.ui.focus, focus, "{case}: the press focused the terminal");
            keep_clipboard(&mut app);
            press_terminal_copy(&mut app);
            assert_eq!(app.clipboard.read().unwrap(), "alpha", "{case}");

            // Nothing selected: the editor tab's own copy doesn't stand in. (Clicked away from the
            // drag's start, where it would be a double-click.)
            click(&mut app, area.x + 20, area.y + row);
            assert_eq!(
                run(&app, t).copy_selection(),
                None,
                "{case}: a click clears the selection"
            );
            keep_clipboard(&mut app);
            app.test_execute(Command::Copy);
            assert_eq!(app.clipboard.read().unwrap(), "keep", "{case}: no selection");
        }
    }
}
