//! The context menu, native gpui: `menu_popup` draws `app.context_menu` (its `MenuView`: rows with
//! their key hints) as a borderless popup at a window pixel, kept inside the window by gpui's
//! `anchored`, over everything (`deferred`). Items take the pointer as `MouseTarget::ContextMenu`
//! through `Root::menu_event`: a press runs the item, a move selects it; a press anywhere else
//! reaches the app as usual, which closes the menu. Keys go through the keymap as ever.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point, Styled, anchored,
    deferred, div, px,
};
use jed::gui::crossterm::event::MouseEventKind;
use jed::gui::{MenuRowView, MenuView, Theme};

use crate::root::Root;
use crate::side::{colors, painted};

/// Each item row's height.
pub const ITEM_H: f32 = 24.;
/// A separator row's height and the padding above the first and below the last row.
pub const SEP_H: f32 = 9.;
pub const PAD: f32 = 4.;

/// The distance from the popup's top to the top of row `i`.
#[cfg(test)]
pub fn item_offset(rows: &[MenuRowView], i: usize) -> f32 {
    PAD + rows[..i]
        .iter()
        .map(|r| match r {
            MenuRowView::Separator => SEP_H,
            MenuRowView::Item { .. } => ITEM_H,
        })
        .sum::<f32>()
}

/// The popup for `menu` with its top left corner at `at`.
pub fn menu_popup(theme: &Theme, menu: MenuView, at: Point<Pixels>, cx: &mut Context<Root>) -> AnyElement {
    let base = colors(theme, &["menu.background", "menu.foreground"]);
    let mut list = painted(
        div()
            .id("context-menu")
            .occlude()
            .flex()
            .flex_col()
            .min_w(px(160.))
            .py(px(PAD))
            .text_size(px(13.))
            .rounded(px(4.))
            .shadow_md(),
        base,
    )
    // A press on the menu's padding is the menu's: nothing under it sees it.
    .on_mouse_down(
        MouseButton::Left,
        cx.listener(|root, _ev: &gpui::MouseDownEvent, _w, cx| {
            root.menu_event(
                MouseEventKind::Down(jed::gui::crossterm::event::MouseButton::Left),
                None,
                cx,
            );
            cx.stop_propagation();
        }),
    );
    for (i, row) in menu.rows.iter().enumerate() {
        match row {
            MenuRowView::Separator => {
                let line = colors(theme, &["menu.separator"]).0;
                list = list.child(
                    div()
                        .h(px(SEP_H))
                        .flex()
                        .items_center()
                        .px(px(8.))
                        .child(div().w_full().h(px(1.)).bg(line)),
                );
            }
            MenuRowView::Item {
                label,
                hint,
                enabled,
                selected,
            } => {
                let keys: &[&str] = if *selected {
                    &[
                        "menu.background",
                        "menu.selectionBackground",
                        "menu.selectionForeground",
                    ]
                } else if *enabled {
                    &["menu.background", "menu.foreground"]
                } else {
                    &["menu.background", "menu.disabledForeground"]
                };
                let dim = if *selected {
                    colors(theme, keys).0
                } else {
                    colors(theme, &["menu.background", "menu.disabledForeground"]).0
                };
                let mut item = painted(
                    div()
                        .id(("menu-item", i))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(24.))
                        .h(px(ITEM_H))
                        .px(px(12.)),
                    colors(theme, keys),
                )
                .child(div().flex_none().child(label.clone()))
                .child(div().flex_none().text_color(dim).child(hint.clone()));
                item = item
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |root, _ev: &gpui::MouseDownEvent, _w, cx| {
                            root.menu_event(
                                MouseEventKind::Down(jed::gui::crossterm::event::MouseButton::Left),
                                Some(i),
                                cx,
                            );
                            cx.stop_propagation();
                        }),
                    )
                    .on_mouse_move(cx.listener(move |root, _ev: &gpui::MouseMoveEvent, _w, cx| {
                        root.menu_event(MouseEventKind::Moved, Some(i), cx);
                        cx.stop_propagation();
                    }));
                list = list.child(item);
            }
        }
    }
    deferred(anchored().position(at).snap_to_window_with_margin(px(4.)).child(list))
        .with_priority(10)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_offsets_count_padding_items_and_separators() {
        let item = |label: &str| MenuRowView::Item {
            label: label.into(),
            hint: String::new(),
            enabled: true,
            selected: false,
        };
        let rows = [item("a"), MenuRowView::Separator, item("b")];
        assert_eq!(item_offset(&rows, 0), PAD);
        assert_eq!(item_offset(&rows, 2), PAD + ITEM_H + SEP_H);
    }
}
