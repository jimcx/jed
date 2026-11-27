//! End-to-end tests for the Go task (`golang`). golang-a: a `.go` file opens as Go (status-bar name
//! "Go", parsed), comments with `//`, backtick and quotes auto-close, and Enter after
//! `{` indents with a tab even though the user's default is spaces; `go.sum` stays plain text.
//! golang-b: `go.mod` / `go.work` open as "Go Module File" / "Go Work File", parsed and coloured
//! (go.work's `use` lines too), comment with `//`, `(` and `"` auto-close, Enter in `require (`
//! indents with a tab.
//! golang-c: the built-in `gopls` for `.go`, `go.mod` and `go.work` (one shared server, the
//! language ids, the workspace root, its not-on-PATH lookup) and, with `gopls` and `go` runnable,
//! diagnostics, hover, definition, completion adding an import, references, rename, format,
//! organize imports and quick fixes in a temporary module.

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

fn started(a: &crate::app::App, lang: Language) -> bool {
    crate::milestone9_tests::encoding(a, lang).is_some()
}

/// golang-c: `.go`, `go.mod` and `go.work` files start ONE built-in `gopls` (a fake server), each
/// opened with its own `languageId`; the root is the workspace root, not the nested module's, and
/// no `initializationOptions` are sent. `gopls` not on PATH runs what the launcher located.
#[tokio::test(flavor = "multi_thread")]
async fn golang_three_languages_share_one_gopls_at_the_workspace_root() {
    use crate::milestone9_tests::uri;
    let dir = tempfile::tempdir().unwrap();
    let files = [
        ("sub/go.mod", "module example.com/alice/project\n\ngo 1.21\n"),
        ("sub/a.go", "package main\n"),
        ("go.work", "go 1.21\n\nuse ./sub\n"),
    ];
    let root = project(dir.path(), &files);
    let located = "/home/alice/go/bin/gopls";
    let fake = FakeLauncher::new(FakeOptions {
        utf8: true,
        located: Some(located.into()),
        ..Default::default()
    });
    let mut app = open_app(&root, fake.clone());
    let langs = [
        ("sub/a.go", Language::Go, "go"),
        ("sub/go.mod", Language::GoMod, "go.mod"),
        ("go.work", Language::GoWork, "go.work"),
    ];
    for (file, lang, id) in langs {
        open(&mut app, &root.join(file));
        assert!(app.settle(|a| started(a, lang)).await, "{file}");
        let u = uri(&root.join(file));
        assert!(app.settle(|_| fake.document(&u).is_some()).await, "{file}");
        assert_eq!(fake.document(&u).unwrap().language, id);
    }
    assert_eq!(fake.launches(), ["gopls"]);
    assert_eq!(fake.commands(), [located]);
    let init = fake.first("initialize").unwrap();
    assert_eq!(init["params"]["rootUri"], uri(&root));
    assert!(init["params"]["initializationOptions"].is_null(), "{init}");
    let tool = crate::logs::Tool::Server("gopls".into());
    let note = format!("Not on PATH: using {located}");
    assert!(app.logs.texts(&tool).contains(&note), "{:?}", app.logs.texts(&tool));
    app.shutdown_servers().await;
}

/// golang-c: a missing `gopls` gives the usual not-found error naming `[lsp.go]`; for a `go.mod`
/// the section is the quoted `[lsp."go.mod"]`.
#[tokio::test(flavor = "multi_thread")]
async fn golang_missing_gopls_is_reported_with_the_quoted_section() {
    let dir = tempfile::tempdir().unwrap();
    let root = project(dir.path(), &[("go.mod", "module m\n"), ("a.go", "package a\n")]);
    let fake = FakeLauncher::new(FakeOptions {
        missing: vec!["gopls".into()],
        ..Default::default()
    });
    let mut app = open_app(&root, fake.clone());
    open(&mut app, &root.join("go.mod"));
    assert!(app.settle(|a| a.message.is_some()).await);
    assert_eq!(
        app.message.take().unwrap().text,
        "Language server gopls not found: install it, or set [lsp.\"go.mod\"] command in .workspace"
    );
    app.shutdown_servers().await;
}

// Real `gopls` on a tiny dependency-free module: skipped with a note when `gopls` (found on PATH
// or by the launcher's Go bin fallback) or `go` isn't runnable. The app is left to find `gopls`
// itself, so the fallback runs here too.

const SERVER_NAME: &str = "gopls";
const GO_MOD: &str = "module example.com/alice/project\n\ngo 1.21\n";
const MAIN_GO: &str = "package main\n\nimport \"example.com/alice/project/util\"\n\nfunc main() {\n\t_ = helper(1)\n\t_ = util.Double(2)\n}\n";
const HELPER_GO: &str = "package main\n\n// Adds one.\nfunc helper(x int) int {\n\treturn x + 1\n}\n";
const UTIL_GO: &str = "package util\n\n// Double doubles.\nfunc Double(x int) int {\n\treturn x * 2\n}\n";

/// `Some` unless `gopls` (on PATH or in a Go bin directory, as the launcher looks) or `go` isn't
/// installed: then a skip note.
fn real_setup(test: &str) -> Option<()> {
    use crate::lsp::{Launcher, ProcessLauncher};
    use crate::milestone9_tests::which;
    let gopls = which(SERVER_NAME).is_some() || ProcessLauncher.locate(SERVER_NAME).is_some();
    if !gopls || which("go").is_none() {
        eprintln!("{test}: skipped, gopls (on PATH or in a Go bin directory) or go isn't installed");
        return None;
    }
    Some(())
}

/// The module's files with `main.go` (first) as given.
fn module(main: &str) -> Vec<(&str, &str)> {
    vec![
        ("main.go", main),
        ("go.mod", GO_MOD),
        ("helper.go", HELPER_GO),
        ("util/util.go", UTIL_GO),
    ]
}

/// A type error in a module's file shows as an error mark (pushed after gopls's type check) and
/// goes when fixed; `go.mod` with a bad `go` directive shows gopls's diagnostic too.
#[tokio::test(flavor = "multi_thread")]
async fn golang_real_server_diagnostics_in_go_and_go_mod() {
    use crate::diagnostics::Severity;
    use crate::milestone9_tests::{children_settled, marks, real_server_lock, settle_for};
    if real_setup("golang_real_server_diagnostics_in_go_and_go_mod").is_none() {
        return;
    }
    let _one_at_a_time = real_server_lock(SERVER_NAME).await;
    let dir = tempfile::tempdir().unwrap();
    let main = "package main\n\nfunc main() {\n\tvar x int = \"a\"\n\t_ = x\n}\n";
    let root = project(dir.path(), &module(main));
    let path = root.join("main.go");
    let mut app = open_app(&root, std::sync::Arc::new(crate::lsp::ProcessLauncher));
    open(&mut app, &path);
    let has_error = |a: &crate::app::App| marks(a, &path).iter().any(|m| m.1 == Severity::Error);
    assert!(
        settle_for(&mut app, 60, has_error).await,
        "{:?}; message {:?}",
        marks(&app, &path),
        app.message.as_ref().map(|m| &m.text)
    );
    assert!(
        marks(&app, &path).iter().any(|m| m.0 == "\"a\""),
        "{:?}",
        marks(&app, &path)
    );
    // Fix it: retype the line.
    for _ in 0..3 {
        app.press(K::Down, M::NONE);
    }
    app.press(K::Home, M::NONE);
    app.press(K::End, M::SHIFT);
    // Another error first: the retyped line's own mark can only come from a fresh push, so the
    // clearing below isn't just the old mark being edited away.
    app.type_text("\tvar x int = \"b\"");
    assert!(
        settle_for(&mut app, 60, |a| marks(a, &path).iter().any(|m| m.0 == "\"b\"")).await,
        "{:?}; text {:?}",
        marks(&app, &path),
        text(&app)
    );
    app.press(K::Home, M::NONE);
    app.press(K::End, M::SHIFT);
    app.type_text("\tvar x int = 1");
    assert!(
        settle_for(&mut app, 60, |a| !has_error(a)).await,
        "{:?}; text {:?}",
        marks(&app, &path),
        text(&app)
    );

    // go.mod: an invalid `go` version.
    let gomod = root.join("go.mod");
    std::fs::write(&gomod, "module example.com/alice/project\n\ngo bogus\n").unwrap();
    open(&mut app, &gomod);
    let has = |a: &crate::app::App| marks(a, &gomod).iter().any(|m| m.2.contains("invalid go version"));
    assert!(
        settle_for(&mut app, 60, has).await,
        "go.mod diagnostics; message {:?}",
        app.message.as_ref().map(|m| &m.text)
    );
    app.shutdown_servers().await;
    if let Some(n) = children_settled(SERVER_NAME, 0) {
        assert_eq!(n, 0, "no {SERVER_NAME} left");
    }
}

/// Hover and go to definition from `main.go`: a function in another file of the package, and one
/// in a sub-package.
#[tokio::test(flavor = "multi_thread")]
async fn golang_real_server_hover_and_definition_across_files_and_packages() {
    if real_setup("golang_real_server_hover_and_definition_across_files_and_packages").is_none() {
        return;
    }
    crate::milestone9_tests::real_hover_and_definition(
        &module(MAIN_GO),
        "helper",
        &["func helper(x int) int", "Adds one."],
        "helper.go",
        3,
        |_| {},
        SERVER_NAME,
    )
    .await;
    crate::milestone9_tests::real_hover_and_definition(
        &module(MAIN_GO),
        "Double",
        &["func util.Double(x int) int", "Double doubles."],
        "util/util.go",
        3,
        |_| {},
        SERVER_NAME,
    )
    .await;
}

/// References and rename of a function across two files of the package.
#[tokio::test(flavor = "multi_thread")]
async fn golang_real_server_references_and_rename() {
    if real_setup("golang_real_server_references_and_rename").is_none() {
        return;
    }
    crate::milestone9_tests::real_references_and_rename(
        &module(MAIN_GO),
        "helper",
        "bump",
        &[
            ("main.go", &MAIN_GO.replace("helper", "bump")),
            ("helper.go", &HELPER_GO.replace("helper", "bump")),
        ],
        |_| {},
        SERVER_NAME,
    )
    .await;
}

/// What the completion list shows (labels).
fn completion_labels(app: &crate::app::App) -> Vec<String> {
    app.completion.popup.as_ref().map_or_else(Vec::new, |p| {
        p.shown.iter().map(|&i| p.items[i].label.trim().to_string()).collect()
    })
}

/// Waits until the server is initialized for the active buffer.
async fn server_ready(app: &mut crate::app::App) {
    assert!(
        crate::milestone9_tests::settle_for(app, 30, |a| a
            .lsp
            .server_for(a.active_buffer().unwrap().syntax.language())
            .is_some_and(|s| s.encoding().is_some()))
        .await,
        "gopls initialized"
    );
}

/// Completion after `strings.` (a package that isn't imported) lists `ToUpper`; accepting it adds
/// `import "strings"` through the item's additional edits, in one undo step with the insert.
#[tokio::test(flavor = "multi_thread")]
async fn golang_real_server_completion_adds_the_import() {
    use crate::milestone9_tests::{children_settled, put_cursor, real_server_lock, settle_for};
    if real_setup("golang_real_server_completion_adds_the_import").is_none() {
        return;
    }
    let _one_at_a_time = real_server_lock(SERVER_NAME).await;
    let dir = tempfile::tempdir().unwrap();
    let main = "package main\n\nfunc main() {\n\t_ = strings\n}\n";
    let root = project(dir.path(), &module(main));
    let mut app = open_app(&root, std::sync::Arc::new(crate::lsp::ProcessLauncher));
    open(&mut app, &root.join("main.go"));
    server_ready(&mut app).await;
    let at = main.find("strings").unwrap() + "strings".len();
    let listed = |a: &crate::app::App| completion_labels(a).iter().any(|l| l == "ToUpper");
    // The server may answer nothing until it has loaded the package: type the dot until it lists.
    let t = std::time::Instant::now();
    while !listed(&app) && t.elapsed() < std::time::Duration::from_secs(60) {
        app.press(K::Esc, M::NONE);
        put_cursor(&mut app, at);
        if text(&app)[at..].starts_with('.') {
            app.press(K::Delete, M::NONE);
        }
        app.type_text(".");
        settle_for(&mut app, 5, listed).await;
    }
    assert!(listed(&app), "{:?}", completion_labels(&app));
    app.type_text("To");
    let p = app.completion.popup.as_mut().unwrap();
    let row = p
        .shown
        .iter()
        .position(|&i| p.items[i].label.trim() == "ToUpper")
        .unwrap();
    // "To" matches several (ToLower, ToTitle, ...): the wanted one must not be the first row, so
    // accepting the wrong row can't pass.
    assert!(row > 0, "ToUpper is first of {:?}", completion_labels(&app));
    let p = app.completion.popup.as_mut().unwrap();
    p.selected = row;
    app.press(K::Enter, M::NONE);
    let done = |a: &crate::app::App| {
        let t = text(a);
        t.contains("import \"strings\"") && t.contains("_ = strings.ToUpper\n")
    };
    assert!(
        settle_for(&mut app, 30, done).await,
        "{}; message {:?}",
        text(&app),
        app.message.as_ref().map(|m| &m.text)
    );
    // One undo takes back both the insert and the import.
    app.test_execute(Command::Undo);
    let undone = text(&app);
    assert!(
        !undone.contains("import") && undone.contains("_ = strings.To\n"),
        "{undone}"
    );
    app.shutdown_servers().await;
    if let Some(n) = children_settled(SERVER_NAME, 0) {
        assert_eq!(n, 0, "no {SERVER_NAME} left");
    }
}

/// Format Document runs gofmt (tabs, spacing) whatever the editor's tab settings.
#[tokio::test(flavor = "multi_thread")]
async fn golang_real_server_format_runs_gofmt() {
    use crate::milestone9_tests::{children_settled, real_server_lock, settle_for};
    if real_setup("golang_real_server_format_runs_gofmt").is_none() {
        return;
    }
    let _one_at_a_time = real_server_lock(SERVER_NAME).await;
    let dir = tempfile::tempdir().unwrap();
    let main = "package main\n\nfunc main() {\n  x:=1\n      _ = x\n}\n";
    let want = "package main\n\nfunc main() {\n\tx := 1\n\t_ = x\n}\n";
    let root = project(dir.path(), &module(main));
    let mut app = open_app(&root, std::sync::Arc::new(crate::lsp::ProcessLauncher));
    open(&mut app, &root.join("main.go"));
    server_ready(&mut app).await;
    let t = std::time::Instant::now();
    while text(&app) != want && t.elapsed() < std::time::Duration::from_secs(60) {
        app.test_execute(Command::FormatDocument);
        settle_for(&mut app, 5, |a| text(a) == want).await;
    }
    assert_eq!(text(&app), want, "message {:?}", app.message.as_ref().map(|m| &m.text));
    app.test_execute(Command::Undo);
    assert_eq!(text(&app), main, "one undo step");
    app.shutdown_servers().await;
    if let Some(n) = children_settled(SERVER_NAME, 0) {
        assert_eq!(n, 0, "no {SERVER_NAME} left");
    }
}

/// Quick Fix (Cmd+.) lists gopls's actions, including `source.organizeImports`; picking it
/// removes the unused import and sorts the rest.
#[tokio::test(flavor = "multi_thread")]
async fn golang_real_server_organize_imports_from_the_code_actions() {
    use crate::milestone9_tests::{children_settled, put_cursor, real_server_lock, settle_for};
    if real_setup("golang_real_server_organize_imports_from_the_code_actions").is_none() {
        return;
    }
    let _one_at_a_time = real_server_lock(SERVER_NAME).await;
    let dir = tempfile::tempdir().unwrap();
    let main = "package main\n\nimport (\n\t\"os\"\n\t\"fmt\"\n\t\"strings\"\n)\n\nfunc main() {\n\tfmt.Println(strings.ToUpper(\"a\"))\n}\n";
    let want = "package main\n\nimport (\n\t\"fmt\"\n\t\"strings\"\n)\n\nfunc main() {\n\tfmt.Println(strings.ToUpper(\"a\"))\n}\n";
    let root = project(dir.path(), &module(main));
    let mut app = open_app(&root, std::sync::Arc::new(crate::lsp::ProcessLauncher));
    open(&mut app, &root.join("main.go"));
    server_ready(&mut app).await;
    let at = main.find("\"os\"").unwrap() + 1;
    let titles = |a: &crate::app::App| {
        a.code_actions.popup.as_ref().map_or_else(Vec::new, |p| {
            p.actions
                .iter()
                .map(|x| (x.title.clone(), x.kind.clone().unwrap_or_default()))
                .collect::<Vec<_>>()
        })
    };
    let t = std::time::Instant::now();
    let mut listed = false;
    while !listed && t.elapsed() < std::time::Duration::from_secs(60) {
        put_cursor(&mut app, at);
        app.test_execute(Command::QuickFix);
        listed = settle_for(&mut app, 5, |a| {
            titles(a).iter().any(|(_, k)| k == "source.organizeImports")
        })
        .await;
        if !listed {
            app.press(K::Esc, M::NONE);
        }
    }
    assert!(
        listed,
        "{:?}; message {:?}",
        titles(&app),
        app.message.as_ref().map(|m| &m.text)
    );
    eprintln!("code actions: {:?}", titles(&app));
    let row = titles(&app)
        .iter()
        .position(|(_, k)| k == "source.organizeImports")
        .unwrap();
    for _ in 0..row {
        app.press(K::Down, M::NONE);
    }
    app.press(K::Enter, M::NONE);
    assert!(
        settle_for(&mut app, 30, |a| text(a) == want).await,
        "{}; message {:?}",
        text(&app),
        app.message.as_ref().map(|m| &m.text)
    );
    app.shutdown_servers().await;
    if let Some(n) = children_settled(SERVER_NAME, 0) {
        assert_eq!(n, 0, "no {SERVER_NAME} left");
    }
}
