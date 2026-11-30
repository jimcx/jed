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

use crate::app::{App, EditorGrid, GroupContent, WorkspaceFrame};
use crate::command::Command;
use crate::fixes_tests::{actions_app, at, workspace_edit};
use crate::hover::{Kind, Line};
use crate::lsp::fake::FakeOptions;
use crate::milestone9_tests::{lsp_project, put_cursor, show_hover};
use crate::mouse_target::{MouseAction, MouseTarget, Special};
use crate::popup_rows::HoverRow;

/// The workspace laid out in 100 x 30 cells as jed-gui does (each text group's grid from
/// `group_layout`), with the popups built.
fn frame(app: &mut App) -> WorkspaceFrame {
    let mut f = app.workspace_frame(100, 30);
    for g in &mut f.groups {
        if g.content == GroupContent::Text {
            let (w, h) = (usize::from(g.editor.width), usize::from(g.editor.height));
            let rows = app.group_layout(g.id, w, h).expect("a text tab");
            g.grid = EditorGrid {
                gutter_cols: rows.gutter_cols,
                text_cols: rows.text_cols,
                rows: h,
            };
        }
    }
    app.fill_popups(&mut f);
    f
}

fn mouse(app: &mut App, f: &WorkspaceFrame, kind: MouseEventKind, (x, y): (u16, u16)) {
    app.workspace_mouse(f, i32::from(x), i32::from(y), MouseAction::new(kind, (x, y)));
}

fn click(app: &mut App, f: &WorkspaceFrame, at: (u16, u16)) {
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
    assert_eq!(v.rows.len(), 3);
    assert_eq!(v.rect.y, g.editor.y + 2, "just below the cursor's line");
    assert_eq!(
        v.inner.x + 2,
        g.editor.x + g.grid.gutter_cols as u16 + 4,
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
        app.workspace_target(&f, second.0.into(), second.1.into()),
        MouseTarget::Completion { row: Some(1) }
    );
    assert_eq!(
        app.workspace_target(&f, v.rect.x.into(), v.rect.y.into()),
        MouseTarget::Completion { row: None },
        "the border is the popup's but no row"
    );
    assert_eq!(
        app.workspace_target(&f, v.rect.x.into(), v.inner.y.into()),
        MouseTarget::Completion { row: None },
        "nor is a side border cell beside a row"
    );
    click(&mut app, &f, second);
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
    mouse(&mut app, &f, MouseEventKind::ScrollDown, inside);
    let f = frame(&mut app);
    let v = f.popups.completion.clone().unwrap();
    assert!(v.top > 0 && v.more_above, "scrolled: top {}", v.top);
    assert_eq!(v.rows[0].runs[0].text, format!("item{:02}", v.top));
    mouse(&mut app, &f, MouseEventKind::ScrollDown, (0, 0));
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
        app.workspace_target(&f, (v.inner.x + 2).into(), y.into()),
        MouseTarget::Hover { link: true }
    );
    assert_eq!(
        app.workspace_target(&f, (v.inner.x + 2).into(), v.inner.y.into()),
        MouseTarget::Hover { link: false }
    );
    click(&mut app, &f, (v.inner.x + 2, y));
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
    mouse(&mut app, &f, MouseEventKind::ScrollDown, (v.inner.x + 2, v.inner.y + 1));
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
    let target = app.workspace_target(&f, rect.x.into(), rect.y.into());
    let MouseTarget::Editor(hit) = target else {
        panic!("{target:?}")
    };
    assert_eq!(hit.special, Special::Bulb(g.id));
    click(&mut app, &f, (rect.x, rect.y));
    assert!(app.settle(|a| a.code_actions.popup.is_some()).await, "the list opened");

    let f = frame(&mut app);
    let v = f.popups.code_actions.clone().expect("the list");
    assert_eq!(v.rows.len(), 2);
    assert_eq!(v.rows[0].mark.as_ref().unwrap().text, "★");
    assert!(v.rows[0].selected);
    assert_eq!(v.rows[1].runs[0].key, Some("editorActionList.disabledForeground"));
    assert!(v.rows[1].runs[0].text.contains("(no)"));
    assert_eq!(
        app.workspace_target(&f, (v.inner.x + 3).into(), (v.inner.y).into()),
        MouseTarget::CodeActions { row: Some(0) }
    );
    click(&mut app, &f, (v.inner.x + 3, v.inner.y));
    assert!(app.code_actions.popup.is_none());
    assert!(
        app.settle(|a| a.active_buffer().unwrap().rope.to_string().contains("int x = valve;"))
            .await
    );
}
