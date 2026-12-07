//! The Tools view of the side panel, native gpui like the rest of `side.rs`: `tools_view` draws a
//! row per tool (state mark, name, dim detail, error badge) from its neutral model in jed
//! (`SideTools`).

use gpui::{AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, div, px};
use jed::gui::{MouseTarget, SideHit, SideTools, Theme, ToolsRowKey};

use crate::root::Root;
use crate::side::colors;
use crate::style::*;

/// The Tools view's body: a row per tool.
pub fn tools_view(theme: &Theme, tools: SideTools, cx: &mut Context<Root>) -> AnyElement {
    let list = div().flex().flex_col().flex_1().min_h_0().w_full().overflow_hidden();
    let mut rows = crate::side::shifted_rows(tools.frac, ROW_H);
    for (i, row) in tools.rows.iter().enumerate() {
        let fill: &[&str] = if row.selected && tools.focused {
            &["list.active"]
        } else if row.selected {
            &["sideBar", "list.inactive"]
        } else {
            &["sideBar"]
        };
        let (fg, bg) = colors(theme, fill);
        let key: ToolsRowKey = row.key.clone();
        let with = |k: &'static str| colors(theme, &[fill, &[k]].concat()).0;
        let mut el = div()
            .id(("tools-row", i))
            .flex()
            .items_center()
            .flex_none()
            .w_full()
            .h(px(ROW_H))
            .pl(px(SIDE_PAD))
            .pr(px(ROW_PR))
            .gap(px(SIDE_GAP))
            .text_size(px(SIDE_TEXT))
            .text_color(fg)
            .overflow_hidden();
        if let Some(bg) = bg {
            el = el.bg(bg);
        }
        el = el
            .child(
                div()
                    .flex_none()
                    .w(px(SIDE_MARK_W))
                    .text_center()
                    .text_color(with(row.mark_key))
                    .child(row.mark.clone()),
            )
            .child(div().flex_none().child(row.name.clone()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(SIDE_TEXT_SMALL))
                    .text_color(with("sideBar.dim"))
                    .child(row.detail.clone()),
            );
        if row.errors > 0 {
            let (badge_fg, badge_bg) = colors(theme, &[fill, &["tools.errorBadge"]].concat());
            let mut badge = div()
                .flex_none()
                .px(px(SIDE_ERROR_BADGE_PAD))
                .text_size(px(SIDE_TEXT_CAPTION))
                .text_color(badge_fg)
                .child(row.errors.to_string());
            if let Some(b) = badge_bg {
                badge = badge.bg(b).rounded(px(SIDE_BADGE_RADIUS));
            }
            el = el.child(badge);
        }
        let over = MouseTarget::SidePanel(SideHit::Tools(Some(Some(key.clone()))));
        rows = rows.child(
            el.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |root, ev: &gpui::MouseDownEvent, window, cx| {
                    root.side_down(
                        MouseTarget::SidePanel(SideHit::Tools(Some(Some(key.clone())))),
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
                root.side_move(over.clone(), cx);
            })),
        );
    }
    list.child(rows).into_any_element()
}
