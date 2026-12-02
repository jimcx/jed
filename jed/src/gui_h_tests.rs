//! gui-h1, jed's half: the editor popups jed-gui draws natively, as neutral views in window cells
//! (`App::fill_popups` into `WorkspaceFrame::popups`: the hover, the completion list, the code
//! action list and the lightbulb, from `popup_rows`, placed with `popup_place` in the group's
//! editor area) and the pointer on them as `MouseTarget`s through `workspace_target` /
//! `workspace_mouse`. Covers the "done when" of the popups: the hover's rows (the diagnostic's
//! icon and source, the Quick Fix link, scrolling with the wheel), the completion list (kind
//! icons, matched chars, the selected row's detail, scrolling, a click accepts) and code actions
//! (the list, the lightbulb in the gutter and its click). jed-gui's `gui_h_*` tests cover the
//! painting.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
use serde_json::{Value, json};

use crate::app::{App, GroupContent, GroupLayouts, WorkspaceFrame};
use crate::command::Command;
use crate::fixes_tests::{actions_app, at, workspace_edit};
use crate::hover::{Kind, Line};
use crate::lsp::fake::FakeOptions;
use crate::milestone9_tests::{lsp_project, put_cursor, show_hover};
use crate::mouse_target::{MouseAction, MouseTarget, Special};
use crate::popup_rows::HoverRow;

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

impl std::ops::DerefMut for Drawn {
    fn deref_mut(&mut self) -> &mut WorkspaceFrame {
        &mut self.frame
    }
}

/// The workspace laid out in 100 x 30 cells as jed-gui does (each text group's hit data from
/// `group_layout`), with the popups built.
fn frame(app: &mut App) -> Drawn {
    let mut f = app.workspace_frame(100, 30);
    let mut layouts = GroupLayouts::default();
    for g in &f.groups {
        if g.content == GroupContent::Text
            && let Some(l) = app.group_layout(g.id, usize::from(g.editor.width), usize::from(g.editor.height))
        {
            layouts.push(l.hit);
        }
    }
    app.fill_popups(&mut f, &layouts);
    Drawn { frame: f, layouts }
}

fn mouse_field(
    app: &mut App,
    f: &WorkspaceFrame,
    layouts: &GroupLayouts,
    kind: MouseEventKind,
    (x, y): (u16, u16),
    field_at: Option<usize>,
) {
    app.workspace_mouse(
        f,
        layouts,
        field_at,
        i32::from(x),
        i32::from(y),
        MouseAction::new(kind.into(), 0),
    );
}

fn mouse(app: &mut App, f: &WorkspaceFrame, layouts: &GroupLayouts, kind: MouseEventKind, at: (u16, u16)) {
    mouse_field(app, f, layouts, kind, at, None);
}

fn click(app: &mut App, f: &WorkspaceFrame, layouts: &GroupLayouts, at: (u16, u16)) {
    mouse(app, f, layouts, MouseEventKind::Down(MouseButton::Left), at);
    mouse(app, f, layouts, MouseEventKind::Up(MouseButton::Left), at);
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
    assert_eq!(v.rows.len(), 3);
    assert_eq!(v.rect.y, g.editor.y + 2, "just below the cursor's line");
    assert_eq!(
        v.inner.x + 2,
        g.editor.x + f.layouts.get(g.id).expect("a laid-out text tab").grid.gutter_cols as u16 + 4,
        "labels under the word"
    );
    let hit = "editorSuggestWidget.highlightForeground";
    let first = &v.rows[0];
    assert!(first.selected && !v.rows[1].selected);
    assert_eq!(first.mark.as_ref().unwrap().text, "d");
    assert_eq!(first.mark.as_ref().unwrap().key, Some("symbolIcon.variableForeground"));
    assert_eq!(first.runs.len(), 2);
    assert_eq!((first.runs[0].text.as_str(), first.runs[0].key), ("al", Some(hit)));
    assert_eq!((first.runs[1].text.as_str(), first.runs[1].key), ("pha", None));
    assert_eq!(first.detail.as_ref().unwrap().text, "int alpha");
    assert!(
        v.rows[1].detail.is_none() && v.rows[2].detail.is_none(),
        "detail on the selected row only"
    );
    assert_eq!(v.rows[1].mark.as_ref().unwrap().text, "f");

    // The pointer: a row under it, the border and what's outside it.
    let second = (v.inner.x + 3, v.inner.y + 1);
    assert_eq!(
        app.workspace_target(&f, &f.layouts, None, second.0.into(), second.1.into()),
        MouseTarget::Completion { row: Some(1) }
    );
    assert_eq!(
        app.workspace_target(&f, &f.layouts, None, v.rect.x.into(), v.rect.y.into()),
        MouseTarget::Completion { row: None },
        "the border is the popup's but no row"
    );
    assert_eq!(
        app.workspace_target(&f, &f.layouts, None, v.rect.x.into(), v.inner.y.into()),
        MouseTarget::Completion { row: None },
        "nor is a side border cell beside a row"
    );
    click(&mut app, &f, &f.layouts, second);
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
    assert_eq!((v.rows.len(), v.top, v.more_above, v.more_below), (12, 0, false, true));
    let inside = (v.inner.x + 2, v.inner.y + 2);
    mouse(&mut app, &f, &f.layouts, MouseEventKind::ScrollDown, inside);
    let f = frame(&mut app);
    let v = f.popups.completion.clone().unwrap();
    assert!(v.top > 0 && v.more_above, "scrolled: top {}", v.top);
    assert_eq!(v.rows[0].runs[0].text, format!("item{:02}", v.top));
    let elsewhere = f.group(app.groups.active).unwrap().editor;
    mouse(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::ScrollDown,
        (elsewhere.x, elsewhere.y),
    );
    assert!(app.completion.popup.is_none(), "the wheel elsewhere closes it");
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
        .rows
        .iter()
        .map(|r| match r {
            HoverRow::Rule => "---".to_string(),
            HoverRow::Text(runs) => runs.iter().map(|r| r.text.as_str()).collect(),
        })
        .collect();
    assert!(texts[0].contains("undeclared identifier"), "{texts:?}");
    let icon = match &v.rows[0] {
        HoverRow::Text(runs) => runs[0].key,
        HoverRow::Rule => None,
    };
    assert!(
        icon.is_some_and(|k| k.starts_with("problems")),
        "the severity's icon colour: {icon:?}"
    );
    assert!(
        v.rows.iter().any(
            |r| matches!(r, HoverRow::Text(runs) if runs.iter().any(|r| r.key == Some("editorHoverWidget.source")))
        ),
        "the source row"
    );
    assert_eq!(texts.last().unwrap(), "Quick Fix…");
    let link = v.link.expect("the link row");
    let y = v.inner.y + link as u16;
    assert_eq!(
        app.workspace_target(&f, &f.layouts, None, (v.inner.x + 2).into(), y.into()),
        MouseTarget::Hover { link: true }
    );
    assert_eq!(
        app.workspace_target(&f, &f.layouts, None, (v.inner.x + 2).into(), v.inner.y.into()),
        MouseTarget::Hover { link: false }
    );
    click(&mut app, &f, &f.layouts, (v.inner.x + 2, y));
    assert!(app.hover.popup.is_none());
    assert!(app.settle(|a| a.code_actions.popup.is_some()).await, "the fixes opened");

    // A long hover: wrapped rows past the maximum height scroll.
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
    assert_eq!(v.rows.len(), crate::hover::MAX_HEIGHT);
    assert!(!v.more_above && v.more_below);
    mouse(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::ScrollDown,
        (v.inner.x + 2, v.inner.y + 1),
    );
    let f = frame(&mut app);
    let v = f.popups.hover.clone().unwrap();
    assert!(v.more_above && app.hover.popup.as_ref().unwrap().top > 0);
    let HoverRow::Text(runs) = &v.rows[0] else {
        panic!("text row");
    };
    assert_eq!(
        runs[0].text,
        format!("line number {}", app.hover.popup.as_ref().unwrap().top)
    );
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
    assert_eq!((rect.x, rect.width, rect.height), (g.editor.x, 2, 1));
    assert_eq!(rect.y, g.editor.y + 5, "on the cursor's line");
    let target = app.workspace_target(&f, &f.layouts, None, rect.x.into(), rect.y.into());
    let MouseTarget::Editor(hit) = target else {
        panic!("{target:?}")
    };
    assert_eq!(hit.special, Special::Bulb(g.id));
    click(&mut app, &f, &f.layouts, (rect.x, rect.y));
    assert!(app.settle(|a| a.code_actions.popup.is_some()).await, "the list opened");

    let f = frame(&mut app);
    let v = f.popups.code_actions.clone().expect("the list");
    assert_eq!(v.rows.len(), 2);
    assert_eq!(v.rows[0].mark.as_ref().unwrap().text, "★");
    assert!(v.rows[0].selected);
    assert_eq!(v.rows[1].runs[0].key, Some("editorActionList.disabledForeground"));
    assert!(v.rows[1].runs[0].text.contains("(no)"));
    assert_eq!(
        app.workspace_target(&f, &f.layouts, None, (v.inner.x + 3).into(), (v.inner.y).into()),
        MouseTarget::CodeActions { row: Some(0) }
    );
    click(&mut app, &f, &f.layouts, (v.inner.x + 3, v.inner.y));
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

/// A one-file app over `text` in a temp dir (`a.txt`), started.
fn file_app(text: &str) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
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
    let editor_y = g.editor.y;
    click(&mut app, &f, &f.layouts, marker);
    assert_eq!(app.quick_diff.peek.as_ref().map(|p| p.lines.clone()), Some(2..4));

    let f = frame(&mut app);
    let v = f.popups.peek.clone().expect("the peek");
    assert_eq!(v.title, " 1 line changed to 2");
    let rows: Vec<(bool, &str)> = v.rows.iter().map(|r| (r.added, r.text.as_str())).collect();
    assert_eq!(rows, [(false, "line 2"), (true, "two"), (true, "more")]);
    assert!(!v.more);
    assert_eq!(v.rect.y, editor_y + 4, "just below the change's last line");
    assert_eq!(v.stage.y, v.inner.y);
    assert_eq!(v.close.x + v.close.width, v.inner.x + v.inner.width);
    let target = |app: &mut App, r: Rect| app.workspace_target(&f, &f.layouts, None, (r.x + 1).into(), r.y.into());
    assert_eq!(target(&mut app, v.stage), MouseTarget::QuickDiff(PeekPart::Stage));
    assert_eq!(target(&mut app, v.close), MouseTarget::QuickDiff(PeekPart::Close));
    let body = Rect::new(v.inner.x + 5, v.inner.y + 1, 1, 1);
    assert_eq!(target(&mut app, body), MouseTarget::QuickDiff(PeekPart::Body));
    click(&mut app, &f, &f.layouts, (body.x, body.y));
    assert!(app.quick_diff.peek.is_some(), "the body takes the click");

    click(&mut app, &f, &f.layouts, (v.close.x + 1, v.close.y));
    assert!(app.quick_diff.peek.is_none());
    assert!(frame(&mut app).popups.peek.is_none());

    // Stage Change stages the hunk.
    click(&mut app, &f, &f.layouts, marker);
    let f = frame(&mut app);
    let v = f.popups.peek.clone().expect("opened again");
    click(&mut app, &f, &f.layouts, (v.stage.x + 1, v.stage.y));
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
    mouse(&mut app, &f, &f.layouts, MouseEventKind::Moved, (tab.x0 + 1, bar_y));
    assert!(app.tab_tip.deadline().is_some());
    assert!(frame(&mut app).popups.tab_tip.is_none(), "not before the rest");
    app.test_tab_tip_tick(std::time::Instant::now() + std::time::Duration::from_secs(2));
    let f = frame(&mut app);
    let (rect, text) = f.popups.tab_tip.clone().expect("the tooltip");
    assert_eq!(text, "a.txt");
    assert_eq!((rect.x, rect.y, rect.height), (tab.x0, bar_y + 1, 1));
    assert_eq!(rect.width as usize, text.len() + 2);
    mouse(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::Moved,
        (tab.x0 + 1, editor_y + 2),
    );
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
    assert_eq!(v.query_text.text, "alpha");
    assert!(v.count.contains("of 2"), "{:?}", v.count);
    assert_eq!(
        v.toggles.iter().map(|t| t.label).collect::<Vec<_>>(),
        ["Aa", "ab", ".*"]
    );
    assert!(v.toggles.iter().all(|t| t.key == "find.option"));
    assert!(v.replace.is_none() && v.error.is_none());

    // The toggles sit one cell after the query, three cells apart, two wide.
    for (i, t) in v.toggles.iter().enumerate() {
        let r = t.rect;
        assert_eq!(
            (r.x, r.y, r.width, r.height),
            (v.query.x + v.query.width + 1 + 3 * i as u16, v.rect.y, 2, 1),
            "toggle {i}"
        );
    }
    // A press on each toggle's cells flips its own option (and only it).
    let opts = |a: &App| {
        let o = a.find_options;
        [o.case_sensitive, o.whole_word, o.regex]
    };
    for (i, want) in [[true, false, false], [true, true, false], [true, true, true]]
        .iter()
        .enumerate()
    {
        let t = v.toggles[i].rect;
        click(&mut app, &f, &f.layouts, (t.x + 1, t.y));
        assert_eq!(opts(&app), *want, "a press on toggle {i}'s last cell");
    }
    for i in [2, 1] {
        let t = v.toggles[i].rect;
        click(&mut app, &f, &f.layouts, (t.x, t.y));
    }
    assert_eq!(opts(&app), [true, false, false], "the first cells turn them off again");
    // The gaps between toggles are the row, not a toggle.
    let gap = v.toggles[0].rect.x + 2;
    click(&mut app, &f, &f.layouts, (gap, v.rect.y));
    assert_eq!(opts(&app), [true, false, false]);
    let f = frame(&mut app);
    assert_eq!(f.find.as_ref().unwrap().toggles[0].key, "find.option.active");

    // A press in the query puts the caret at the offset the frontend measured, a drag extends.
    let f = frame(&mut app);
    let q = f.find.as_ref().unwrap().query;
    let MouseTarget::Find { part, .. } = app.workspace_target(&f, &f.layouts, Some(2), (q.x + 1).into(), q.y.into())
    else {
        panic!("a find target")
    };
    assert_eq!(part, FindPart::Input(Field::Find, 2));
    mouse_field(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::Down(MouseButton::Left),
        (q.x + 1, q.y),
        Some(2),
    );
    assert_eq!(app.find.query.cursor, 2);
    mouse_field(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::Drag(MouseButton::Left),
        (q.x + 3, q.y),
        Some(4),
    );
    mouse_field(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::Up(MouseButton::Left),
        (q.x + 3, q.y),
        Some(4),
    );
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
    let bar = (g.tab_bar.hit.tabs[0].x0 + 1, g.bar.y);
    assert!(app.context_menu_view().is_none());
    mouse(&mut app, &f, &f.layouts, MouseEventKind::Down(MouseButton::Right), at);
    let menu = app.context_menu_view().expect("the menu");
    assert_eq!(menu.anchor, at);
    assert!(!menu.rows.is_empty());
    app.press(KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.context_menu_view().is_none());
    mouse(&mut app, &f, &f.layouts, MouseEventKind::Down(MouseButton::Right), bar);
    assert!(app.context_menu_view().is_some_and(|m| m.anchor == (bar.0, bar.1 + 1)));
}

/// A popup over the find widget's cells takes the press, not the widget.
#[tokio::test(flavor = "multi_thread")]
async fn gui_h_a_popup_over_the_find_widget_takes_its_presses() {
    let (_d, mut app) = file_app("alpha beta alpha\n");
    app.test_execute(Command::OpenFind);
    app.demo_hover(2);
    let mut f = frame(&mut app);
    let v = f.find.clone().expect("the widget");
    let t = v.toggles[0].rect;
    assert!(
        matches!(
            app.workspace_target(&f, &f.layouts, None, t.x.into(), t.y.into()),
            MouseTarget::Find { .. }
        ),
        "without a popup the widget is hit"
    );
    let mut hover = f.popups.hover.clone().expect("the hover");
    hover.rect = v.rect;
    hover.inner = v.rect;
    f.popups.hover = Some(hover);
    assert!(
        matches!(
            app.workspace_target(&f, &f.layouts, None, t.x.into(), t.y.into()),
            MouseTarget::Hover { .. }
        ),
        "the popup over the widget wins"
    );
    mouse(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::Down(MouseButton::Left),
        (t.x, t.y),
    );
    assert!(!app.find_options.case_sensitive, "the toggle was not pressed");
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
        let v = app.dialog_view(100, 30).unwrap();
        assert!(v.input.is_none());
        assert_eq!(v.rect.x, (100 - v.rect.width) / 2, "centred in the window");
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
        let v = crate::dialog_rows::dialog_view(&app, app.prompt.as_ref().unwrap(), AREA);
        let shown = v.lines.iter().filter(|l| l.text().starts_with("   cmd ")).count();
        assert_eq!(shown, 12);
        assert!(v.lines.iter().any(|l| l.text() == "   …and 3 more"));
        assert_eq!(v.rect.height as usize, v.lines.len() + 3);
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
        let v = app.dialog_view(100, 30).unwrap();
        let field = v.input.as_ref().expect("the field");
        assert_eq!(field.field.text, "new.txt");
        assert_eq!(field.rect.y, v.rect.y + 1 + field.row as u16);
        assert_eq!(field.rect.width, v.rect.width - 2);
        assert_eq!(field.cursor_col, 1 + "new.txt".len());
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
        mouse(&mut app, &f, &f.layouts, MouseEventKind::Down(MouseButton::Left), at);
        app.prompt = Some(Prompt::RestoreBackups);
        let before = *app.group().active_tab().unwrap().view.selections.primary();
        mouse(
            &mut app,
            &f,
            &f.layouts,
            MouseEventKind::Drag(MouseButton::Left),
            (at.0 + 5, at.1 + 3),
        );
        mouse(
            &mut app,
            &f,
            &f.layouts,
            MouseEventKind::Up(MouseButton::Left),
            (at.0 + 5, at.1 + 3),
        );
        assert_eq!(app.group().active_tab().unwrap().view.selections.primary(), &before);
        click(&mut app, &f, &f.layouts, at);
        mouse(&mut app, &f, &f.layouts, MouseEventKind::ScrollDown, at);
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
    mouse(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::ScrollDown,
        (area.x + 10, area.y + 3),
    );
    mouse(
        &mut app,
        &f,
        &f.layouts,
        MouseEventKind::ScrollDown,
        (area.x + 10, area.y + 3),
    );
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
        let area = Rect::new(0, 0, 100, 30);
        let v = app.palette_view(area).expect("open");
        assert_eq!((v.rect.x, v.rect.y, v.rect.width), (20, 1, 60));
        assert_eq!(v.rows.len(), 14, "at most 14 rows");
        assert!(v.rows.iter().any(|r| r.keys.is_some()), "bindings are shown");
        assert_eq!(v.rows.iter().filter(|r| r.selected).count(), 1);

        // The wheel scrolls the list (more than a page for an empty query).
        let inside = MouseTarget::Palette(PalettePart::Inside);
        point(&mut app, inside.clone(), MouseEventKind::ScrollDown);
        assert!(app.palette.as_ref().unwrap().scroll > 0);
        let v = app.palette_view(area).unwrap();
        assert_eq!(v.rows[0].index, app.palette.as_ref().unwrap().scroll);
        point(&mut app, inside, MouseEventKind::ScrollUp);
        assert_eq!(app.palette.as_ref().unwrap().scroll, 0);

        // Typing narrows it and marks the matched chars.
        app.type_text("Keyboard Cheat");
        let v = app.palette_view(area).unwrap();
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
        click(&mut app, &f, &f.layouts, at);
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
        let tall = Rect::new(0, 0, 120, 40);
        let short = Rect::new(10, 0, 70, 12);
        let v = app.cheat_sheet_view(tall).expect("open");
        assert!(
            v.columns
                .iter()
                .any(|c| c.lines.iter().any(|l| matches!(l, CheatLine::Header(_))))
        );
        assert!(v.rect.x >= tall.x && v.rect.right() <= tall.right());
        let v = app.cheat_sheet_view(short).unwrap();
        assert!(v.rect.x >= short.x && v.rect.right() <= short.right());
        assert_eq!(v.track.height, v.rect.height - 2);
        let inside = MouseTarget::CheatSheet(OverlayPart::Inside);
        point(&mut app, inside, MouseEventKind::ScrollDown);
        let top = app.cheat_sheet.as_ref().unwrap().top;
        assert!(top > 0, "the wheel scrolled the short sheet");
        let moved = app.cheat_sheet_view(short).unwrap();
        assert_ne!(moved.columns, v.columns, "the visible lines follow the scroll");
        // The bar: a thumb exists and a press below it pages down (pixel units).
        let len = v.track.height * 16;
        let bar = app.side_bar(ScrollTarget::CheatSheet, len).expect("a thumb");
        let at = app.side_bar_point(ScrollTarget::CheatSheet, len - 1, len).unwrap();
        assert!(bar.len > 0 && at.thumb == Some(false));
        down(&mut app, MouseTarget::CheatSheet(OverlayPart::Bar(at)));
        assert!(
            app.cheat_sheet.as_ref().unwrap().top > top,
            "a press below the thumb pages"
        );
        // Too small: nothing to draw.
        assert!(app.cheat_sheet_view(Rect::new(0, 0, 8, 3)).is_none());
        down(&mut app, MouseTarget::CheatSheet(OverlayPart::Outside));
        assert!(app.cheat_sheet.is_none());
    }

    /// The Keyboard Shortcuts view: its rows and columns, the record hint's state, a row press
    /// selects, the wheel scrolls, a press outside closes.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_h_keyboard_shortcuts_view_rows_and_targets() {
        let (_d, mut app) = file_app("one\n");
        app.test_execute(Command::KeyboardShortcuts);
        let area = Rect::new(8, 0, 90, 20);
        let v = app.keys_pane(area).expect("open");
        assert_eq!(v.rect, area);
        assert!(!v.record && v.query.is_empty());
        assert_eq!(v.rows.len(), usize::from(v.rows_rect.height));
        assert!(v.columns.title_w > 0 && v.columns.key_w > 0);
        assert_eq!(v.rows.iter().filter(|r| r.selected).count(), 1);
        assert_eq!(
            v.track.x,
            v.rows_rect.x + v.rows_rect.width,
            "the bar is the list's last column"
        );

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
        let v2 = app.keys_pane(area).unwrap();
        assert_eq!(v2.rows[0].index, app.keys.as_ref().unwrap().top);

        app.keys.as_mut().unwrap().record = true;
        assert!(app.keys_pane(area).unwrap().record);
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
        let v = app.keys_pane(Rect::new(0, 0, 90, 20)).unwrap();
        let cols = crate::overlay_rows::keys_columns(app.keys.as_ref().unwrap(), v.rows_rect.width);
        assert_eq!(cols.key_w, usize::from(v.rows_rect.width) / 3);
        assert_eq!(usize::from(cols.title_x), 1 + cols.key_w + 2);
        assert_eq!(v.columns, cols);
    }

    /// A drag of the Keyboard Shortcuts view's scroll thumb scrolls the list.
    #[tokio::test(flavor = "multi_thread")]
    async fn gui_h_the_keys_thumb_drag_scrolls() {
        let (_d, mut app) = file_app("one\n");
        app.test_execute(Command::KeyboardShortcuts);
        let v = app.keys_pane(Rect::new(0, 0, 90, 20)).unwrap();
        let len = v.track.height * 16;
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
