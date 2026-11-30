//! The context menu's model, in `jtui::context_menu`, with jed's `Command` as the menu's command
//! type. `ui/context_menu.rs` draws it, `app/context_menu.rs` drives it.

use crate::command::Command;

pub use jtui::context_menu::place;

pub type MenuItem = jtui::context_menu::MenuItem<Command>;
pub type ContextMenu = jtui::context_menu::ContextMenu<Command>;

/// One row of an open menu as a frontend that measures its own pixels draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuRowView {
    Separator,
    Item {
        label: String,
        /// The key bound to the command (looked up in the keymap, never stored), empty when none.
        hint: String,
        enabled: bool,
        selected: bool,
    },
}

/// An open menu: where it opened (cells) and its rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuView {
    pub anchor: (u16, u16),
    pub rows: Vec<MenuRowView>,
}

/// `menu`'s rows with each command's key hint from `keymap`.
pub fn menu_view(menu: &ContextMenu, keymap: &crate::config::keymap::Keymap) -> MenuView {
    let rows = menu
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| match item {
            MenuItem::Item {
                label,
                command,
                enabled,
            } => MenuRowView::Item {
                label: label.clone(),
                hint: keymap.binding_for(*command).map(|k| k.label()).unwrap_or_default(),
                enabled: *enabled,
                selected: i == menu.selected && *enabled,
            },
            MenuItem::Separator => MenuRowView::Separator,
        })
        .collect();
    MenuView {
        anchor: menu.anchor,
        rows,
    }
}
