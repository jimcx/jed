//! The context menu (`app.context_menu`, a `context_menu::ContextMenu`; drawn by
//! `ui::context_menu`). `open_context_menu(anchor, items)` is the one way in: whatever builds the
//! item list (the next subtasks add the tab and editor menus) calls it; this module knows nothing
//! about what the items are for.
//!
//! - While open it takes every key as `Context::ContextMenu`: Up / Down / Enter / Esc are keymap
//!   data (`Command::ContextMenu`), anything else is swallowed (it neither closes the menu nor
//!   reaches the editor); a paste is swallowed too.
//! - Enter or a left click on an enabled item closes the menu, then runs the item's command
//!   through `execute`. A click on a disabled item or a separator does nothing (the menu stays).
//! - Pointer: moving over an enabled item selects it. A press outside closes the menu and is
//!   consumed (it does not reach what is under it); so is a wheel scroll anywhere. A focus loss
//!   (`Event::FocusLost`) and any command run by other means (`execute`) close it too. No hover
//!   popup or tab tooltip starts while it is open.

use crossterm::event::{KeyEvent, MouseButton, MouseEvent, MouseEventKind};

use super::App;
use crate::command::{Command, ContextMenuCommand};
use crate::context_menu::{ContextMenu, MenuItem};
use crate::layout::Hit;

/// What a menu is opened on. `menu_for` is the only place that lists items: a new target adds a
/// variant and an arm, a new item one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuTarget {
    /// A tab; `has_file` is false for an untitled buffer, a shell, a log or a commit tab.
    Tab { has_file: bool },
    /// The text of an editor group (the active tab); `has_file` as for `Tab`. The place later
    /// editor items (cut / copy / paste) join.
    Editor { has_file: bool },
    /// The Code Review panel: what the right-click is on.
    Review(ReviewSpot),
    /// A conflicted file in Source Control's Merge Changes (the opener selects its row first).
    Conflict,
    /// An Explorer row (the opener selects it first, so the explorer commands act on it):
    /// `is_dir` for a folder.
    ExplorerRow { is_dir: bool },
}

/// What a right-click in the Code Review panel is on (the opener selects and focuses that row
/// first, so the items' commands act on it). Each lists only what applies to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewSpot {
    /// A file row.
    File,
    /// A CONVERSATIONS thread: `own` when the user has a comment in it (or isn't known yet),
    /// `suggestion` when it has one that can be applied.
    Thread { own: bool, suggestion: bool },
    /// A merge request comment under CONVERSATIONS (read-only here).
    Comment,
    /// A PENDING draft.
    Draft,
    /// The PENDING header or its buttons.
    Pending,
    /// The summary or anywhere else: the merge request itself.
    Panel {
        /// The approval line names the user: Withdraw My Review applies.
        withdraw: bool,
    },
}

fn review_items(spot: ReviewSpot) -> Vec<MenuItem> {
    use crate::command::ReviewCommand as R;
    let submit = || {
        vec![
            MenuItem::new("Submit Review (Comment)", Command::ReviewSubmitComment),
            MenuItem::new("Submit Review (Approve)", Command::ReviewSubmitApprove),
            MenuItem::new("Submit Review (Request Changes)", Command::ReviewSubmitRequestChanges),
        ]
    };
    let enabled = |item: MenuItem, on: bool| if on { item } else { item.disabled() };
    let links = || {
        [
            MenuItem::new("Open on Forge", Command::ReviewOpenOnForge),
            MenuItem::new("Copy Link", Command::ReviewCopyLink),
        ]
    };
    let thread = |thread: bool, own: bool, suggestion: bool| {
        let mut items = vec![
            enabled(MenuItem::new("Go to Thread", Command::Review(R::Open)), thread),
            MenuItem::Separator,
            enabled(MenuItem::new("Reply", Command::ReviewReply), thread),
            enabled(
                MenuItem::new("Resolve / Unresolve Thread", Command::ReviewResolve),
                thread,
            ),
            enabled(MenuItem::new("Edit Comment", Command::ReviewEditComment), thread && own),
            enabled(
                MenuItem::new("Delete Comment", Command::ReviewDeleteComment),
                thread && own,
            ),
            enabled(
                MenuItem::new("Apply Suggestion", Command::ReviewApplySuggestion),
                thread && suggestion,
            ),
            MenuItem::Separator,
        ];
        items.extend(links());
        items
    };
    match spot {
        ReviewSpot::File => vec![MenuItem::new("Toggle Viewed", Command::Review(R::ToggleViewed))],
        ReviewSpot::Thread { own, suggestion } => thread(true, own, suggestion),
        ReviewSpot::Comment => {
            let mut items = vec![
                MenuItem::new("Open Conversation", Command::ReviewOpenConversation),
                MenuItem::new("Comment on Merge Request", Command::ReviewCommentOnMergeRequest),
                MenuItem::Separator,
            ];
            items.extend(links());
            items
        }
        ReviewSpot::Draft => vec![
            MenuItem::new("Go to Draft", Command::Review(R::Open)),
            MenuItem::Separator,
            MenuItem::new("Edit Draft", Command::ReviewEditDraft),
            MenuItem::new("Delete Draft", Command::ReviewDeleteDraft),
        ],
        ReviewSpot::Pending => {
            let mut items = submit();
            items.push(MenuItem::Separator);
            items.push(MenuItem::new("Discard Review", Command::ReviewDiscardPending));
            items
        }
        ReviewSpot::Panel { withdraw } => {
            let mut items = vec![
                MenuItem::new("Refresh", Command::ReviewRefresh),
                MenuItem::new("Switch Merge Request", Command::ReviewSwitch),
                MenuItem::new("Open Conversation", Command::ReviewOpenConversation),
                MenuItem::new("Comment on Merge Request", Command::ReviewCommentOnMergeRequest),
                MenuItem::Separator,
            ];
            items.extend(links());
            items.push(MenuItem::Separator);
            items.extend(submit());
            if withdraw {
                items.push(MenuItem::new("Withdraw My Review", Command::ReviewWithdraw));
            }
            items
        }
    }
}

fn reveal_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "Reveal in Finder"
    } else {
        "Open Containing Folder"
    }
}

fn explorer_items(is_dir: bool) -> Vec<MenuItem> {
    use crate::command::ExplorerCommand as X;
    let item = |label: &str, c| MenuItem::new(label, Command::Explorer(c));
    let mut items = Vec::new();
    if is_dir {
        items.extend([
            item("New File…", X::NewFile),
            item("New Folder…", X::NewFolder),
            item("Find in Folder…", X::FindInFolder),
            MenuItem::Separator,
        ]);
    }
    items.extend([
        item("Rename…", X::Rename),
        item("Delete", X::Delete),
        MenuItem::Separator,
    ]);
    items.extend([
        item("Copy Path", X::CopyPath),
        item("Copy Relative Path", X::CopyRelativePath),
        item(reveal_label(), X::RevealInFinder),
    ]);
    if !is_dir {
        items.extend([MenuItem::Separator, item("File History: Show", X::ShowHistory)]);
    }
    items
}

/// The items of the menu for `target`. They are the active file's commands, so whoever opens the
/// menu makes the target's tab the active one first.
pub fn menu_for(target: MenuTarget) -> Vec<MenuItem> {
    let has_file = match target {
        MenuTarget::Tab { has_file } | MenuTarget::Editor { has_file } => has_file,
        MenuTarget::Review(spot) => return review_items(spot),
        MenuTarget::ExplorerRow { is_dir } => return explorer_items(is_dir),
        MenuTarget::Conflict => {
            return vec![
                MenuItem::new("Resolve Using Ours", Command::ResolveOurs),
                MenuItem::new("Resolve Using Theirs", Command::ResolveTheirs),
            ];
        }
    };
    let reveal = reveal_label();
    let file_item = |label: &str, command| {
        let item = MenuItem::new(label, command);
        if has_file { item } else { item.disabled() }
    };
    let tab_items = match target {
        MenuTarget::Tab { .. } => vec![
            MenuItem::new("Close", Command::CloseTab),
            MenuItem::new("Close Others", Command::CloseOtherTabs),
            MenuItem::new("Close All", Command::CloseAllTabs),
            MenuItem::Separator,
        ],
        _ => Vec::new(),
    };
    let file_items = [
        file_item("Copy Relative Path", Command::CopyRelativePath),
        file_item("Copy Path", Command::CopyPath),
        file_item(reveal, Command::RevealInFinder),
        MenuItem::Separator,
        file_item("File History: Compare", Command::CompareFileHistory),
    ];
    tab_items.into_iter().chain(file_items).collect()
}

impl App {
    /// A right-click at `at` on tab `index` of group `g`: focus and activate it, open its menu
    /// under the pointer (on the row below, as VS Code does, so the tab bar stays visible and
    /// another tab's right-click lands on that tab).
    pub(super) fn open_tab_menu(&mut self, g: crate::layout::GroupId, index: usize, at: (u16, u16)) {
        self.focus_group(g);
        self.activate_tab(index);
        let has_file = self.tab_path_text(g, index).is_some();
        self.open_context_menu((at.0, at.1.saturating_add(1)), menu_for(MenuTarget::Tab { has_file }));
    }

    /// A right-click at `at` in the text of group `g`: focus the group (selections untouched) and
    /// open the editor menu at the pointer for the active file. Only on a text tab's text area
    /// (not a shell, diff or hex tab, the gutter, a scroll bar or the banner, which are other hits).
    pub(super) fn open_editor_menu(&mut self, g: crate::layout::GroupId, at: (u16, u16)) {
        let in_text = self.any_group(g).is_some_and(|group| group.active_tab().is_some())
            && self.hits.group(g).is_some_and(|h| {
                let p = ratatui::layout::Position::new(at.0, at.1);
                h.text.contains(p) && !h.merge_buttons.iter().any(|(r, _, _)| r.contains(p))
            });
        if !in_text || crate::group::is_terminal_group(g) {
            return;
        }
        self.focus_group(g);
        self.ui.focus = super::Focus::Editor;
        let has_file = self
            .any_group(g)
            .is_some_and(|group| self.tab_path_text(g, group.active).is_some());
        self.open_context_menu(at, menu_for(MenuTarget::Editor { has_file }));
    }

    /// A right-click at `at` on the Explorer row of `path`: commit a rename in progress, select
    /// the row, focus the explorer and open the row's menu at the pointer.
    pub(super) fn open_explorer_menu(&mut self, path: std::path::PathBuf, at: (u16, u16)) {
        if self.inline_rename.is_some() {
            self.commit_inline_rename();
        }
        let is_dir = self.explorer.find(&path).is_some_and(|e| e.is_dir);
        self.ui.focus = super::Focus::SidePanel;
        self.explorer.selected = Some(path);
        self.open_context_menu(at, menu_for(MenuTarget::ExplorerRow { is_dir }));
    }

    /// Opens a menu of `items` at the screen cell `anchor` (the pointer), replacing any open one.
    pub fn open_context_menu(&mut self, anchor: (u16, u16), items: Vec<MenuItem>) {
        self.close_hover();
        self.close_peek();
        self.close_code_actions();
        self.clear_tab_tip();
        self.context_menu = Some(ContextMenu::new(anchor, items));
        self.needs_redraw = true;
    }

    pub(super) fn close_context_menu(&mut self) {
        if self.context_menu.take().is_some() {
            self.needs_redraw = true;
        }
    }

    /// A key while the menu is open: its own bindings only.
    pub(super) fn context_menu_key(&mut self, key: KeyEvent) {
        if let Some(cmd @ Command::ContextMenu(_)) = self.keymap.lookup(&key, super::Context::ContextMenu) {
            self.execute(cmd);
        }
    }

    pub(super) fn context_menu_command(&mut self, c: ContextMenuCommand) {
        let Some(menu) = &mut self.context_menu else { return };
        match c {
            ContextMenuCommand::Up => menu.move_by(-1),
            ContextMenuCommand::Down => menu.move_by(1),
            ContextMenuCommand::Accept => {
                let cmd = menu.selected_command();
                self.run_menu_command(cmd);
            }
            ContextMenuCommand::Close => self.close_context_menu(),
        }
        self.needs_redraw = true;
    }

    /// Tests: selects the open menu's item running `cmd` and accepts it as Enter would; panics
    /// when no menu is open or none of its enabled items runs `cmd`.
    #[cfg(test)]
    pub fn test_pick_menu(&mut self, cmd: Command) {
        let menu = self.context_menu.as_mut().expect("a context menu is open");
        let i = menu
            .items
            .iter()
            .position(|item| item.runnable() == Some(cmd))
            .unwrap_or_else(|| panic!("the menu has no enabled {cmd:?}"));
        assert!(menu.select(i));
        self.test_execute(Command::ContextMenu(ContextMenuCommand::Accept));
    }

    /// Closes the menu, then runs `cmd` (when there is one).
    fn run_menu_command(&mut self, cmd: Option<Command>) {
        if let Some(cmd) = cmd {
            self.close_context_menu();
            self.execute(cmd);
        }
    }

    /// Every mouse event while the menu is open; true when consumed (all of them are).
    pub(super) fn context_menu_mouse(&mut self, m: &MouseEvent, hit: Hit) -> bool {
        let Some(menu) = &mut self.context_menu else {
            return false;
        };
        let item = (hit == Hit::ContextMenu)
            .then(|| self.hits.context_menu.and_then(|h| h.item_at(m.row)))
            .flatten();
        match m.kind {
            MouseEventKind::Moved => {
                if let Some(i) = item
                    && menu.select(i)
                {
                    self.needs_redraw = true;
                }
            }
            MouseEventKind::Down(MouseButton::Left) if item.is_some() => {
                let cmd = item.and_then(|i| menu.command_at(i));
                self.run_menu_command(cmd);
            }
            // A right press elsewhere closes the menu and acts as usual (a tab's right-click
            // opens its own menu in its place).
            MouseEventKind::Down(MouseButton::Right) if hit != Hit::ContextMenu => {
                self.close_context_menu();
                return false;
            }
            MouseEventKind::Down(_) if hit != Hit::ContextMenu => self.close_context_menu(),
            MouseEventKind::ScrollUp
            | MouseEventKind::ScrollDown
            | MouseEventKind::ScrollLeft
            | MouseEventKind::ScrollRight => self.close_context_menu(),
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pending_menu_offers_discard_review() {
        let items = review_items(ReviewSpot::Pending);
        assert!(items.iter().any(|i| matches!(
            i,
            MenuItem::Item { label, command: Command::ReviewDiscardPending, .. } if label == "Discard Review"
        )));
    }

    #[test]
    fn the_conflict_menu_resolves_using_either_side() {
        let items: Vec<_> = menu_for(MenuTarget::Conflict)
            .into_iter()
            .filter_map(|i| match i {
                MenuItem::Item {
                    label,
                    command,
                    enabled,
                } => Some((label, command, enabled)),
                MenuItem::Separator => None,
            })
            .collect();
        assert_eq!(
            items,
            [
                ("Resolve Using Ours".to_string(), Command::ResolveOurs, true),
                ("Resolve Using Theirs".to_string(), Command::ResolveTheirs, true),
            ]
        );
    }

    #[test]
    fn menu_commands_are_listed_with_the_palette_commands() {
        assert!(Command::all().contains(&Command::ContextMenu(ContextMenuCommand::Accept)));
    }

    #[test]
    fn tab_menu_is_the_close_items_then_the_editor_menu() {
        let tab = menu_for(MenuTarget::Tab { has_file: true });
        let close: Vec<_> = tab.iter().take(3).filter_map(MenuItem::runnable).collect();
        assert_eq!(
            close,
            [Command::CloseTab, Command::CloseOtherTabs, Command::CloseAllTabs]
        );
        assert_eq!(tab[3], MenuItem::Separator);
        assert_eq!(tab[4..], menu_for(MenuTarget::Editor { has_file: true }));
    }

    #[test]
    fn file_items_follow_has_file() {
        let enabled = |has_file| -> Vec<(String, bool)> {
            menu_for(MenuTarget::Editor { has_file })
                .iter()
                .filter_map(|i| match i {
                    MenuItem::Item { label, enabled, .. } => Some((label.clone(), *enabled)),
                    MenuItem::Separator => None,
                })
                .collect()
        };
        let with = enabled(true);
        assert_eq!(with.len(), 4);
        assert!(with.iter().all(|(_, e)| *e));
        assert_eq!(with[0].0, "Copy Relative Path");
        assert_eq!(with[3].0, "File History: Compare");
        assert!(enabled(false).iter().all(|(_, e)| !*e));
    }
}
