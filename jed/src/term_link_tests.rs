//! Cmd/Ctrl+click on a `path[:line[:col]]` in a shell tab's output (`app/term_link.rs`): a path
//! that names one file opens it in the editor area at the line; anything else goes into quick
//! open's input; a plain click and a word that is no path do nothing. An `http(s)://` URL
//! (even one soft-wrapped over rows) opens in the browser instead, from a shell or an editor.
//! A program's OSC 8 hyperlink under the click comes first: a web one opens in the browser, a
//! local `file://` one in the editor, whatever text it shows.

use crossterm::event::KeyModifiers;
use crossterm::event::{MouseButton, MouseEventKind};

use crate::app::App;
use crate::buffer::pos;
use crate::command::Command;
use crate::shell_tests::{dirs, draw, screen_text, shell_app};

/// Prints `line` in a fresh shell and returns the screen cell `(x, y)` of the first character
/// of `needle` in it.
async fn show(app: &mut App, line: &str, needle: &str) -> (u16, u16) {
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    assert!(
        app.settle(|a| screen_text(a).trim_end().ends_with('$')).await,
        "the shell's prompt"
    );
    let run = &app.group().active_shell().unwrap().run;
    assert!(run.write(format!("printf '{line}\\n'\n").as_bytes()));
    assert!(
        app.settle(|a| screen_text(a).lines().any(|l| l.trim_end().ends_with(line)))
            .await,
        "{}",
        screen_text(app)
    );
    drop(draw(app, 100, 30));
    // The output shares the prompt's line ("$ line"), so find the line's column on screen.
    let text = screen_text(app);
    let row = text.lines().position(|l| l.trim_end().ends_with(line)).unwrap();
    let col = text.lines().nth(row).unwrap().find(line).unwrap() + line.find(needle).unwrap();
    let area = app.hits.group(app.groups.active).unwrap().editor;
    (area.x + col as u16, area.y + row as u16)
}

fn link_click(app: &mut App, (x, y): (u16, u16)) {
    app.mouse_with(MouseEventKind::Down(MouseButton::Left), x, y, KeyModifiers::CONTROL);
    app.mouse_with(MouseEventKind::Up(MouseButton::Left), x, y, KeyModifiers::CONTROL);
}

#[tokio::test(flavor = "multi_thread")]
async fn term_link_opens_the_file_at_the_line() {
    let (_d, root, state) = dirs();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/lib.rs"), "a\nb\nc\nd\n").unwrap();
    let mut app = shell_app(&root, &state);
    let at = show(&mut app, "error at src/lib.rs:3:1 here", "lib").await;
    // A plain click opens nothing.
    app.mouse(MouseEventKind::Down(MouseButton::Left), at.0, at.1);
    app.mouse(MouseEventKind::Up(MouseButton::Left), at.0, at.1);
    assert!(app.active_buffer().is_none());
    link_click(&mut app, at);
    assert!(
        app.settle(|a| a.active_buffer().is_some_and(|b| b.path.ends_with("src/lib.rs")))
            .await
    );
    let tab = app.group().active_tab().unwrap();
    let buf = app.active_buffer().unwrap();
    assert_eq!(pos::line_of(&buf.rope, tab.view.selections.primary().head), 2);
    assert!(app.palette.is_none());
    // The shell stays on screen in its own group, so a second link click still reaches it.
    assert_eq!(app.groups.ids().len(), 2);
    assert!(
        app.groups
            .ids()
            .iter()
            .any(|g| app.groups.get(*g).unwrap().active_shell().is_some())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn term_link_unresolved_goes_to_quick_open() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    let at = show(&mut app, "see nope/x.rs:4 now", "x.rs").await;
    link_click(&mut app, at);
    assert!(app.settle(|a| a.palette.is_some()).await);
    assert_eq!(app.palette.as_ref().unwrap().query(), "nope/x.rs:4:1");
    assert!(app.active_buffer().is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn term_link_ignores_plain_words() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    let at = show(&mut app, "hello world", "world").await;
    link_click(&mut app, at);
    crate::milestone9_tests::idle(&mut app).await;
    assert!(app.palette.is_none() && app.active_buffer().is_none());
}

/// The shell is in the terminal area and the file is open in two editor groups, active in the
/// second while the first is the active group: the click goes to the group showing it.
#[tokio::test(flavor = "multi_thread")]
async fn term_link_from_the_terminal_area_goes_to_the_group_showing_the_file() {
    let (_d, root, state) = dirs();
    std::fs::write(root.join("lib.rs"), "a\nb\nc\nd\n").unwrap();
    std::fs::write(root.join("other.rs"), "x\ny\n").unwrap();
    let mut app = shell_app(&root, &state);
    app.test_open_file(root.join("lib.rs"));
    assert!(app.settle(|a| a.active_buffer().is_some()).await);
    app.test_execute(Command::SplitRight);
    let (g2, g1) = (app.groups.active, app.groups.ids()[0]);
    assert_ne!(g1, g2);
    app.test_execute(Command::FocusGroup(1));
    app.test_open_file(root.join("other.rs"));
    assert!(
        app.settle(|a| a.active_buffer().is_some_and(|b| b.path.ends_with("other.rs")))
            .await
    );
    app.tasks.shell = jterm::testing::fake_shell();
    app.test_execute(Command::NewShell);
    let run = &app.terminals.active_group().active_shell().unwrap().run;
    assert!(run.write(b"printf 'at lib.rs:3\\n'\n"));
    assert!(
        app.settle(|a| {
            let run = &a.terminals.active_group().active_shell().unwrap().run;
            let text = run.screen().screen().contents();
            text.lines().any(|l| l.trim_end().ends_with("at lib.rs:3"))
        })
        .await
    );
    drop(draw(&mut app, 100, 30));
    let run = &app.terminals.active_group().active_shell().unwrap().run;
    let text = run.screen().screen().contents();
    let row = text
        .lines()
        .position(|l| l.trim_end().ends_with("at lib.rs:3"))
        .unwrap();
    let col = text.lines().nth(row).unwrap().find("lib").unwrap();
    let area = app.hits.group(app.terminals.active).unwrap().editor;
    link_click(&mut app, (area.x + col as u16, area.y + row as u16));
    assert!(
        app.settle(|a| a.groups.active == g2).await,
        "focus went to the group showing lib.rs"
    );
    assert!(app.active_buffer().unwrap().path.ends_with("lib.rs"));
    let tab = app.group().active_tab().unwrap();
    assert_eq!(
        pos::line_of(&app.active_buffer().unwrap().rope, tab.view.selections.primary().head),
        2
    );
    assert_eq!(
        app.terminals.active_group().active,
        0,
        "the terminal area's tabs are untouched"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn term_link_opens_a_url_in_the_browser() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    let url = "https://term-link-url.example.com/a/b.html?q=1&r=two#top";
    let at = show(&mut app, &format!("see {url}."), "b.html").await;
    link_click(&mut app, at);
    assert!(app.settle(|_| crate::url::opened(url)).await);
    assert!(app.palette.is_none() && app.active_buffer().is_none());
}

// FLAKE: 2026-11-22, the final `settle` on `url::opened` timed out under load (full run 36 s).
#[tokio::test(flavor = "multi_thread")]
async fn term_link_opens_a_url_wrapped_over_rows() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    let url = format!("https://term-link-wrapped.example.com/{}/tail-end", "x".repeat(120));
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    drop(draw(&mut app, 100, 30));
    let run = &app.group().active_shell().unwrap().run;
    assert!(run.write(format!("printf '%s\\n' '{url}'\n").as_bytes()));
    assert!(
        app.settle(|a| screen_text(a).contains("tail-end")).await,
        "{}",
        screen_text(&app)
    );
    let term = draw(&mut app, 100, 30);
    let (x, y) = crate::milestone9_tests::find_cells(&term, "tail-end").unwrap();
    let before = screen_text(&app);
    link_click(&mut app, (x + 2, y));
    if !app.settle(|_| crate::url::opened(&url)).await {
        let opened: Vec<String> = crate::url::OPENED
            .lock()
            .unwrap()
            .iter()
            .filter(|u| u.contains("term-link-wrapped"))
            .cloned()
            .collect();
        eprintln!(
            "FLAKE term_link_opens_a_url_wrapped_over_rows: clicked ({}, {y}); opened like this: {opened:?}\nscreen at click:\n{before}\nscreen now:\n{}",
            x + 2,
            screen_text(&app)
        );
        panic!("FLAKE term_link_opens_a_url_wrapped_over_rows: the url was not opened");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn term_link_cmd_click_on_a_url_in_the_editor_opens_it() {
    let (_d, root, state) = dirs();
    std::fs::write(root.join("notes.md"), "docs: <https://editor-url.example.com/guide>\n").unwrap();
    let mut app = shell_app(&root, &state);
    app.test_open_file(root.join("notes.md"));
    assert!(app.settle(|a| a.active_buffer().is_some()).await);
    let term = draw(&mut app, 100, 30);
    let (x, y) = crate::milestone9_tests::find_cells(&term, "guide").unwrap();
    link_click(&mut app, (x, y));
    assert!(
        app.settle(|_| crate::url::opened("https://editor-url.example.com/guide"))
            .await
    );
}

/// Prints `before`, then `text` as an OSC 8 hyperlink to `uri`, in a fresh shell; returns the
/// screen cell of the link's second character.
async fn show_hyperlink(app: &mut App, before: &str, uri: &str, text: &str) -> (u16, u16) {
    app.tasks.shell = jterm::testing::fake_shell();
    app.new_shell_in_editor();
    drop(draw(app, 100, 30));
    let run = &app.group().active_shell().unwrap().run;
    // The URI as an argument: its `%20` isn't a conversion.
    let line = format!("printf '{before}\\e]8;id=1;%s\\e\\\\{text}\\e]8;;\\a after\\n' '{uri}'\n");
    assert!(run.write(line.as_bytes()));
    let shown = format!("{before}{text} after");
    assert!(
        app.settle(|a| screen_text(a).lines().any(|l| l.trim_end().ends_with(&shown)))
            .await,
        "{}",
        screen_text(app)
    );
    let term = draw(app, 100, 30);
    let (x, y) = crate::milestone9_tests::find_cells(&term, &shown).unwrap();
    (x + before.len() as u16 + 1, y)
}

#[tokio::test(flavor = "multi_thread")]
async fn term_link_opens_an_osc8_web_link() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    let url = "https://term-link-osc8.example.com/docs#warn";
    let at = show_hyperlink(&mut app, "see ", url, "-Wunused").await;
    link_click(&mut app, at);
    assert!(app.settle(|_| crate::url::opened(url)).await);
    assert!(app.palette.is_none() && app.active_buffer().is_none());
}

/// A hyperlink jed doesn't follow (another machine's file, an `ftp://` one) leaves the click to
/// the text under it: its path goes to quick open, and no URL opens.
#[tokio::test(flavor = "multi_thread")]
async fn term_link_other_osc8_links_fall_back_to_the_text() {
    let (_d, root, state) = dirs();
    let mut app = shell_app(&root, &state);
    let uri = "file://elsewhere.example.com/srv/foo.rs";
    let at = show_hyperlink(&mut app, "at ", uri, "foo.rs:3").await;
    link_click(&mut app, at);
    assert!(app.settle(|a| a.palette.is_some()).await);
    assert_eq!(app.palette.as_ref().unwrap().query(), "foo.rs:3:1");
    app.palette = None;
    let uri = "ftp://term-link-osc8-ftp.example.com/bar.rs";
    let at = show_hyperlink(&mut app, "at ", uri, "bar.rs:4").await;
    link_click(&mut app, at);
    assert!(app.settle(|a| a.palette.is_some()).await);
    assert_eq!(app.palette.as_ref().unwrap().query(), "bar.rs:4:1");
    assert!(!crate::url::opened(uri) && !crate::url::opened("file://elsewhere.example.com/srv/foo.rs"));
}

/// `ls --hyperlink`'s shape: the name shown, the `file://host/path` (percent-encoded) behind it.
#[tokio::test(flavor = "multi_thread")]
async fn term_link_opens_an_osc8_file_link_in_the_editor() {
    let (_d, root, state) = dirs();
    std::fs::create_dir_all(root.join("a dir")).unwrap();
    std::fs::write(root.join("a dir/notes.txt"), "hi\n").unwrap();
    let host = jtui::terminal::hostname();
    let uri = format!("file://{host}{}", root.join("a%20dir/notes.txt").display());
    let mut app = shell_app(&root, &state);
    // The text is no path: only the hyperlink names the file.
    let at = show_hyperlink(&mut app, "", &uri, "my notes").await;
    link_click(&mut app, at);
    assert!(
        app.settle(|a| a.active_buffer().is_some_and(|b| b.path.ends_with("a dir/notes.txt")))
            .await
    );
    assert!(app.palette.is_none());
}
