//! End-to-end tests for the Nested languages task, injections-a and -b (`injections`): a `.md` with
//! `cpp`, `rust`, `python` and `c++` fences colours each fence's code like a file of that
//! language (in the editor and in a diff tab's sides), an unknown info string and a fence over
//! the cap stay `markup.raw`, a fence opened above the viewport colours its visible part, and
//! typing inside a fence re-colours it. injections-b (plugins, on the CMake test grammar): a plugin's
//! own `queries/injections.scm` nests a built-in language and other plugins (by id and by alias),
//! and a Markdown fence naming a plugin is coloured when the plugin loads after the first draw.
//! (`--check-language`'s report is tested in `syntax/authoring.rs`.) Not covered: the minimap
//! (the GUI's).

use crossterm::event::{KeyCode as K, KeyModifiers as M};

use crate::app::App;
use crate::buffer::pos::ByteIdx;
use crate::lsp::fake::{FakeLauncher, FakeOptions};
use crate::milestone9_tests::{open, open_app, project};
use crate::syntax::{Language, Span, highlight_text};

const FENCES: &[(&str, Language, &str)] = &[
    ("cpp", Language::Cpp, "int main() { return 0; }\n"),
    ("rust", Language::Rust, "fn x() -> u32 { 1 }\n"),
    ("python", Language::Python, "def f(a):\n    return a\n"),
    ("c++", Language::Cpp, "class A { int x; };\n"),
];

fn document() -> String {
    let mut text = String::from("# Notes\n\n");
    for (info, _, code) in FENCES {
        text.push_str(&format!("```{info}\n{code}```\n\ntext\n\n"));
    }
    text
}

fn parsed(a: &App) -> bool {
    a.active_buffer().unwrap().syntax.tree().is_some()
}

fn key(s: &Span) -> &'static str {
    s.highlight.key()
}

fn editor_spans(app: &mut App) -> Vec<Span> {
    let (buf, _) = app.active_mut().unwrap();
    let rope = buf.rope.clone();
    let lines = rope.len_lines(ropey::LineType::LF);
    buf.syntax.spans(&rope, 0..lines).to_vec()
}

/// `spans` inside `at..at + code.len()`, relative to `at`.
fn inside(spans: &[Span], at: usize, code: &str) -> Vec<(usize, usize, &'static str)> {
    spans
        .iter()
        .filter(|s| s.start.0 >= at && s.end.0 <= at + code.len())
        .map(|s| (s.start.0 - at, s.end.0 - at, key(s)))
        .collect()
}

fn standalone(language: Language, code: &str) -> Vec<(usize, usize, &'static str)> {
    highlight_text(language, code)
        .iter()
        .map(|s| (s.start.0, s.end.0, key(s)))
        .collect()
}

async fn md_app(dir: &std::path::Path, text: &str) -> App {
    let root = project(dir, &[("notes.md", text)]);
    let mut app = open_app(&root, FakeLauncher::new(FakeOptions::default()));
    open(&mut app, &root.join("notes.md"));
    assert!(app.settle(parsed).await, "no parse");
    app
}

#[tokio::test(flavor = "multi_thread")]
async fn injections_fences_are_coloured_like_files_of_their_language() {
    let dir = tempfile::tempdir().unwrap();
    let text = document();
    let mut app = md_app(dir.path(), &text).await;
    // Colours come once the query of each injected language is compiled (`warm`, in the job).
    let spans = editor_spans(&mut app);
    let mut from = 0;
    for (info, lang, code) in FENCES {
        let at = from + text[from..].find(&format!("```{info}\n")).unwrap() + info.len() + 4;
        from = at + code.len();
        let want = standalone(*lang, code);
        assert!(want.len() > 2, "{info}");
        assert_eq!(inside(&spans, at, code), want, "{info}");
    }
    assert!(!spans.iter().any(|s| key(s) == "markup.raw" && s.end.0 - s.start.0 > 30));
}

/// A diff tab's sides are highlighted by `highlight_text` on the whole side: the same colours.
#[tokio::test(flavor = "multi_thread")]
async fn injections_diff_sides_colour_fences() {
    let text = document();
    let mut doc = crate::diff_view::Doc::new(Vec::new(), text.clone().into_bytes()).unwrap();
    doc.highlight(Some(Language::Markdown), crate::syntax::DEFAULT_MAX_BYTES);
    let spans = doc.right.spans().to_vec();
    let mut from = 0;
    for (info, lang, code) in FENCES {
        let at = from + text[from..].find(&format!("```{info}\n")).unwrap() + info.len() + 4;
        from = at + code.len();
        assert_eq!(inside(&spans, at, code), standalone(*lang, code), "{info}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn injections_unknown_info_string_and_a_fence_over_the_cap_stay_raw() {
    let dir = tempfile::tempdir().unwrap();
    let big = "let x = 1;\n".repeat(2000);
    let text = format!("```nosuchlang\nfn x() {{}}\n```\n\n```rust\n{big}```\n");
    let mut app = md_app(dir.path(), &text).await;
    let spans = editor_spans(&mut app);
    assert!(!spans.iter().any(|s| key(s) == "keyword"), "{spans:?}");
    for code in ["fn x() {}\n", big.as_str()] {
        let at = text.find(code).unwrap();
        // (Only the first 16 KB of lines are queried: `MAX_QUERY_BYTES`.)
        let raw = spans
            .iter()
            .any(|s| key(s) == "markup.raw" && s.start.0 <= at && s.end.0 >= at + code.len().min(4000));
        assert!(raw, "{:?}", &code[..9]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn injections_a_fence_opened_above_the_viewport_colours_its_visible_part() {
    let dir = tempfile::tempdir().unwrap();
    let code = "let x = 1;\n".repeat(300);
    let text = format!("```rust\n{code}```\n");
    let mut app = md_app(dir.path(), &text).await;
    let (buf, _) = app.active_mut().unwrap();
    let rope = buf.rope.clone();
    // Lines 200..210 are far below the fence's opening (the region is lines ± 50).
    let spans = buf.syntax.spans(&rope, 200..210).to_vec();
    let from = rope.line_to_byte_idx(205, ropey::LineType::LF);
    let s = spans.iter().find(|s| s.start.0 == from).expect("coloured line");
    assert_eq!((key(s), s.end.0), ("keyword", from + 3));
    assert!(ByteIdx(from) < ByteIdx(rope.len()));
}

#[tokio::test(flavor = "multi_thread")]
async fn injections_typing_inside_a_fence_recolours_it() {
    let dir = tempfile::tempdir().unwrap();
    let text = "```rust\nlet a = 1;\n```\n";
    let mut app = md_app(dir.path(), text).await;
    app.press(K::Down, M::NONE);
    app.type_text("// ");
    assert!(app.settle(parsed).await, "no parse");
    let at = text.find("let").unwrap();
    let spans = editor_spans(&mut app);
    let comment = spans.iter().find(|s| s.start.0 == at).unwrap();
    assert_eq!((key(comment), comment.end.0), ("comment", at + 3 + "let a = 1;".len()));
    // Typed over it again: back to code.
    app.press(K::Backspace, M::NONE);
    app.press(K::Backspace, M::NONE);
    app.press(K::Backspace, M::NONE);
    assert!(app.settle(parsed).await, "no parse");
    let spans = editor_spans(&mut app);
    let kw = spans.iter().find(|s| s.start.0 == at).unwrap();
    assert_eq!((key(kw), kw.end.0), ("keyword", at + 3));
}

// ---- injections-b: plugins ----

use crate::syntax::plugin::{self, PluginId};

/// Registers CMake-grammar plugins in a fresh dir: `(id, ext, aliases, highlights, injections)`.
/// `None` without a C compiler (the test is skipped).
/// A plugin to register: id, extension, aliases, highlights, injections.
type Spec<'a> = (&'a str, &'a str, &'a [&'a str], &'a str, Option<&'a str>);

fn plugins(specs: &[Spec]) -> Option<(tempfile::TempDir, Vec<PluginId>)> {
    let lib = plugin::test_lib::library(false)?;
    let tmp = tempfile::tempdir().unwrap();
    let mut ids = Vec::new();
    for (id, ext, aliases, highlights, injections) in specs {
        plugin::test_lib::plugin_dir(tmp.path(), id, ext, "tree_sitter_cmake", lib, highlights);
        if !aliases.is_empty() {
            let list: Vec<String> = aliases.iter().map(|a| format!("\"{a}\"")).collect();
            plugin::test_lib::add_manifest_lines(tmp.path(), id, &format!("aliases = [{}]", list.join(", ")));
        }
        if let Some(src) = injections {
            plugin::test_lib::set_injections(tmp.path(), id, src);
        }
        ids.push(plugin::test_lib::register_dir(tmp.path(), id));
    }
    Some((tmp, ids))
}

fn ready(a: &App, id: &str) -> bool {
    a.grammars
        .iter()
        .any(|(i, st)| i == id && matches!(st, crate::tools_view::GrammarState::Ready))
}

const INNER_HIGHLIGHTS: &str = "(identifier) @keyword\n";

/// A plugin on the CMake grammar with its own `queries/injections.scm` nests a built-in language
/// (a command's name as Python) and another plugin (an unquoted argument, by id; by alias in a
/// second host), in the editor and in a diff side.
#[tokio::test(flavor = "multi_thread")]
async fn injections_plugin_nests_built_ins_and_other_plugins() {
    let Some((_plugins, ids)) = plugins(&[
        ("injb_in", "injbin", &["injb-al"], INNER_HIGHLIGHTS, None),
        (
            "injb_host_id",
            "injbhid",
            &[],
            include_str!("syntax/queries/cmake.scm"),
            Some(
                "((normal_command (identifier) @injection.content) (#set! injection.language \"python\"))\n\
                 ((unquoted_argument) @injection.content (#set! injection.language \"INJB_IN\"))\n",
            ),
        ),
        (
            "injb_host_alias",
            "injbhal",
            &[],
            include_str!("syntax/queries/cmake.scm"),
            Some("((unquoted_argument) @injection.content (#set! injection.language \"Injb-Al\"))\n"),
        ),
    ]) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let text = "set(abc)\n";
    let root = project(dir.path(), &[("a.injbhid", text), ("b.injbhal", text)]);
    let mut app = open_app(&root, FakeLauncher::new(FakeOptions::default()));
    app.syntax_plugins = ids.clone();
    app.test_execute(crate::command::Command::RebuildSyntaxPlugins);
    open(&mut app, &root.join("a.injbhid"));
    let all = |a: &App| {
        ["injb_in", "injb_host_id", "injb_host_alias"]
            .iter()
            .all(|id| ready(a, id))
    };
    let done = app.settle(|a| all(a) && parsed(a)).await;
    assert!(
        done,
        "no load or parse: {:?} {:?}",
        app.grammars,
        app.message.as_ref().map(|m| &m.text)
    );
    let spans = editor_spans(&mut app);
    // `set` as Python (a built-in), `abc` as the other plugin's identifier.
    let name = inside(&spans, 0, "set");
    assert_eq!(name, standalone(Language::Python, "set"));
    assert!(!name.is_empty());
    assert_eq!(inside(&spans, 4, "abc"), [(0, 3, "keyword")], "{spans:?}");
    // By alias, in the second host.
    open(&mut app, &root.join("b.injbhal"));
    assert!(app.settle(parsed).await, "no parse");
    let spans = editor_spans(&mut app);
    assert_eq!(inside(&spans, 4, "abc"), [(0, 3, "keyword")], "{spans:?}");
    // A diff tab's side (`highlight_text`).
    let side = highlight_text(Language::Plugin(ids[1]), text);
    assert_eq!(inside(&side, 4, "abc"), [(0, 3, "keyword")]);
    assert_eq!(inside(&side, 0, "set"), standalone(Language::Python, "set"));
}

/// A Markdown fence names a plugin by id or alias: coloured like a file of the plugin once it has
/// loaded, also when it loads after the document was drawn (no edit needed).
#[tokio::test(flavor = "multi_thread")]
async fn injections_a_fence_naming_a_plugin_is_coloured_when_it_loads() {
    let Some((_plugins, ids)) = plugins(&[("injb_fence", "injbfence", &["injb-fn"], INNER_HIGHLIGHTS, None)]) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let text = "```injb_fence\nabc\n```\n\n```INJB-FN\ndef\n```\n";
    let mut app = md_app(dir.path(), text).await;
    // Before the plugin loads: raw.
    let spans = editor_spans(&mut app);
    assert!(spans.iter().any(|s| key(s) == "markup.raw"), "{spans:?}");
    assert!(!spans.iter().any(|s| key(s) == "keyword"), "{spans:?}");
    // The plugin loads in the background, no edit.
    app.syntax_plugins = ids;
    app.test_execute(crate::command::Command::RebuildSyntaxPlugins);
    assert!(app.settle(|a| ready(a, "injb_fence")).await, "no load");
    let spans = editor_spans(&mut app);
    let (a, d) = (text.find("abc").unwrap(), text.find("def").unwrap());
    assert_eq!(inside(&spans, a, "abc"), [(0, 3, "keyword")], "{spans:?}");
    assert_eq!(inside(&spans, d, "def"), [(0, 3, "keyword")], "{spans:?}");
}
