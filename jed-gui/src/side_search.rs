//! The Search view of the side panel, native gpui like the rest of `side.rs`: `search_view` draws
//! the body from its neutral model in jed (`SideSearch`).
//! Search's header is a stack of `ROW_H` rows (the query with its toggles, the replace input, the
//! details' inputs, the messages) above the results list; inputs are `FieldElement`s that
//! register where they painted so a press or a drag maps to a byte offset.

use gpui::{
    AnyElement, Context, HighlightStyle, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StrikethroughStyle, Styled, StyledText, div, px,
};
use jed::gui::{
    MouseTarget, PieceKind, REPLACE_ALL, REPLACE_ROW, SearchCommand, SearchInput, SearchPart, SearchPoint, SearchRow,
    SearchRowKey, SearchRowKind, SideHit, SideSearch, TOGGLES, Theme,
};

use crate::field::{FieldElement, Fields};
use crate::root::Root;
use crate::side::{colors, field_colors};
use crate::style::*;

fn search_target(part: SearchPart, list_row: Option<usize>, row: Option<SearchRowKey>) -> MouseTarget {
    MouseTarget::SidePanel(SideHit::Search(Some(SearchPoint { part, list_row, row })))
}

/// A small text button of the header (a toggle, `…`, Replace All): a press sends `part`.
fn button(
    id: &'static str,
    label: &'static str,
    color: Hsla,
    part: SearchPart,
    w: f32,
    cx: &mut Context<Root>,
) -> impl IntoElement {
    div()
        .id(id)
        .flex_none()
        .w(px(w))
        .text_center()
        .text_size(px(SIDE_TEXT_CAPTION))
        .text_color(color)
        .child(label)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
                root.side_down(
                    search_target(part.clone(), None, None),
                    ev.position,
                    ev.modifiers,
                    ev.click_count as u8,
                    window,
                    cx,
                );
                cx.stop_propagation();
            }),
        )
}

/// One input in a header row: its text, a press puts the caret where it landed.
fn input(
    theme: &Theme,
    search: &SideSearch,
    which: SearchInput,
    fields: &Fields,
    cx: &mut Context<Root>,
) -> AnyElement {
    let (field, placeholder) = match which {
        SearchInput::Query => (&search.query, "Search"),
        SearchInput::Replace => (&search.replace, "Replace"),
        SearchInput::Include => (&search.include, "files to include"),
        SearchInput::Exclude => (&search.exclude, "files to exclude"),
    };
    let focused = search.focused && !search.list_focused && search.input == which;
    div()
        .id(("search-input", which as usize))
        .flex_1()
        .min_w_0()
        .child(
            FieldElement::new(field.clone(), placeholder, field_colors(theme), focused).register(fields.clone(), which),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
                root.search_field_down(which, ev.position, ev.modifiers, ev.click_count as u8, window, cx);
                cx.stop_propagation();
            }),
        )
        .on_mouse_move(cx.listener(|root, _ev: &gpui::MouseMoveEvent, _window, cx| {
            root.set_pointer_shape(jed::gui::Pointer::Text, cx);
        }))
        .into_any_element()
}

fn header_row() -> gpui::Div {
    div()
        .flex()
        .items_center()
        .flex_none()
        .w_full()
        .h(px(ROW_H))
        .px(px(SIDE_PAD))
        .gap(px(SIDE_GAP_TIGHT))
}

/// A line of text in the header (a message or the summary).
fn note(text: &str, color: Hsla) -> impl IntoElement {
    div()
        .flex_none()
        .w_full()
        .h(px(ROW_H))
        .px(px(SIDE_PAD))
        .flex()
        .items_center()
        .text_size(px(SIDE_TEXT_SMALL))
        .text_color(color)
        .truncate()
        .child(text.to_string())
}

/// The Search view's body: the header rows, then the visible results.
pub fn search_view(theme: &Theme, search: SideSearch, fields: &Fields, cx: &mut Context<Root>) -> AnyElement {
    let dim = colors(theme, &["sideBar", "sideBar.dim"]).0;
    let mut body = div().flex().flex_col().flex_1().min_h_0().overflow_hidden();
    let key = |on: bool| if on { "find.option.active" } else { "find.option" };
    // " [query] Aa ab .* Ig … " with the replace toggle in the margin.
    let chevron = div()
        .id("search-replace-toggle")
        .flex_none()
        .w(px(SIDE_CHEVRON_W))
        .text_size(px(SIDE_CHEVRON_TEXT))
        .text_color(colors(theme, &["sideBar", "search.chevron"]).0)
        .child(if search.replacing { "\u{25be}" } else { "\u{25b8}" })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|root, ev: &gpui::MouseDownEvent, window, cx| {
                root.side_down(
                    search_target(SearchPart::ReplaceToggle, None, None),
                    ev.position,
                    ev.modifiers,
                    ev.click_count as u8,
                    window,
                    cx,
                );
                cx.stop_propagation();
            }),
        );
    let mut toggles = div().flex().flex_none().w(px(SIDE_TOGGLES_W));
    let commands = [
        SearchCommand::ToggleCase,
        SearchCommand::ToggleWholeWord,
        SearchCommand::ToggleRegex,
        SearchCommand::ToggleIgnored,
    ];
    let ids = ["search-case", "search-word", "search-regex", "search-ignored"];
    for i in 0..TOGGLES.len() {
        let color = colors(theme, &["sideBar", key(search.toggles[i])]).0;
        toggles = toggles.child(button(
            ids[i],
            TOGGLES[i],
            color,
            SearchPart::Toggle(commands[i]),
            SIDE_TOGGLE_W,
            cx,
        ));
    }
    toggles = toggles.child(button(
        "search-details",
        "\u{2026}",
        colors(theme, &["sideBar", key(search.details_lit)]).0,
        SearchPart::Details,
        SIDE_DETAILS_W,
        cx,
    ));
    body = body.child(
        header_row()
            .child(chevron)
            .child(input(theme, &search, SearchInput::Query, fields, cx))
            .child(toggles),
    );
    if search.replacing {
        let action = colors(theme, &["sideBar", "search.action"]).0;
        body = body.child(
            header_row()
                .child(div().flex_none().w(px(SIDE_CHEVRON_W)))
                .child(input(theme, &search, SearchInput::Replace, fields, cx))
                .child(div().flex_none().w(px(SIDE_TOGGLES_W)).flex().child(button(
                    "search-replace-all",
                    REPLACE_ALL,
                    action,
                    SearchPart::ReplaceAll,
                    SIDE_REPLACE_ALL_W,
                    cx,
                ))),
        );
    }
    if search.details {
        for which in [SearchInput::Include, SearchInput::Exclude] {
            body = body.child(
                header_row()
                    .child(div().flex_none().w(px(SIDE_CHEVRON_W)))
                    .child(input(theme, &search, which, fields, cx)),
            );
        }
    }
    if let Some(e) = &search.error {
        body = body.child(note(e, colors(theme, &["sideBar", "search.error"]).0));
    }
    if let Some(s) = &search.summary {
        body = body.child(note(s, dim));
    }
    if let Some(w) = &search.warning {
        body = body.child(note(w, colors(theme, &["sideBar", "search.warning"]).0));
    }
    let mut list = div()
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .h(px(ROW_H * search.list_rows as f32))
        .overflow_hidden();
    let focused = search.focused && search.list_focused;
    let mut rows = crate::side::shifted_rows(search.frac, ROW_H);
    for (i, row) in search.rows.iter().enumerate() {
        rows = rows.child(result_row(theme, row, i, search.replacing, focused, cx));
    }
    list = list.child(rows);
    body.child(list).into_any_element()
}

/// One result row: a file (chevron, name, folder, count) or a matching line with its matches
/// marked; the hovered row also has `×` and, while replacing, `\u{21c4}`.
fn result_row(
    theme: &Theme,
    row: &SearchRow,
    list_row: usize,
    replacing: bool,
    focused: bool,
    cx: &mut Context<Root>,
) -> impl IntoElement {
    let fill: &[&str] = if row.selected && focused {
        &["list.active"]
    } else if row.selected {
        &["sideBar", "list.inactive"]
    } else {
        &["sideBar"]
    };
    let (fg, bg) = colors(theme, fill);
    let with = |k: &'static str| colors(theme, &[fill, &[k]].concat()).0;
    let key = row.key.clone();
    let target = {
        let key = key.clone();
        move |part: SearchPart| search_target(part, Some(list_row), Some(key.clone()))
    };
    let mut el = div()
        .id(("search-row", list_row))
        .flex()
        .items_center()
        .flex_none()
        .w_full()
        .h(px(ROW_H))
        .pr(px(ROW_PR))
        .gap(px(SIDE_GAP))
        .text_size(px(SIDE_TEXT))
        .text_color(fg)
        .overflow_hidden();
    if let Some(bg) = bg {
        el = el.bg(bg);
    }
    match &row.kind {
        SearchRowKind::File {
            collapsed,
            name,
            dir,
            count,
        } => {
            let path = row.key.0.clone();
            el = el
                .pl(px(SIDE_FILE_PL))
                .child(
                    div()
                        .id(("search-chevron", list_row))
                        .flex_none()
                        .w(px(SIDE_MARK_W))
                        .text_size(px(SIDE_CHEVRON_TEXT))
                        .text_color(with("search.chevron"))
                        .child(if *collapsed { "\u{25b8}" } else { "\u{25be}" })
                        .on_mouse_down(MouseButton::Left, {
                            let target = target.clone();
                            cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
                                root.side_down(
                                    target(SearchPart::Chevron(path.clone())),
                                    ev.position,
                                    ev.modifiers,
                                    ev.click_count as u8,
                                    window,
                                    cx,
                                );
                                cx.stop_propagation();
                            })
                        }),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(with("search.fileName"))
                        .child(name.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(SIDE_TEXT_SMALL))
                        .text_color(with("sideBar.dim"))
                        .child(dir.clone()),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(SIDE_TEXT_CAPTION))
                        .text_color(with("search.count"))
                        .child(count.clone()),
                );
        }
        SearchRowKind::Line { cut, pieces } => {
            let mut text = String::new();
            let mut highlights = Vec::new();
            let styled = |kind: PieceKind| -> Option<HighlightStyle> {
                let (color, background) = match kind {
                    PieceKind::Plain => return None,
                    PieceKind::Matched => colors(theme, &["sideBar", "search.match"]),
                    PieceKind::Removed => colors(theme, &["sideBar", "search.replace.removed"]),
                    PieceKind::Inserted => colors(theme, &["sideBar", "search.replace.inserted"]),
                };
                Some(HighlightStyle {
                    color: Some(color),
                    background_color: background,
                    strikethrough: (kind == PieceKind::Removed).then_some(StrikethroughStyle {
                        thickness: px(SIDE_LINE),
                        color: Some(color),
                    }),
                    ..HighlightStyle::default()
                })
            };
            if *cut {
                text.push('\u{2026}');
            }
            for (piece, kind) in pieces {
                let start = text.len();
                text.push_str(piece);
                if let Some(style) = styled(*kind) {
                    highlights.push((start..text.len(), style));
                }
            }
            el = el.pl(px(SIDE_MATCH_PL)).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(StyledText::new(text).with_highlights(highlights)),
            );
        }
    }
    if row.hovered {
        let action = with("search.action");
        let button = |id: &'static str, glyph: &'static str, part: SearchPart, cx: &mut Context<Root>| {
            let target = target.clone();
            div()
                .id((id, list_row))
                .flex_none()
                .w(px(SIDE_BUTTON_W))
                .text_center()
                .text_color(action)
                .child(glyph)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
                        root.side_down(
                            target(part.clone()),
                            ev.position,
                            ev.modifiers,
                            ev.click_count as u8,
                            window,
                            cx,
                        );
                        cx.stop_propagation();
                    }),
                )
        };
        if replacing {
            el = el.child(button(
                "search-replace-row",
                REPLACE_ROW,
                SearchPart::ReplaceRow(key.clone()),
                cx,
            ));
        }
        el = el.child(button("search-dismiss", "\u{d7}", SearchPart::Dismiss(key.clone()), cx));
    }
    let press = target.clone();
    let hover = target;
    el.on_mouse_down(
        MouseButton::Left,
        cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
            root.side_down(
                press(SearchPart::Row(key.clone())),
                ev.position,
                ev.modifiers,
                ev.click_count as u8,
                window,
                cx,
            );
            cx.stop_propagation();
        }),
    )
    .on_mouse_move(cx.listener(move |root, _ev: &gpui::MouseMoveEvent, _window, cx| {
        let t = hover(SearchPart::Elsewhere);
        let over = match &t {
            MouseTarget::SidePanel(SideHit::Search(Some(p))) => p.row.clone(),
            _ => None,
        };
        // A move over the hovered row again changes nothing: skip the turn.
        if root.app.search_hovered() != over.as_ref() {
            root.side_move(t, cx);
        }
        cx.stop_propagation();
    }))
}
