//! End-to-end tests for the Go task (`golang`). golang-a: a `.go` file opens as Go (status-bar name
//! "Go", parsed), comments with `//`, backtick and quotes auto-close, and Enter after
//! `{` indents with a tab even though the user's default is spaces; `go.sum` stays plain text.
//! golang-b: `go.mod` / `go.work` open as "Go Module File" / "Go Work File", parsed and coloured
//! (go.work's `use` lines too), comment with `//`, `(` and `"` auto-close, Enter in `require (`
//! indents with a tab.

use crossterm::event::{KeyCode as K, KeyModifiers as M};

use crate::command::Command;
use crate::indentation::Indentation;
use crate::lsp::fake::{FakeLauncher, FakeOptions};
use crate::milestone9_tests::{open, open_app, project};
use crate::syntax::Language;

fn parsed(a: &crate::app::App) -> bool {
    a.active_buffer().unwrap().syntax.tree().is_some()
}

fn text(a: &crate::app::App) -> String {
    a.active_buffer().unwrap().rope.to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn golang_files_open_coloured_and_edit_by_the_go_config() {
    let dir = tempfile::tempdir().unwrap();
    let root = project(
        dir.path(),
        &[
            ("a.go", "package main\n\nfunc f() {\n}\nvar s = \n"),
            ("go.sum", "example.com/m v1.0.0 h1:abc=\n"),
            ("go.work.sum", "example.com/m v1.0.0 h1:abc=\n"),
        ],
    );
    let fake = FakeLauncher::new(FakeOptions {
        utf8: true,
        ..Default::default()
    });
    let mut app = open_app(&root, fake.clone());
    open(&mut app, &root.join("a.go"));
    let lang = app.active_buffer().unwrap().syntax.language();
    assert_eq!((lang, lang.name()), (Language::Go, "Go"));
    assert!(app.settle(parsed).await);
    // Enter after `{` indents with a tab (the default setting is spaces).
    app.press(K::Down, M::NONE);
    app.press(K::Down, M::NONE);
    app.press(K::End, M::NONE);
    app.press(K::Enter, M::NONE);
    app.type_text("g()");
    assert_eq!(text(&app), "package main\n\nfunc f() {\n\tg()\n}\nvar s = \n");
    // Backtick and quote close, and the closing one is typed over.
    app.press(K::Down, M::NONE);
    app.press(K::Down, M::NONE);
    app.press(K::End, M::NONE);
    app.type_text("`a");
    assert_eq!(text(&app), "package main\n\nfunc f() {\n\tg()\n}\nvar s = `a`\n");
    app.type_text("`");
    assert_eq!(text(&app), "package main\n\nfunc f() {\n\tg()\n}\nvar s = `a`\n");
    // Comment Line uses `//`.
    app.test_execute(Command::CommentLine);
    assert_eq!(text(&app), "package main\n\nfunc f() {\n\tg()\n}\n// var s = `a`\n");

    open(&mut app, &root.join("go.sum"));
    assert_eq!(app.active_buffer().unwrap().syntax.language(), Language::PlainText);
    open(&mut app, &root.join("go.work.sum"));
    assert_eq!(app.active_buffer().unwrap().syntax.language(), Language::PlainText);
    app.shutdown_servers().await;
}

/// Go indents with tabs over the user's spaces setting and over the file's own space indentation
/// (`insert_spaces: Some(false)`), an explicit per-buffer choice still wins, and `'` does not
/// auto-close inside a string or a comment.
#[tokio::test(flavor = "multi_thread")]
async fn golang_tabs_beat_the_settings_but_not_a_chosen_indentation_and_quote_stays_single() {
    let dir = tempfile::tempdir().unwrap();
    let src = "package main\n\nfunc f() {\n    x := 1\n    y := 2\n}\n// c\nvar s = \"a\"\n";
    let root = project(dir.path(), &[("a.go", src)]);
    let fake = FakeLauncher::new(FakeOptions {
        utf8: true,
        ..Default::default()
    });
    let mut app = open_app(&root, fake.clone());
    open(&mut app, &root.join("a.go"));
    assert!(app.settle(parsed).await);
    let down_end = |app: &mut crate::app::App, n: usize| {
        for _ in 0..n {
            app.press(K::Down, M::NONE);
        }
        app.press(K::End, M::NONE);
    };
    // The file is indented with spaces and the default is spaces: Enter after `{` still tabs.
    down_end(&mut app, 2);
    app.press(K::Enter, M::NONE);
    app.type_text("a");
    assert_eq!(text(&app), src.replacen("{\n", "{\n\ta\n", 1));
    // `'` after a comment's text and inside a string: a lone quote, no closer.
    down_end(&mut app, 4);
    assert!(app.settle(parsed).await);
    app.type_text("'");
    assert!(text(&app).contains("// c'\n"), "{}", text(&app));
    app.press(K::Down, M::NONE);
    app.press(K::End, M::NONE);
    app.press(K::Left, M::NONE);
    assert!(app.settle(parsed).await);
    app.type_text("'");
    assert!(text(&app).ends_with("var s = \"a'\"\n"), "{}", text(&app));
    // A chosen indentation wins: spaces, four.
    app.active_mut()
        .unwrap()
        .0
        .choose_indentation(Indentation { spaces: true, size: 4 });
    for _ in 0..6 {
        app.press(K::Up, M::NONE);
    }
    app.press(K::End, M::NONE);
    app.press(K::Enter, M::NONE);
    app.type_text("b");
    assert!(text(&app).contains("func f() {\n    b\n\ta\n"), "{}", text(&app));
    app.shutdown_servers().await;
}

/// `go.mod` and `go.work` open with their names, parsed and coloured (directives, paths, versions,
/// go.work's `use` lines), comment with `//`, auto-close `(` and `"`, and indent with a tab.
#[tokio::test(flavor = "multi_thread")]
async fn golang_mod_and_work_files_open_coloured_and_edit_by_the_go_config() {
    let dir = tempfile::tempdir().unwrap();
    let root = project(
        dir.path(),
        &[
            (
                "go.mod",
                "module example.com/alice/project\n\ngo 1.22\n\nrequire (\n\texample.com/a v1.2.3 // indirect\n)\nrequire \n",
            ),
            ("go.work", "go 1.22\n\nuse (\n\t./a\n)\nuse ./b\n"),
        ],
    );
    let fake = FakeLauncher::new(FakeOptions {
        utf8: true,
        ..Default::default()
    });
    let mut app = open_app(&root, fake.clone());
    let colours = |app: &mut crate::app::App| -> Vec<(String, &'static str)> {
        let (buf, _) = app.active_mut().unwrap();
        let rope = buf.rope.clone();
        let src = rope.to_string();
        buf.syntax
            .spans(&rope, 0..crate::buffer::pos::line_count(&rope))
            .iter()
            .map(|s| (src[s.start.0..s.end.0].to_string(), s.highlight.key()))
            .collect()
    };

    open(&mut app, &root.join("go.mod"));
    let lang = app.active_buffer().unwrap().syntax.language();
    assert_eq!((lang, lang.name()), (Language::GoMod, "Go Module File"));
    assert!(app.settle(parsed).await);
    let c = colours(&mut app);
    for want in [
        ("module", "keyword"),
        ("example.com/alice/project", "string"),
        ("v1.2.3", "number"),
        ("// indirect", "comment"),
    ] {
        assert!(c.iter().any(|(t, k)| (t.as_str(), *k) == want), "{want:?} in {c:?}");
    }
    // Enter after `require (` indents with a tab (the default is spaces).
    for _ in 0..4 {
        app.press(K::Down, M::NONE);
    }
    app.press(K::End, M::NONE);
    app.press(K::Enter, M::NONE);
    app.type_text("x");
    assert!(text(&app).contains("require (\n\tx\n\texample.com/a"), "{}", text(&app));
    // `(` and `"` close; `{` does not.
    for _ in 0..3 {
        app.press(K::Down, M::NONE);
    }
    app.press(K::End, M::NONE);
    app.type_text("(\"{");
    assert!(text(&app).contains("require (\"{\")\n"), "{}", text(&app));
    app.test_execute(Command::CommentLine);
    assert!(text(&app).contains("// require (\"{\")"), "{}", text(&app));

    open(&mut app, &root.join("go.work"));
    let lang = app.active_buffer().unwrap().syntax.language();
    assert_eq!((lang, lang.name()), (Language::GoWork, "Go Work File"));
    assert!(app.settle(parsed).await);
    let c = colours(&mut app);
    for want in [
        ("go", "keyword"),
        ("1.22", "number"),
        ("use", "keyword"),
        ("./a", "string"),
        ("./b", "string"),
    ] {
        assert!(c.iter().any(|(t, k)| (t.as_str(), *k) == want), "{want:?} in {c:?}");
    }
    app.test_execute(Command::CommentLine);
    assert!(text(&app).starts_with("// go 1.22\n"), "{}", text(&app));
    app.shutdown_servers().await;
}
