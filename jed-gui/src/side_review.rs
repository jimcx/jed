//! The Code Review view of the side panel, native gpui like the rest of `side.rs`: `review_view`
//! draws a `SideReview` (jed's `review_rows`) as a stack of `ROW_H` rows, so the geometry the
//! model counted in rows is the pixels here: the summary lines, FILES, then CONVERSATIONS (two
//! rows per item) and PENDING, each under a divider row. Every row takes its press as a
//! `ReviewPart` target; the dividers' drags and the wheel resolve through the regions `side.rs`
//! records.

use gpui::{
    AnyElement, Context, Div, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, SharedString,
    Styled, TextRun, Window, div, px,
};
use jed::gui::{
    BUTTONS, Command, ConvRow, DraftLine, DraftState, MouseTarget, ReviewPane, ReviewPart, Sel, SideHit, SideReview,
    Theme, TopKind, TopLine,
};

use crate::root::Root;
use crate::side::{colors, painted};
use crate::style::*;

/// A submit button flowed onto its row: its index in `BUTTONS`, and its left edge (from the
/// panel's) and width as `review_view` paints it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlowButton {
    pub index: usize,
    pub x: Pixels,
    pub width: Pixels,
}

/// The submit buttons (`BUTTONS`) flowed onto rows in a panel `width` wide, measured in the UI
/// font as `review_view` paints them: a button per row at the least. Its length is the rows the
/// core keeps for them (`App::side_review`).
pub fn button_flow(window: &Window, width: Pixels) -> Vec<Vec<FlowButton>> {
    let font = window.text_style().font();
    let room = width - px(2. * SIDE_BUTTON_ROW_PAD);
    let mut rows: Vec<Vec<FlowButton>> = Vec::new();
    let mut x = px(0.);
    for (i, (label, _)) in BUTTONS.iter().enumerate() {
        let text = label.trim();
        let run = TextRun {
            len: text.len(),
            font: font.clone(),
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped =
            window
                .text_system()
                .shape_line(SharedString::from(text.to_string()), px(SIDE_BUTTON_TEXT), &[run], None);
        let w = shaped.width() + px(2. * SIDE_BUTTON_PAD);
        let at = |x: Pixels| FlowButton {
            index: i,
            x: px(SIDE_BUTTON_ROW_PAD) + x,
            width: w,
        };
        match rows.last_mut() {
            Some(row) if x + px(SIDE_BUTTON_GAP) + w <= room => {
                row.push(at(x + px(SIDE_BUTTON_GAP)));
                x += px(SIDE_BUTTON_GAP) + w;
            }
            _ => {
                rows.push(vec![at(px(0.))]);
                x = w;
            }
        }
    }
    rows
}

fn part(p: ReviewPart) -> MouseTarget {
    MouseTarget::SidePanel(SideHit::Review(Some(p)))
}

/// The fill keys of a row that may be selected.
fn fill(selected: bool, sel: Sel) -> &'static [&'static str] {
    match (selected, sel) {
        (true, Sel::Active) => &["list.active"],
        (true, Sel::Inactive) => &["sideBar", "list.inactive"],
        _ => &["sideBar"],
    }
}

/// A row `h` rows tall with the fill's text colour and background.
fn row(theme: &Theme, keys: &[&str], h: usize) -> Div {
    painted(
        div()
            .flex()
            .items_center()
            .flex_none()
            .w_full()
            .h(px(ROW_H * h as f32))
            .px(px(SIDE_PAD))
            .gap(px(SIDE_GAP))
            .text_size(px(SIDE_TEXT))
            .overflow_hidden(),
        colors(theme, keys),
    )
}

/// Presses on `el` go to the side panel as `target`.
fn pressable<E: InteractiveElement + 'static>(el: E, target: MouseTarget, cx: &mut Context<Root>) -> E {
    let right = target.clone();
    let over = target.clone();
    el.on_mouse_down(
        MouseButton::Left,
        cx.listener(move |root, ev: &gpui::MouseDownEvent, window: &mut Window, cx| {
            root.side_down(
                target.clone(),
                ev.position,
                ev.modifiers,
                ev.click_count as u8,
                window,
                cx,
            );
            cx.stop_propagation();
        }),
    )
    .on_mouse_down(
        MouseButton::Right,
        cx.listener(move |root, ev: &gpui::MouseDownEvent, window: &mut Window, cx| {
            root.side_context(
                right.clone(),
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
        // No `stop_propagation`: a divider drag's moves still reach `Root::pointer`.
        root.side_move(over.clone(), cx);
    }))
}

/// The Code Review body; `flow` is the submit buttons' rows (`button_flow`).
pub fn review_view(theme: &Theme, r: SideReview, flow: &[Vec<FlowButton>], cx: &mut Context<Root>) -> AnyElement {
    let mut body = div().flex().flex_col().flex_1().min_h_0().w_full().overflow_hidden();
    for (i, line) in r.top.iter().enumerate() {
        body = body.child(top_line(theme, i, line, cx));
    }
    if let Some(files) = &r.files {
        let keys = fill(files.header_selected, files.sel);
        let header = row(theme, &[keys, &["sideBar.header"]].concat(), 1)
            .id("review-files-header")
            .font_weight(gpui::FontWeight::BOLD)
            .text_size(px(SIDE_TEXT_CAPTION))
            .child(files.header.trim_start().to_string());
        body = body.child(pressable(header, part(ReviewPart::FilesHeader), cx));
        for (i, e) in files.error.iter().enumerate() {
            body = body.child(
                row(theme, &["sideBar", "review.error"], 1)
                    .id(("review-files-error", i))
                    .child(e.clone()),
            );
        }
        let mut list = div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .h(px(ROW_H * files.list_rows as f32))
            .overflow_hidden();
        for (i, f) in files.rows.iter().enumerate() {
            let keys = fill(f.selected, files.sel);
            let with = |k: &str| colors(theme, &[keys, &[k]].concat()).0;
            let mut el = row(theme, keys, 1)
                .id(("review-file", i))
                .child(
                    div()
                        .flex_none()
                        .w(px(SIDE_CHEVRON_W))
                        .text_color(with("review.viewed"))
                        .child(if f.viewed { "\u{2713}" } else { "" }),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px(SIDE_REVIEW_MARK_W))
                        .text_color(with(f.status_key))
                        .child(f.status.to_string()),
                )
                .child(div().flex_1().min_w_0().truncate().child(f.path.clone()));
            if f.additions > 0 {
                el = el.child(
                    div()
                        .flex_none()
                        .text_size(px(SIDE_TEXT_CAPTION))
                        .text_color(with("review.added"))
                        .child(format!("+{}", f.additions)),
                );
            }
            if f.deletions > 0 {
                el = el.child(
                    div()
                        .flex_none()
                        .text_size(px(SIDE_TEXT_CAPTION))
                        .text_color(with("review.deleted"))
                        .child(format!("-{}", f.deletions)),
                );
            }
            // Room for the scroll bar's track.
            let el = el.pr(px(ROW_PR));
            list = list.child(pressable(el, part(ReviewPart::File(f.path.clone())), cx));
        }
        body = body.child(list);
    }
    if let Some(c) = &r.conv {
        body = body.child(pressable(
            divider(theme, "review-conv-divider"),
            part(ReviewPart::Divider(ReviewPane::Conversations)),
            cx,
        ));
        let header = row(theme, &["sideBar", "sideBar.header"], 1)
            .id("review-conv-header")
            .font_weight(gpui::FontWeight::BOLD)
            .text_size(px(SIDE_TEXT_CAPTION))
            .child(c.header.trim_start().to_string());
        body = body.child(pressable(header, part(ReviewPart::ConvHeader), cx));
        let mut used = 2;
        if let Some(e) = &c.error {
            body = body.child(
                row(theme, &["sideBar", "review.error"], 1)
                    .id("review-conv-error")
                    .child(e.clone()),
            );
            used += 1;
        }
        let mut list = div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .h(px(ROW_H * c.height.saturating_sub(used) as f32))
            .overflow_hidden();
        for (i, item) in c.rows.iter().enumerate() {
            list = list.child(conv_row(theme, i, item, c.sel, c.top + i, c.len, cx));
        }
        body = body.child(list);
    }
    if let Some(p) = &r.pending {
        body = body.child(pressable(
            divider(theme, "review-pending-divider"),
            part(ReviewPart::Divider(ReviewPane::Pending)),
            cx,
        ));
        let header = row(theme, &["sideBar", "sideBar.header"], 1)
            .id("review-pending-header")
            .font_weight(gpui::FontWeight::BOLD)
            .text_size(px(SIDE_TEXT_CAPTION))
            .child(p.header.trim_start().to_string());
        body = body.child(pressable(header, part(ReviewPart::PendingHeader), cx));
        // The buttons on the rows the GUI flowed them onto, in the rows the core kept for them.
        let mut block = div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .h(px(ROW_H * p.button_rows as f32))
            .overflow_hidden();
        for (k, row) in flow.iter().enumerate() {
            let mut line = div()
                .flex()
                .items_center()
                .flex_none()
                .h(px(ROW_H))
                .px(px(SIDE_BUTTON_ROW_PAD))
                .gap(px(SIDE_BUTTON_GAP));
            for &FlowButton { index: j, .. } in row {
                let Some((label, command)) = p.buttons.get(j) else {
                    continue;
                };
                let key = if *command == Command::ReviewSubmitComment {
                    "review.composer.button"
                } else {
                    "review.thread.button"
                };
                let button = painted(
                    div()
                        .id(("review-button", k * 8 + j))
                        .flex_none()
                        .whitespace_nowrap()
                        .text_size(px(SIDE_BUTTON_TEXT))
                        .child(label.trim().to_string()),
                    colors(theme, &[key]),
                )
                .px(px(SIDE_BUTTON_PAD));
                line = line.child(pressable(button, part(ReviewPart::Button(*command)), cx));
            }
            block = block.child(line);
        }
        body = body.child(block);
        let used = 2 + p.button_rows;
        let mut list = div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .h(px(ROW_H * p.height.saturating_sub(used) as f32))
            .overflow_hidden();
        for (i, d) in p.rows.iter().enumerate() {
            list = list.child(draft_row(theme, i, d, p.sel, p.top + i, p.len, cx));
        }
        body = body.child(list);
    }
    body.into_any_element()
}

/// A section's divider row: a line through its middle.
fn divider(theme: &Theme, id: &'static str) -> gpui::Stateful<Div> {
    let line = colors(theme, &["sideBar.border"]).0;
    div()
        .id(id)
        .flex()
        .items_center()
        .flex_none()
        .w_full()
        .h(px(ROW_H))
        .child(div().w_full().h(px(SIDE_LINE)).bg(line))
}

/// One line above FILES.
fn top_line(theme: &Theme, i: usize, line: &TopLine, cx: &mut Context<Root>) -> AnyElement {
    let keys: Vec<&str> = match line.kind {
        TopKind::Error | TopKind::Banner => vec!["sideBar", "review.error"],
        TopKind::Message | TopKind::Dim => vec!["sideBar", "sideBar.dim"],
        TopKind::Verdict(key) => vec!["sideBar", key],
        TopKind::Title if line.selected => vec!["list.active"],
        TopKind::Title => vec!["sideBar", "sideBar.header"],
    };
    let mut el = row(theme, &keys, 1).id(("review-top", i));
    if line.kind == TopKind::Title {
        el = el.font_weight(gpui::FontWeight::BOLD);
        let chars: Vec<char> = line.text.chars().collect();
        match &line.switcher {
            Some(range) => {
                let before: String = chars[..range.start].iter().collect();
                let mark: String = chars[range.clone()].iter().collect();
                let switcher = div()
                    .id(("review-switcher", i))
                    .flex_none()
                    .child(mark.trim().to_string());
                el = el
                    .child(div().flex_1().min_w_0().truncate().child(before))
                    .child(pressable(switcher, part(ReviewPart::Switcher), cx));
            }
            None => el = el.child(div().flex_1().min_w_0().truncate().child(line.text.clone())),
        }
        return pressable(el, part(ReviewPart::Summary), cx).into_any_element();
    }
    el.child(div().flex_1().min_w_0().truncate().child(line.text.clone()))
        .into_any_element()
}

/// A CONVERSATIONS item: two rows, glyph, `path:line  author` and the tag, then the comment's
/// first line.
fn conv_row(
    theme: &Theme,
    i: usize,
    item: &ConvRow,
    sel: Sel,
    index: usize,
    len: usize,
    cx: &mut Context<Root>,
) -> AnyElement {
    let keys = fill(item.selected, sel);
    let with = |k: &str| colors(theme, &[keys, &[k]].concat()).0;
    let label_color = if item.faded {
        with("sideBar.dim")
    } else {
        with("sideBar")
    };
    let mut first = div()
        .flex()
        .items_center()
        .h(px(ROW_H))
        .gap(px(SIDE_GAP))
        .child(
            div()
                .flex_none()
                .w(px(SIDE_REVIEW_MARK_W))
                .text_color(with(item.glyph_key))
                .child(item.glyph),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(label_color)
                .child(item.label.clone()),
        );
    if !item.tag.is_empty() {
        first = first.child(
            div()
                .flex_none()
                .text_size(px(SIDE_TEXT_CAPTION))
                .text_color(with("sideBar.dim"))
                .child(item.tag.clone()),
        );
    }
    let second = div()
        .h(px(ROW_H))
        .pl(px(SIDE_REVIEW_INDENT))
        .truncate()
        .text_size(px(SIDE_TEXT_SMALL))
        .text_color(with("sideBar.dim"))
        .child(item.first.clone());
    let el = painted(
        div()
            .id(("review-conv", i))
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .h(px(ROW_H * 2.))
            .px(px(SIDE_PAD))
            .text_size(px(SIDE_TEXT))
            .overflow_hidden(),
        colors(theme, keys),
    )
    .child(first)
    .child(second);
    pressable(el, part(ReviewPart::ConvList(Some((index, len)))), cx).into_any_element()
}

/// A PENDING draft: `●`, `path:line` and its status text.
fn draft_row(
    theme: &Theme,
    i: usize,
    d: &DraftLine,
    sel: Sel,
    index: usize,
    len: usize,
    cx: &mut Context<Root>,
) -> AnyElement {
    let keys = fill(d.selected, sel);
    let with = |k: &str| colors(theme, &[keys, &[k]].concat()).0;
    let status = match d.state {
        DraftState::Failed => with("review.error"),
        DraftState::Held => with("review.pending.held"),
        DraftState::Normal => with("sideBar.dim"),
    };
    let el = row(theme, keys, 1)
        .id(("review-draft", i))
        .child(
            div()
                .flex_none()
                .w(px(SIDE_REVIEW_MARK_W))
                .text_color(with("review.unresolved"))
                .child("\u{25cf}"),
        )
        .child(div().flex_none().child(d.place.clone()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(SIDE_TEXT_SMALL))
                .text_color(status)
                .child(d.status.clone()),
        );
    pressable(el, part(ReviewPart::PendingList(Some((index, len)))), cx).into_any_element()
}
