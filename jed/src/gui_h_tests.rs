//! gui-h1, jed's half: the editor popups jed-gui draws natively, as content with model anchors
//! (`App::fill_popups`: the hover, the completion list, the code action list and the lightbulb,
//! from `popup_rows`, each anchored at a cell local to its group's editor area, which jed-gui
//! places in pixels) and the pointer on them as `MouseTarget`s: content cells resolve through the
//! test frame (`test_frame` + `App::group_content_target`), the find widget's parts are sent as
//! the `FindPart` the GUI hit-tests in pixels, both through `workspace_mouse`. Covers the "done when" of the popups: the hover's rows (the diagnostic's
//! icon and source, the Quick Fix link, scrolling with the wheel), the completion list (kind
//! icons, matched chars, the selected row's detail, scrolling, a click accepts) and code actions
//! (the list, the lightbulb in the gutter and its click), and the signature help's content. jed-gui's `gui_h_*` tests cover the
//! painting.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
use serde_json::{Value, json};

use crate::app::App;
use crate::command::Command;
use crate::fixes_tests::{actions_app, at, workspace_edit};
use crate::gui_native_chrome_tests::{TestFrame, test_frame};
use crate::hover::{Kind, Line};
use crate::lsp::fake::FakeOptions;
use crate::milestone9_tests::{lsp_project, put_cursor, show_hover};
use crate::mouse_target::{DragPoint, MouseAction, MouseTarget, Special};

/// The workspace laid out in 100 x 30 cells through the new seams, with the popups built.
fn frame(app: &mut App) -> TestFrame {
    let mut f = test_frame(app, 100, 30);
    f.fill_popups(app);
    f
}

/// A pointer event over the content at window cell `at`.
fn mouse(app: &mut App, f: &TestFrame, kind: MouseEventKind, (x, y): (u16, u16)) {
    f.act(app, kind, i32::from(x), i32::from(y));
}

/// A pointer event on chrome the frontend resolved to `target` (a tab, a find widget part) at
/// window cell `at`, with the drag point it resolved.
fn on(app: &mut App, f: &TestFrame, kind: MouseEventKind, (x, y): (u16, u16), target: MouseTarget, point: DragPoint) {
    f.send(app, kind, (i32::from(x), i32::from(y)), target, point);
}

/// The find widget's `part` as its element presses it.
fn find(part: FindPart) -> MouseTarget {
    MouseTarget::Find {
        part,
        under: Box::new(MouseTarget::Nothing),
    }
}

/// A press and release on a find widget part.
fn press_find(app: &mut App, f: &TestFrame, part: FindPart, at: (u16, u16)) {
    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    ] {
        on(app, f, kind, at, find(part), DragPoint::None);
    }
}

fn click(app: &mut App, f: &TestFrame, at: (u16, u16)) {
    mouse(app, f, MouseEventKind::Down(MouseButton::Left), at);
    mouse(app, f, MouseEventKind::Up(MouseButton::Left), at);
}

fn completion_list(items: Value) -> Value {
    json!({ "isIncomplete": false, "items": items })
}

fn list_shown(app: &App) -> bool {
    app.completion.popup.as_ref().is_some_and(|p| !p.shown.is_empty())
}

/// The completion list below the word being typed: the kind's icon in its colour, the typed
/// chars as matches, the selected row's detail right-aligned and only its; a click accepts a row.
#[tokio::test(flavor = "multi_thread")]
async fn gui_h_completion_rows_and_click() {
    let dir = tempfile::tempdir().unwrap();
    let src = "int main() {\n    \n}\n";
    let (mut app, fake, _root) = lsp_project(dir.path(), &[("a.cpp", src)], false).await;
    fake.respond(
        "textDocument/completion",
        completion_list(json!([
            { "label": "alpha", "kind": 5, "detail": "int alpha", "sortText": "1" },
            { "label": "alphabet", "kind": 3, "detail": "void alphabet()", "sortText": "2" },
            { "label": "beta", "kind": 6, "sortText": "0" },
            { "label": "Alpine", "kind": 7, "sortText": "3" },
        ])),
    );
    put_cursor(&mut app, 17);
    app.type_text("al");
    assert!(app.settle(list_shown).await);
    let f = frame(&mut app);
    let v = f.popups.completion.clone().expect("the list");
    let g = f.group(app.groups.active).unwrap();
    assert_eq!(v.content.rows.len(), 3);
    let gutter = f.layouts.get(g.id).expect("a laid-out text tab").grid.gutter_cols as u16;
    assert_eq!(v.cell.0, gutter + 4, "anchored at the word's first cell");
    assert_eq!(v.at, crate::buffer::pos::ByteIdx(17), "the word's byte");
    let hit = "editorSuggestWidget.highlightForeground";
    let first = &v.content.rows[0];
    assert!(first.selected && !v.content.rows[1].selected);
    assert_eq!(first.mark.as_ref().unwrap().text, "d");
    assert_eq!(first.mark.as_ref().unwrap().key, Some("symbolIcon.variableForeground"));
    assert_eq!(first.runs.len(), 2);
    assert_eq!((first.runs[0].text.as_str(), first.runs[0].key), ("al", Some(hit)));
    assert_eq!((first.runs[1].text.as_str(), first.runs[1].key), ("pha", None));
    assert_eq!(first.detail.as_ref().unwrap().text, "int alpha");
    assert!(
        v.content.rows[1].detail.is_none() && v.content.rows[2].detail.is_none(),
        "detail on the selected row only"
    );
    assert_eq!(v.content.rows[1].mark.as_ref().unwrap().text, "f");

    // The row's own element resolves to the app's target.
    app.mouse_on(
        MouseTarget::Completion { row: Some(1) },
        MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 1),
    );
    assert!(app.completion.popup.is_none());
    assert_eq!(
        app.active_buffer().unwrap().rope.to_string(),
        "int main() {\n    alphabet\n}\n"
    );
}

/// A long list scrolls with the wheel over it (the rows shown and `top` follow, "…" marks the
/// cut ends); the wheel elsewhere closes it.
#[tokio::test(flavor = "multi_thread")]
async fn gui_h_completion_wheel_scrolls() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, fake, _root) = lsp_project(dir.path(), &[("a.cpp", "int main() {\n    \n}\n")], false).await;
    let items: Vec<Value> = (0..30)
        .map(|i| json!({ "label": format!("item{i:02}"), "kind": 6, "sortText": format!("{i:02}") }))
        .collect();
    fake.respond("textDocument/completion", completion_list(Value::Array(items)));
    put_cursor(&mut app, 17);
    app.test_execute(Command::TriggerSuggest);
    assert!(app.settle(list_shown).await);
    let f = frame(&mut app);
    let v = f.popups.completion.clone().unwrap();
    assert_eq!(
        (
            v.content.rows.len(),
            v.content.top,
            v.content.more_above,
            v.content.more_below
        ),
        (12, 0, false, true)
    );
    app.mouse_on(
        MouseTarget::Completion { row: None },
        MouseAction::new(MouseEventKind::ScrollDown.into(), 0),
    );
    let f = frame(&mut app);
    let v = f.popups.completion.clone().unwrap();
    assert!(
        v.content.top > 0 && v.content.more_above,
        "scrolled: top {}",
        v.content.top
    );
    assert_eq!(v.content.rows[0].runs[0].text, format!("item{:02}", v.content.top));
    let elsewhere = f.group(app.groups.active).unwrap().editor;
    mouse(&mut app, &f, MouseEventKind::ScrollDown, (elsewhere.x, elsewhere.y));
    assert!(app.completion.popup.is_none(), "the wheel elsewhere closes it");
}

/// The signature help as content: its label line with the active parameter's run in the
/// highlight key, a rule, the documentation; anchored at the cell it was asked at.
#[tokio::test(flavor = "multi_thread")]
async fn gui_h_signature_help_is_content_with_the_active_run() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, fake, _root) = lsp_project(dir.path(), &[("a.cpp", "int main() {\n    \n}\n")], false).await;
    fake.respond(
        "textDocument/signatureHelp",
        json!({"signatures": [{"label": "foo(int a, int b)", "documentation": "Adds.",
            "parameters": [{"label": "int a"}, {"label": "int b"}]}], "activeParameter": 1}),
    );
    put_cursor(&mut app, 17);
    app.test_execute(Command::TriggerParameterHints);
    assert!(app.settle(|a| a.signature.popup.is_some()).await);
    let f = frame(&mut app);
    let v = f.popups.signature.clone().expect("the signature is content");
    let key = Some("editorHoverWidget.highlightForeground");
    let label = &v.content.lines[0].runs;
    assert_eq!(
        label.iter().map(|r| (r.text.as_str(), r.key)).collect::<Vec<_>>(),
        [("foo(int a, ", None), ("int b", key), (")", None)]
    );
    assert!(v.content.lines[1].rule);
    assert_eq!(v.content.lines[2].runs[0].text, "Adds.");
    assert_eq!(v.content.rows, 3);
    assert_eq!(v.at.0, 17);
}

/// The hover over a squiggle: the diagnostic's icon in its severity colour, its message, the
/// `source(code)` row, then a Quick Fix link row (its target `Hover { link: true }`, a click
/// opens the fixes); a long hover scrolls with the wheel over it.
#[tokio::test(flavor = "multi_thread")]
async fn gui_h_hover_rows_link_and_wheel() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, fake, path) = actions_app(dir.path(), FakeOptions::default()).await;
    fake.respond("textDocument/hover", json!({ "contents": "about `value`" }));
    fake.hold("textDocument/hover", true);
    let edit = workspace_edit(&path, &[(5, 8, 13, "valve")]);
    fake.respond(
        "textDocument/codeAction",
        json!([{ "title": "Change to 'valve'", "kind": "quickfix", "edit": edit }]),
    );
    put_cursor(&mut app, at("value;") + 1);
    show_hover(&mut app);
    assert!(
        app.settle(|a| a
            .hover
            .popup
            .as_ref()
            .is_some_and(|p| p.lines.iter().any(|l| l.kind == Kind::Link)))
            .await
    );
    let f = frame(&mut app);
    let v = f.popups.hover.clone().expect("the hover");
    let texts: Vec<String> = v
        .content
        .lines
        .iter()
        .map(|l| {
            if l.rule {
                "---".to_string()
            } else {
                l.runs.iter().map(|r| r.text.as_str()).collect()
            }
        })
        .collect();
    assert!(texts[0].contains("undeclared identifier"), "{texts:?}");
    let icon = v.content.lines[0].runs.first().and_then(|r| r.key);
    assert!(
        icon.is_some_and(|k| k.starts_with("problems")),
        "the severity's icon colour: {icon:?}"
    );
    assert!(
        v.content
            .lines
            .iter()
            .any(|l| l.runs.iter().any(|r| r.key == Some("editorHoverWidget.source"))),
        "the source row"
    );
    assert_eq!(texts.last().unwrap(), "Quick Fix…");
    assert!(v.content.lines.last().is_some_and(|l| l.link), "the link line");
    app.mouse_on(
        MouseTarget::Hover { link: true },
        MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 1),
    );
    assert!(app.hover.popup.is_none());
    assert!(app.settle(|a| a.code_actions.popup.is_some()).await, "the fixes opened");

    // A long hover: rows past the maximum height scroll.
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.code_actions.popup.is_none());
    put_cursor(&mut app, at("value;") + 1);
    show_hover(&mut app);
    assert!(app.hover.popup.is_some());
    app.hover.popup.as_mut().unwrap().lines = (0..30)
        .map(|i| Line {
            text: format!("line number {i}"),
            kind: Kind::Text,
            code: Vec::new(),
        })
        .collect();
    let f = frame(&mut app);
    let v = f.popups.hover.clone().unwrap();
    // The rows shown (one a line here), not all 30.
    assert_eq!((v.content.lines.len(), v.content.rows), (14, 14));
    assert!(!v.content.more_above && v.content.more_below);
    app.mouse_on(
        MouseTarget::Hover { link: false },
        MouseAction::new(MouseEventKind::ScrollDown.into(), 0),
    );
    let f = frame(&mut app);
    let v = f.popups.hover.clone().unwrap();
    assert!(v.content.more_above && app.hover.popup.as_ref().unwrap().top > 0);
    assert_eq!(v.content.skip, 0, "one row a line: no line is cut");
    let first: String = v.content.lines[0].runs.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(first, format!("line number {}", app.hover.popup.as_ref().unwrap().top));
}

/// Cmd+. lists the fixes below the cursor's row; a click on a row applies it. The lightbulb sits
/// over the gutter's first two cells on the cursor's line and a click on it opens the list.
#[tokio::test(flavor = "multi_thread")]
async fn gui_h_code_actions_list_and_lightbulb() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, fake, path) = actions_app(dir.path(), FakeOptions::default()).await;
    let edit = workspace_edit(&path, &[(5, 8, 13, "valve")]);
    fake.respond(
        "textDocument/codeAction",
        json!([
            { "title": "Change to 'valve'", "kind": "quickfix", "isPreferred": true, "edit": edit },
            { "title": "Not now", "disabled": { "reason": "no" } },
        ]),
    );
    put_cursor(&mut app, at("value;") + 1);
    app.press(KeyCode::Right, KeyModifiers::NONE);
    assert!(app.settle(|a| a.bulb_line().is_some()).await);
    let f = frame(&mut app);
    let g = f.group(app.groups.active).unwrap();
    let (bg, rect) = f.popups.bulb.expect("the bulb");
    assert_eq!(bg, g.id);
    // Editor-local cells: the gutter's first two, on the cursor's line.
    assert_eq!((rect.x, rect.width, rect.height), (0, 2, 1));
    assert_eq!(rect.y, 5, "on the cursor's line");
    let (x, y) = (g.editor.x + rect.x, g.editor.y + rect.y);
    let target = f.content_target(&mut app, x.into(), y.into());
    let MouseTarget::Editor(hit) = target else {
        panic!("{target:?}")
    };
    assert_eq!(hit.special, Special::Bulb(g.id));
    click(&mut app, &f, (x, y));
    assert!(app.settle(|a| a.code_actions.popup.is_some()).await, "the list opened");

    let f = frame(&mut app);
    let v = f.popups.code_actions.clone().expect("the list");
    assert_eq!(v.content.rows.len(), 2);
    assert_eq!(v.content.rows[0].mark.as_ref().unwrap().text, "★");
    assert!(v.content.rows[0].selected);
    assert_eq!(
        v.content.rows[1].runs[0].key,
        Some("editorActionList.disabledForeground")
    );
    assert!(v.content.rows[1].runs[0].text.contains("(no)"));
    app.mouse_on(
        MouseTarget::CodeActions { row: Some(0) },
        MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 1),
    );
    assert!(app.code_actions.popup.is_none());
    assert!(
        app.settle(|a| a.active_buffer().unwrap().rope.to_string().contains("int x = valve;"))
            .await
    );
}

// ---- gui-h2: the quick diff peek, the tab tooltip, the find widget, the editor menu ----

use crate::buffer::Buffer;
use crate::mouse_target::{FindPart, PeekPart};
use ratatui::layout::Rect;

/// A one-file app over `text` in a temp dir (`a.txt`), started. The file's path is under the
/// normalized dir, as the app opens files: `test_app` normalizes the root, and macOS's temp dir
/// (`/var/…`) is a link to `/private/var/…`.
fn file_app(text: &str) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let path = crate::workspace::normalize(dir.path()).join("a.txt");
    std::fs::write(&path, text).unwrap();
    let mut app = crate::milestone_tests::test_app(dir.path(), Buffer::open(&path).unwrap());
    app.test_start();
    (dir, app)
}

/// The gutter's peek: its view (title, `-` / `+` rows, the two buttons) beside the change, the
/// targets on its buttons and body, Stage staging and `x` closing it; a marker click opens it.
#[tokio::test(flavor = "multi_thread")]
async fn gui_h_quick_diff_peek_view_and_buttons() {
    use crate::milestone10_tests::{dirs, numbered, open_file_app, repo_with, settle_markers};
    let (_d, root, state) = dirs();
    let original = numbered(40);
    let changed = original.replace("line 2\n", "two\nmore\n");
    repo_with(&root, &[("f.txt", &original)], &[("f.txt", &changed)]);
    let mut app = open_file_app(&root, &state, "f.txt");
    assert!(settle_markers(&mut app).await);

    let f = frame(&mut app);
    assert!(f.popups.peek.is_none());
    let g = f.group(app.groups.active).unwrap();
    // "line 2" is index 2, the change's first row; its marker is the last gutter cell.
    let marker = (
        g.editor.x + f.layouts.get(g.id).expect("a laid-out text tab").grid.gutter_cols as u16 - 1,
        g.editor.y + 2,
    );
    click(&mut app, &f, marker);
    assert_eq!(app.quick_diff.peek.as_ref().map(|p| p.lines.clone()), Some(2..4));

    let f = frame(&mut app);
    let v = f.popups.peek.clone().expect("the peek");
    assert_eq!(v.content.title, " 1 line changed to 2");
    let rows: Vec<(bool, &str)> = v.content.rows.iter().map(|r| (r.added, r.text.as_str())).collect();
    assert_eq!(rows, [(false, "line 2"), (true, "two"), (true, "more")]);
    assert!(!v.content.more);
    assert_eq!(v.line, 3, "the change's last line");
    assert_eq!(v.cell.1, 3, "the anchor's cell in the group's editor");
    // The buttons and the body resolve their own targets (the peek's own element).
    app.mouse_on(
        MouseTarget::QuickDiff(PeekPart::Body),
        MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 1),
    );
    assert!(app.quick_diff.peek.is_some(), "the body takes the click");
    app.mouse_on(
        MouseTarget::QuickDiff(PeekPart::Close),
        MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 1),
    );
    assert!(app.quick_diff.peek.is_none());
    assert!(frame(&mut app).popups.peek.is_none());

    // Stage Change stages the hunk.
    click(&mut app, &f, marker);
    let f = frame(&mut app);
    let _v = f.popups.peek.clone().expect("opened again");
    app.mouse_on(
        MouseTarget::QuickDiff(PeekPart::Stage),
        MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 1),
    );
    assert!(
        app.settle(|a| a.quick_diff.peek.is_none() && a.quick_diff.staging == 0)
            .await
    );
    let staged = crate::git::test_repo::git(&root, &["diff", "--cached", "--no-color"]);
    assert!(staged.contains("+two"), "{staged}");
}

/// The tab tooltip: after the pointer rests on a tab, one row under the bar with the file's
/// path, at the tab's left edge; moving off clears it.
#[tokio::test(flavor = "multi_thread")]
async fn gui_h_tab_tooltip_view_under_the_tab() {
    let (_d, mut app) = file_app("x\n");
    let f = frame(&mut app);
    let g = f.group(app.groups.active).unwrap();
    let tab = g.tab_bar.hit.tabs[0];
    let (bar_y, editor_y) = (g.bar.y, g.editor.y);
    on(
        &mut app,
        &f,
        MouseEventKind::Moved,
        (tab.x0 + 1, bar_y),
        MouseTarget::Tab(g.id, tab.index),
        DragPoint::None,
    );
    assert!(app.tab_tip.deadline().is_some());
    assert!(frame(&mut app).popups.tab_tip.is_none(), "not before the rest");
    app.test_tab_tip_tick(std::time::Instant::now() + std::time::Duration::from_secs(2));
    let f = frame(&mut app);
    let tip = f.popups.tab_tip.clone().expect("the tooltip");
    assert_eq!(tip.text, "a.txt");
    assert_eq!((tip.group, tip.index), (g.id, tab.index), "under its own tab");
    mouse(&mut app, &f, MouseEventKind::Moved, (tab.x0 + 1, editor_y + 2));
    assert!(frame(&mut app).popups.tab_tip.is_none());
}

/// The find widget: its view at the active editor's top right (inputs, toggles with their
/// state, the count, the error row), the editor's rect starting under it, presses on its
/// toggles and inputs.
#[tokio::test(flavor = "multi_thread")]
async fn gui_h_find_widget_view_pad_and_presses() {
    use crate::find::Field;
    let (_d, mut app) = file_app("alpha beta alpha\nsecond\n");
    let before = frame(&mut app);
    assert!(before.find.is_none());
    let area = before.group(app.groups.active).unwrap().editor;

    app.test_execute(Command::OpenFind);
    app.type_text("alpha");
    let f = frame(&mut app);
    let v = f.find.clone().expect("the widget");
    let g = f.group(app.groups.active).unwrap();
    assert_eq!(v.rect.y, area.y);
    assert_eq!(v.rect.x + v.rect.width, area.x + area.width, "at the top right");
    assert_eq!(
        (g.editor.y, g.editor.height),
        (area.y + 1, area.height - 1),
        "pad by its row"
    );
    assert_eq!(v.view.query_text.text, "alpha");
    assert!(v.view.count.contains("of 2"), "{:?}", v.view.count);
    assert_eq!(
        v.view.toggles.iter().map(|t| t.label).collect::<Vec<_>>(),
        ["Aa", "ab", ".*"]
    );
    assert!(v.view.toggles.iter().all(|t| t.key == "find.option"));
    assert!(v.replace.is_none() && v.error.is_none());

    // The box's width pins the query's: one blank, the three two-cell toggles three cells apart,
    // one blank, the 14-cell count and one blank. Independent of `field_w`, so a wrong cell
    // budget shows even though the toggles below are derived from the query's width.
    let width = v.rect.width;
    assert_eq!(v.query.width, width - (1 + 3 * 3 + 1 + 14 + 1), "the query's width");
    assert_eq!(v.count_at, (v.rect.x + width - 15, v.rect.y), "the count's cell");

    // The toggles sit one cell after the query, three cells apart, two wide.
    for (i, _t) in v.view.toggles.iter().enumerate() {
        let r = v.toggles[i];
        assert_eq!(
            (r.x, r.y, r.width, r.height),
            (v.query.x + v.query.width + 1 + 3 * i as u16, v.rect.y, 2, 1),
            "toggle {i}"
        );
    }
    // A press on each toggle flips its own option (and only it); jed-gui's tests press the
    // toggles' and the gaps' pixels.
    let opts = |a: &App| {
        let o = a.find_options;
        [o.case_sensitive, o.whole_word, o.regex]
    };
    for (i, want) in [[true, false, false], [true, true, false], [true, true, true]]
        .iter()
        .enumerate()
    {
        let t = v.toggles[i];
        press_find(&mut app, &f, FindPart::Toggle(i), (t.x + 1, t.y));
        assert_eq!(opts(&app), *want, "a press on toggle {i}");
    }
    for i in [2, 1] {
        let t = v.toggles[i];
        press_find(&mut app, &f, FindPart::Toggle(i), (t.x, t.y));
    }
    assert_eq!(opts(&app), [true, false, false], "a second press turns them off again");
    // A press on the row between them is not a toggle's.
    let gap = v.toggles[0].x + 2;
    press_find(&mut app, &f, FindPart::Row(Field::Find), (gap, v.rect.y));
    assert_eq!(opts(&app), [true, false, false]);
    let f = frame(&mut app);
    assert_eq!(f.find.as_ref().unwrap().view.toggles[0].key, "find.option.active");

    // A press in the query puts the caret at the offset the frontend measured, a drag extends.
    let f = frame(&mut app);
    let q = f.find.as_ref().unwrap().query;
    on(
        &mut app,
        &f,
        MouseEventKind::Down(MouseButton::Left),
        (q.x + 1, q.y),
        find(FindPart::Input(Field::Find, 2)),
        DragPoint::None,
    );
    assert_eq!(app.find.query.cursor, 2);
    assert!(app.find_dragging().is_some(), "the press arms a field drag");
    for kind in [
        MouseEventKind::Drag(MouseButton::Left),
        MouseEventKind::Up(MouseButton::Left),
    ] {
        on(
            &mut app,
            &f,
            kind,
            (q.x + 3, q.y),
            find(FindPart::Input(Field::Find, 4)),
            DragPoint::Field(4),
        );
    }
    assert_eq!(app.find.query.selection(), Some(2..4), "a drag extends the selection");

    // The replace row adds a row of padding; an invalid regex a row with its message.
    app.test_execute(Command::OpenReplace);
    app.test_execute(Command::Find(crate::command::FindCommand::ToggleRegex));
    app.press(KeyCode::Home, KeyModifiers::NONE);
    app.test_execute(Command::OpenFind);
    app.type_text("(");
    let f = frame(&mut app);
    let v = f.find.clone().unwrap();
    assert!(v.error.is_some(), "{v:?}");
    let g = f.group(app.groups.active).unwrap();
    assert_eq!(g.editor.y, area.y + 1 + u16::from(v.replace.is_some()) + 1);
    assert_eq!(v.error.as_ref().unwrap().1, v.rect.y + v.rect.height - 1);
}

/// A right press in the editor's text opens its context menu (the app anchors it at the cell;
/// jed-gui places it at the pixel); on a tab, the tab's menu.
#[tokio::test(flavor = "multi_thread")]
async fn gui_h_right_click_opens_the_editor_menu() {
    let (_d, mut app) = file_app("alpha beta\n");
    let f = frame(&mut app);
    let g = f.group(app.groups.active).unwrap();
    let at = (
        g.editor.x + f.layouts.get(g.id).expect("a laid-out text tab").grid.gutter_cols as u16 + 2,
        g.editor.y,
    );
    let (bar, tab) = ((g.tab_bar.hit.tabs[0].x0 + 1, g.bar.y), MouseTarget::Tab(g.id, 0));
    assert!(app.context_menu_view().is_none());
    mouse(&mut app, &f, MouseEventKind::Down(MouseButton::Right), at);
    let menu = app.context_menu_view().expect("the menu");
    assert_eq!(menu.anchor, (0, 0), "the pixel frontend places its own menu");
    assert!(!menu.rows.is_empty());
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.context_menu_view().is_none());
    on(
        &mut app,
        &f,
        MouseEventKind::Down(MouseButton::Right),
        bar,
        tab,
        DragPoint::None,
    );
    assert!(app.context_menu_view().is_some());
}

/// The hover scrolls by the rows the frontend wraps its lines into (`hover_content`'s
/// `rows_of`): the content is the lines with a row shown, the first one's rows above cut by
/// `skip`, and the scroll clamps to the wrapped rows. (A hover painted over the find widget taking
/// its presses is jed-gui's `gui_overlays_a_hover_over_the_find_widget_takes_its_presses`.)
#[tokio::test(flavor = "multi_thread")]
async fn gui_h_hover_content_scrolls_by_wrapped_rows() {
    let (_d, mut app) = file_app("one\n");
    let text: Vec<String> = ["a", "long", "b", "c"].iter().map(|t| t.to_string()).collect();
    app.demo_hover_text(&text);
    let rows_of = |t: &str, _heading: bool| if t == "long" { 20 } else { 1 };
    let p = app.hover.popup.as_mut().expect("the hover");
    let texts = |c: &crate::popup_rows::HoverContent| -> Vec<String> {
        c.lines
            .iter()
            .map(|l| l.runs.iter().map(|r| r.text.as_str()).collect())
            .collect()
    };
    // 23 rows: "a", then "long" in rows 1..21, then "b" and "c".
    let c = crate::popup_rows::hover_content(p, rows_of);
    assert_eq!((c.rows, c.skip, c.more_above, c.more_below), (14, 0, false, true));
    assert_eq!(texts(&c), ["a", "long"], "runs for the lines shown only");
    p.top = 5;
    let c = crate::popup_rows::hover_content(p, rows_of);
    assert_eq!(
        (c.skip, texts(&c)),
        (4, vec!["long".to_string()]),
        "inside the paragraph"
    );
    assert!(c.more_above && c.more_below);
    p.top = 100;
    let c = crate::popup_rows::hover_content(p, rows_of);
    assert_eq!(p.top, 23 - 14, "clamped to the wrapped rows");
    assert_eq!(
        (c.skip, texts(&c)),
        (8, vec!["long".to_string(), "b".into(), "c".into()])
    );
    assert!(c.more_above && !c.more_below);
}

/// gui-h3: the prompt as `dialog_rows::dialog_view` (lines, buttons with their keys, the field)
/// and the mouse swallowed while it is open.
mod dialog {
    use super::*;
    use crate::app::Prompt;
    use crate::dialog_rows::Tone;

    const AREA: Rect = Rect {
        x: 0,
        y: 0,
        width: 100,
        height: 30,
    };

    #[tokio::test(flavor = "multi_thread")]
    async fn gui_h_a_confirm_dialog_has_buttons_that_stand_for_keys() {
        let (_d, mut app) = file_app("a\n");
        app.prompt = Some(Prompt::ConfirmDelete {
            path: app.workspace.root.join("a.txt"),
            is_dir: false,
        });
        let v = app.dialog_view().unwrap();
        let cells = crate::dialog_rows::dialog_cells(&v, AREA);
        assert!(v.input.is_none());
        assert_eq!(cells.rect.x, (100 - cells.rect.width) / 2, "centred in the window");
        let last = v.lines.last().unwrap();
        assert!(last.centered);
        let keys: Vec<_> = last
            .buttons()
            .filter(|p| p.tone == Tone::Key)
            .map(|p| p.press)
            .collect();
        assert_eq!(keys, [Some(KeyCode::Char('T')), Some(KeyCode::Char('C'))]);
        // The label after a key hint is part of the button.
        let labels: Vec<_> = last
            .pieces
            .iter()
            .filter(|p| p.tone == Tone::Plain && p.press.is_some())
            .map(|p| (p.text.as_str(), p.press))
            .collect();
        assert_eq!(
            labels,
            [("rash", Some(KeyCode::Char('T'))), ("ancel", Some(KeyCode::Char('C')))]
        );
        assert!(v.lines.iter().any(|l| l.text().contains("to the Trash?")));

        // Pressing a button is the key: Cancel closes the prompt.
        app.dialog_press(KeyCode::Char('C'));
        assert!(app.prompt.is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn gui_h_the_trust_dialog_cuts_its_command_list() {
        let (_d, mut app) = file_app("a\n");
        let commands = (0..15).map(|i| format!("cmd {i}")).collect();
        app.prompt = Some(Prompt::Trust { commands });
        let v = crate::dialog_rows::dialog_view(&app, app.prompt.as_ref().unwrap());
        let cells = crate::dialog_rows::dialog_cells(&v, AREA);
        let shown = v.lines.iter().filter(|l| l.text().starts_with("   cmd ")).count();
        assert_eq!(shown, 12);
        assert!(v.lines.iter().any(|l| l.text() == "   …and 3 more"));
        assert_eq!(cells.rect.height as usize, v.lines.len() + 3);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn gui_h_an_input_dialog_shows_its_field_and_error() {
        let (_d, mut app) = file_app("a\n");
        app.test_execute(Command::SaveAs);
        let Some(Prompt::Input(input)) = &mut app.prompt else {
            panic!("Save As asks for a name")
        };
        input.field = crate::field::TextField::new("new.txt".into());
        input.error = Some("A file with that name exists");
        let v = app.dialog_view().unwrap();
        let cells = crate::dialog_rows::dialog_cells(&v, AREA);
        let field = v.input.as_ref().expect("the field");
        assert_eq!(field.field.text, "new.txt");
        assert_eq!(cells.input.unwrap().y, cells.rect.y + 1 + field.row as u16);
        assert_eq!(cells.input.unwrap().width, cells.rect.width - 2);
        assert_eq!(field.cursor_col(), 1 + "new.txt".len());
        let err = &v.lines[field.row + 1];
        assert_eq!(err.pieces[0].tone, Tone::Error);
        assert!(err.text().contains("exists"));
        let enter = v.lines.last().unwrap().buttons().next().unwrap();
        assert_eq!(enter.press, Some(KeyCode::Enter));

        // The Esc button closes the prompt without saving anything.
        let esc = v
            .lines
            .last()
            .unwrap()
            .buttons()
            .find(|p| p.text == "[Esc]")
            .unwrap()
            .press;
        assert_eq!(esc, Some(KeyCode::Esc));
        app.dialog_press(KeyCode::Esc);
        assert!(app.prompt.is_none(), "Esc closed the name prompt");
        assert!(!_d.path().join("new.txt").exists());
        app.test_execute(Command::SaveAs);
        let Some(Prompt::Input(input)) = &mut app.prompt else {
            panic!()
        };
        input.field = crate::field::TextField::new("new.txt".into());

        // A press in the field places the caret, and typing goes through the key path.
        app.dialog_field_press(3, 1, false);
        app.ime_type("X");
        let Some(Prompt::Input(i)) = &app.prompt else { panic!() };
        assert_eq!(i.field.text, "newX.txt");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn gui_h_the_mouse_does_nothing_while_a_prompt_is_open() {
        let (_d, mut app) = file_app(&"alpha beta\n".repeat(200));
        let f = frame(&mut app);
        let g = f.group(app.groups.active).unwrap();
        let at = (
            g.editor.x + f.layouts.get(g.id).expect("a laid-out text tab").grid.gutter_cols as u16 + 3,
            g.editor.y,
        );
        // A selection drag begun before the prompt opened does not go on under it.
        mouse(&mut app, &f, MouseEventKind::Down(MouseButton::Left), at);
        app.prompt = Some(Prompt::RestoreBackups);
        let before = *app.group().active_tab().unwrap().view.selections.primary();
        mouse(
            &mut app,
            &f,
            MouseEventKind::Drag(MouseButton::Left),
            (at.0 + 5, at.1 + 3),
        );
        mouse(
            &mut app,
            &f,
            MouseEventKind::Up(MouseButton::Left),
            (at.0 + 5, at.1 + 3),
        );
        assert_eq!(app.group().active_tab().unwrap().view.selections.primary(), &before);
        click(&mut app, &f, at);
        mouse(&mut app, &f, MouseEventKind::ScrollDown, at);
        assert_eq!(
            app.group().active_tab().unwrap().view.top_line(),
            0,
            "the wheel did not scroll"
        );
        // An activity bar icon would switch the side view.
        let (visible, panel) = (app.ui.side_visible, app.ui.side_panel);
        let other = if panel == crate::layout::SidePanel::Search {
            crate::layout::SidePanel::Tools
        } else {
            crate::layout::SidePanel::Search
        };
        app.side_mouse(
            MouseTarget::Icon(other),
            Default::default(),
            MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 0),
        );
        assert_eq!((app.ui.side_visible, app.ui.side_panel), (visible, panel));
        assert!(app.prompt.is_some());
        assert_eq!(app.group().active_tab().unwrap().view.selections.primary(), &before);
    }
}

/// Once the view scrolls, the find widget floats over the text: the editor's rect is not padded
/// by its row, and the widget is still built.
#[tokio::test(flavor = "multi_thread")]
async fn gui_h_find_widget_floats_over_a_scrolled_view() {
    let text: String = (0..80).map(|i| format!("line {i}\n")).collect();
    let (_d, mut app) = file_app(&text);
    app.test_execute(Command::OpenFind);
    let f = frame(&mut app);
    let area = f.group(app.groups.active).unwrap().editor;
    assert!(f.find.is_some());
    assert_eq!(area.y, 2, "at the top the text starts under the widget's row");
    mouse(&mut app, &f, MouseEventKind::ScrollDown, (area.x + 10, area.y + 3));
    mouse(&mut app, &f, MouseEventKind::ScrollDown, (area.x + 10, area.y + 3));
    assert!(
        app.group().active_tab().unwrap().view.top_line() > 0,
        "the wheel scrolled"
    );
    let f = frame(&mut app);
    assert!(f.find.is_some(), "the widget stays");
    let g = f.group(app.groups.active).unwrap();
    assert_eq!(g.editor.y, area.y - 1, "no pad: the widget floats over the text");
}

// ---- gui-h4: the palette, the cheat sheet and the Keyboard Shortcuts view ----

mod overlays {
    use super::*;
    use crate::app::SidePoint;
    use crate::layout::ScrollTarget;
    use crate::mouse_target::{OverlayPart, PalettePart};
    use crate::overlay_rows::CheatLine;

    /// A Keyboard Shortcuts list of this many rows, this many cells wide (what a 90 x 20 box
    /// holds inside its border, below the search and blank rows, left of the bar's column).
    const KEYS_ROWS: usize = 16;
    const KEYS_WIDTH: u16 = 87;

    fn point(app: &mut App, target: MouseTarget, kind: MouseEventKind) {
        app.overlay_pointer(target, SidePoint::default(), MouseAction::new(kind.into(), 0));
    }

    fn down(app: &mut App, target: MouseTarget) {
        point(app, target, MouseEventKind::Down(MouseButton::Left));
    }

    /// The palette's view: where it sits, its rows' match runs and bindings; the wheel scrolls
    /// it, a row press runs it, a press outside closes it.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_h_palette_view_and_targets() {
        let (_d, mut app) = file_app("one\n");
        app.test_execute(Command::ShowCommands);
        let v = app.palette_view(crate::overlay_rows::PALETTE_ROWS).expect("open");
        assert_eq!(v.rows.len(), 14, "at most 14 rows");
        assert!(v.rows.iter().any(|r| r.keys.is_some()), "bindings are shown");
        assert_eq!(v.rows.iter().filter(|r| r.selected).count(), 1);

        // The wheel scrolls the list (more than a page for an empty query).
        let inside = MouseTarget::Palette(PalettePart::Inside);
        point(&mut app, inside.clone(), MouseEventKind::ScrollDown);
        assert!(app.palette.as_ref().unwrap().scroll > 0);
        let v = app.palette_view(crate::overlay_rows::PALETTE_ROWS).unwrap();
        assert_eq!(v.rows[0].index, app.palette.as_ref().unwrap().scroll);
        point(&mut app, inside, MouseEventKind::ScrollUp);
        assert_eq!(app.palette.as_ref().unwrap().scroll, 0);

        // Typing narrows it and marks the matched chars.
        app.type_text("Keyboard Cheat");
        let v = app.palette_view(crate::overlay_rows::PALETTE_ROWS).unwrap();
        assert_eq!(v.field.text, ">Keyboard Cheat");
        let label =
            |r: &crate::overlay_rows::PaletteRowView| r.label.iter().map(|x| x.text.as_str()).collect::<String>();
        let row = v
            .rows
            .iter()
            .find(|r| label(r).contains("Cheat"))
            .expect("the command is listed");
        assert!(row.label.iter().any(|r| r.hit), "matched chars are runs: {row:?}");

        // A row press accepts it.
        down(&mut app, MouseTarget::Palette(PalettePart::Row(row.index)));
        assert!(app.palette.is_none());
        assert!(app.cheat_sheet.is_some(), "the picked command ran");

        // A press outside closes the palette.
        app.cheat_sheet = None;
        app.test_execute(Command::ShowCommands);
        down(&mut app, MouseTarget::Palette(PalettePart::Outside));
        assert!(app.palette.is_none());
    }

    /// The palette's input: a press puts the caret at the offset, a drag selects, the release
    /// ends it.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_h_palette_input_press_and_drag() {
        let (_d, mut app) = file_app("one\n");
        app.test_execute(Command::ShowCommands);
        app.type_text("hello");
        down(&mut app, MouseTarget::Palette(PalettePart::Input(2)));
        assert_eq!(app.palette.as_ref().unwrap().field.cursor, 2);
        assert!(app.overlay_dragging());
        let drag = MouseAction::new(MouseEventKind::Drag(MouseButton::Left).into(), 0);
        app.overlay_pointer(
            MouseTarget::Palette(PalettePart::Inside),
            SidePoint {
                field: 5,
                ..Default::default()
            },
            drag,
        );
        assert_eq!(app.palette.as_ref().unwrap().field.selection(), Some(2..5));
        point(
            &mut app,
            MouseTarget::Palette(PalettePart::Inside),
            MouseEventKind::Up(MouseButton::Left),
        );
        assert!(!app.overlay_dragging());
    }

    /// An open overlay takes the mouse before the workspace and the side panel.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_h_overlays_swallow_the_workspace_mouse() {
        let (_d, mut app) = file_app("one two\n");
        app.test_execute(Command::CheatSheet);
        let f = frame(&mut app);
        let g = f.group(app.groups.active).unwrap();
        let at = (
            g.editor.x + f.layouts.get(g.id).expect("a laid-out text tab").grid.gutter_cols as u16 + 4,
            g.editor.y,
        );
        click(&mut app, &f, at);
        assert_eq!(
            app.group().active_tab().unwrap().view.selections.primary().head,
            crate::buffer::pos::ByteIdx(0)
        );
        assert!(app.cheat_sheet.is_some(), "only the overlay's own events close it");
        let panel = app.ui.side_panel;
        app.side_mouse(
            MouseTarget::Icon(crate::layout::SidePanel::Search),
            Default::default(),
            MouseAction::new(MouseEventKind::Down(MouseButton::Left).into(), 0),
        );
        assert_eq!(app.ui.side_panel, panel);
    }

    /// The cheat sheet: its box inside the area, its columns' visible lines from the scroll, the
    /// wheel and the bar scroll it, a press outside closes it.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_h_cheat_sheet_view_scroll_and_close() {
        let (_d, mut app) = file_app("one\n");
        app.test_execute(Command::CheatSheet);
        // A wide, tall area holds every column; a short one shows fewer lines from the scroll.
        let v = app.cheat_sheet_view(24, 30).expect("open");
        assert!(
            v.columns
                .iter()
                .any(|c| c.lines.iter().any(|l| matches!(l, CheatLine::Header(_))))
        );
        let rows = app.cheat_sheet.as_ref().unwrap().rows;
        let v = app.cheat_sheet_view(24, 8).unwrap();
        assert_eq!(
            app.cheat_sheet.as_ref().unwrap().rows,
            rows,
            "the columns still hold every row"
        );
        let visible = v.columns.iter().map(|c| c.lines.len()).max().unwrap_or(0);
        assert!(visible <= 8, "fitted to the short area");
        let inside = MouseTarget::CheatSheet(OverlayPart::Inside);
        point(&mut app, inside, MouseEventKind::ScrollDown);
        let top = app.cheat_sheet.as_ref().unwrap().top;
        assert!(top > 0, "the wheel scrolled the short sheet");
        let moved = app.cheat_sheet_view(24, 8).unwrap();
        assert_ne!(moved.columns, v.columns, "the visible lines follow the scroll");
        // The bar: a thumb exists and a press below it pages down (pixel units).
        let len = visible as u16 * 16;
        let bar = app.side_bar(ScrollTarget::CheatSheet, len).expect("a thumb");
        let at = app.side_bar_point(ScrollTarget::CheatSheet, len - 1, len).unwrap();
        assert!(bar.len > 0 && at.thumb == Some(false));
        down(&mut app, MouseTarget::CheatSheet(OverlayPart::Bar(at)));
        assert!(
            app.cheat_sheet.as_ref().unwrap().top > top,
            "a press below the thumb pages"
        );
        down(&mut app, MouseTarget::CheatSheet(OverlayPart::Outside));
        assert!(app.cheat_sheet.is_none());
    }

    /// The Keyboard Shortcuts view: its rows and columns, the record hint's state, a row press
    /// selects, the wheel scrolls, a press outside closes.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_h_keyboard_shortcuts_view_rows_and_targets() {
        let (_d, mut app) = file_app("one\n");
        app.test_execute(Command::KeyboardShortcuts);
        let v = app.keys_pane(KEYS_ROWS).expect("open");
        assert!(!v.record && v.query.is_empty());
        assert_eq!(v.rows.len(), KEYS_ROWS);
        let columns = crate::overlay_rows::keys_columns(app.keys.as_ref().unwrap(), KEYS_WIDTH);
        assert!(columns.title_w > 0 && columns.key_w > 0);
        assert_eq!(v.rows.iter().filter(|r| r.selected).count(), 1);

        let row = v.rows[3].index;
        point(
            &mut app,
            MouseTarget::Keys(OverlayPart::Row(row)),
            MouseEventKind::Down(MouseButton::Left),
        );
        assert_eq!(app.keys.as_ref().unwrap().selected, row);
        point(
            &mut app,
            MouseTarget::Keys(OverlayPart::Inside),
            MouseEventKind::ScrollDown,
        );
        assert!(app.keys.as_ref().unwrap().top > 0);
        let v2 = app.keys_pane(KEYS_ROWS).unwrap();
        assert_eq!(v2.rows[0].index, app.keys.as_ref().unwrap().top);

        app.keys.as_mut().unwrap().record = true;
        assert!(app.keys_pane(KEYS_ROWS).unwrap().record);
        app.keys.as_mut().unwrap().record = false;

        down(&mut app, MouseTarget::Keys(OverlayPart::Outside));
        assert!(app.keys.is_none());
    }
    /// A prompt over an open palette takes the mouse first: a row press does nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_h_a_prompt_over_the_palette_takes_the_mouse() {
        let (_d, mut app) = file_app("one\n");
        app.test_execute(Command::ShowCommands);
        app.prompt = Some(crate::app::Prompt::ConfirmDelete {
            path: app.workspace.root.join("a.txt"),
            is_dir: false,
        });
        let before = app.palette.as_ref().unwrap().selected;
        down(&mut app, MouseTarget::Palette(PalettePart::Row(before + 2)));
        assert!(app.palette.is_some(), "the press didn't run a row");
        assert_eq!(app.palette.as_ref().unwrap().selected, before);
        down(&mut app, MouseTarget::Palette(PalettePart::Outside));
        assert!(app.palette.is_some(), "nor close it");
    }

    /// The key column is capped at a third of the width; the title follows it.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_h_keys_columns_cap_the_key_column() {
        let (_d, mut app) = file_app("one\n");
        app.test_execute(Command::KeyboardShortcuts);
        app.keys.as_mut().unwrap().all[0].key = "K".repeat(80);
        let _v = app.keys_pane(KEYS_ROWS).unwrap();
        let cols = crate::overlay_rows::keys_columns(app.keys.as_ref().unwrap(), KEYS_WIDTH);
        assert_eq!(cols.key_w, usize::from(KEYS_WIDTH) / 3);
        assert_eq!(usize::from(cols.title_x), 1 + cols.key_w + 2);
    }

    /// A drag of the Keyboard Shortcuts view's scroll thumb scrolls the list.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_h_the_keys_thumb_drag_scrolls() {
        let (_d, mut app) = file_app("one\n");
        app.test_execute(Command::KeyboardShortcuts);
        let _v = app.keys_pane(KEYS_ROWS).unwrap();
        let len = KEYS_ROWS as u16 * 16;
        let bar = app.side_bar(ScrollTarget::Keys, len).expect("a thumb");
        let at = app.side_bar_point(ScrollTarget::Keys, bar.start + 1, len).unwrap();
        assert_eq!(at.thumb, Some(true));
        down(&mut app, MouseTarget::Keys(OverlayPart::Bar(at)));
        assert!(app.overlay_dragging());
        let to = SidePoint {
            bar_along: i32::from(len - 1),
            bar_len: len,
            ..SidePoint::default()
        };
        app.overlay_pointer(
            MouseTarget::Keys(OverlayPart::Inside),
            to,
            MouseAction::new(MouseEventKind::Drag(MouseButton::Left).into(), 0),
        );
        assert!(app.keys.as_ref().unwrap().top > 0, "the drag moved the list");
        app.overlay_pointer(
            MouseTarget::Keys(OverlayPart::Inside),
            to,
            MouseAction::new(MouseEventKind::Up(MouseButton::Left).into(), 0),
        );
        assert!(!app.overlay_dragging());
    }
}
