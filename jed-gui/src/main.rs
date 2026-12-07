//! `jed-gui`: jed in a native window drawn with gpui. One window draws every view the terminal UI
//! has (the editor, tabs and groups, the side panel, the bottom panel, the terminal area, popups,
//! dialogs, the overlays and the status bar) over the same `App`, driven by gpui's keys, mouse
//! and input method.
//!
//! Start-up is `jed::gui::start` (the command line, settings, keymap), a tokio runtime held
//! entered for the program's whole life (background work spawns on it), then gpui's event loop
//! with the first window; each window's `Root` view owns its `App` (`windows.rs`). `docs/dev/gui.md` is the reference.

mod cell_glyphs;
mod dialog;
mod editor;
mod field;
mod find;
mod font;
#[cfg(test)]
mod gui_tests;
mod input;
mod keys;
mod markdown;
mod menu;
mod overlay;
mod panel;
mod popups;
mod root;
mod side;
mod side_review;
mod side_search;
mod side_tools;
mod status;
mod style;
mod terminal;
mod windows;

use std::process::ExitCode;

use gpui::{App, Menu, MenuItem, OsAction, SystemMenuType, actions};
use jed::gui::{Command, Loaded};

/// The app menu's name: the application name `jed` shares with the terminal UI.
const TITLE: &str = jed::APP;

// The menu's actions, wired to jed's commands (the Edit menu's undo / redo / clipboard reach the
// app even when gpui's dispatch, not jed's keymap, receives them: the input method's menu).
actions!(jed_gui, [Quit, Undo, Redo, Cut, Copy, Paste, SelectAll]);

/// The macOS menu bar: the app menu (Services, Quit) and an Edit menu for undo / redo and the
/// clipboard, each with its `OsAction` so the input method's menu items work too. Linux ignores
/// the menus.
fn app_menus() -> [Menu; 2] {
    [
        Menu::new(TITLE).items([
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Quit", Quit),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        ]),
    ]
}

/// Runs `cmd` on the active window's app as jed's keymap would; nothing when no window of ours
/// is active.
fn run_command(cmd: Command, cx: &mut App) {
    if let Some(window) = windows::active_root(cx) {
        let _ = window.update(cx, |root, _, cx| {
            root.app.run_command(cmd);
            root.turn(cx);
        });
    }
}

/// Registers the menu bar's actions: each runs its `Command` on the active window.
fn register_menu_actions(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| run_command(Command::Quit, cx));
    cx.on_action(|_: &Undo, cx| run_command(Command::Undo, cx));
    cx.on_action(|_: &Redo, cx| run_command(Command::Redo, cx));
    cx.on_action(|_: &Cut, cx| run_command(Command::Cut, cx));
    cx.on_action(|_: &Copy, cx| run_command(Command::Copy, cx));
    cx.on_action(|_: &Paste, cx| run_command(Command::Paste, cx));
    cx.on_action(|_: &SelectAll, cx| run_command(Command::SelectAll, cx));
    cx.set_menus(app_menus());
}

fn main() -> ExitCode {
    let (process, loaded) = match jed::gui::start() {
        Ok(started) => started,
        Err(code) => return code,
    };
    // Backs up every window's dirty buffers and removes the task sockets if jed panics.
    jed::gui::install_panic_hook();
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("jed-gui: can't start runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    // Entered while gpui runs: the app's background work and timers need it.
    let _entered = runtime.enter();
    // No keyboard protocol to ask for: gpui reports every key.
    let mut app = loaded.into_app_gui();
    app.begin();
    let events = app.detach_events();
    let system_mono = font::system_monospace();
    gpui_platform::application().run(move |cx: &mut App| {
        // The program lives while a window is open.
        cx.on_window_closed(|cx, _| {
            windows::prune(cx);
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let loader: windows::Loader = std::sync::Arc::new(move |path, file| Loaded::for_path(&process, path, file));
        windows::init(loader, system_mono, cx);
        register_menu_actions(cx);
        if let Err(e) = windows::open_window(app, Some(events), cx) {
            eprintln!("jed-gui: cannot open a window: {e:#}");
            cx.quit();
            return;
        }
        cx.activate(true);
    });
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The app menu has Quit; the Edit menu has Undo / Redo, a separator and the clipboard items,
    /// each with its `OsAction` where macOS knows one.
    #[test]
    fn the_menus_hold_quit_and_the_edit_actions() {
        fn item<'a>(menu: &'a Menu, name: &str) -> &'a MenuItem {
            menu.items
                .iter()
                .find(|i| matches!(i, MenuItem::Action { name: n, .. } if n == name))
                .unwrap_or_else(|| panic!("{name} in {}", menu.name))
        }
        fn os(item: &MenuItem) -> Option<OsAction> {
            match item {
                MenuItem::Action { os_action, .. } => *os_action,
                _ => None,
            }
        }
        let [app, edit] = app_menus();
        assert_eq!(app.name, "jed");
        assert!(matches!(item(&app, "Quit"), MenuItem::Action { .. }));
        assert_eq!(edit.name, "Edit");
        for (name, action) in [
            ("Undo", Some(OsAction::Undo)),
            ("Redo", Some(OsAction::Redo)),
            ("Cut", Some(OsAction::Cut)),
            ("Copy", Some(OsAction::Copy)),
            ("Paste", Some(OsAction::Paste)),
            ("Select All", Some(OsAction::SelectAll)),
        ] {
            assert!(os(item(&edit, name)) == action, "{name}");
        }
        assert!(
            edit.items.iter().any(|i| matches!(i, MenuItem::Separator)),
            "Undo / Redo apart from the clipboard"
        );
    }
}
