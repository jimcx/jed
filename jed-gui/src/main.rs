//! `jed-gui`: jed in a native window drawn with gpui. One window draws every view the terminal UI
//! has (the editor, tabs and groups, the side panel, the bottom panel, the terminal area, popups,
//! dialogs, the overlays and the status bar) over the same `App`, driven by gpui's keys, mouse
//! and input method.
//!
//! Start-up is `jed::gui::load` (the command line, settings, keymap), a tokio runtime held
//! entered for the app's whole life (background work spawns on it), then gpui's event loop with
//! one window whose `Root` view owns the `App`. `docs/dev/gui.md` is the reference.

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

use std::process::ExitCode;

use gpui::{
    App, AppContext, Bounds, Menu, MenuItem, OsAction, SharedString, SystemMenuType, TitlebarOptions, WindowBounds,
    WindowOptions, actions, px, size,
};
use jed::gui::Command;
use root::Root;

/// The window's title: the application name `jed` shares with the terminal UI.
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

/// Runs `cmd` on the root's app as jed's keymap would.
fn run_command(root: &gpui::Entity<Root>, cmd: Command, cx: &mut App) {
    root.update(cx, |root, cx| {
        root.app.run_command(cmd);
        root.turn(cx);
    });
}

/// Registers the menu bar's actions: each runs its `Command` through the root.
fn register_menu_actions(root: gpui::Entity<Root>, cx: &mut App) {
    cx.on_action({
        let root = root.clone();
        move |_: &Quit, cx| run_command(&root, Command::Quit, cx)
    });
    cx.on_action({
        let root = root.clone();
        move |_: &Undo, cx| run_command(&root, Command::Undo, cx)
    });
    cx.on_action({
        let root = root.clone();
        move |_: &Redo, cx| run_command(&root, Command::Redo, cx)
    });
    cx.on_action({
        let root = root.clone();
        move |_: &Cut, cx| run_command(&root, Command::Cut, cx)
    });
    cx.on_action({
        let root = root.clone();
        move |_: &Copy, cx| run_command(&root, Command::Copy, cx)
    });
    cx.on_action({
        let root = root.clone();
        move |_: &Paste, cx| run_command(&root, Command::Paste, cx)
    });
    cx.on_action({
        let root = root.clone();
        move |_: &SelectAll, cx| run_command(&root, Command::SelectAll, cx)
    });
    cx.set_menus(app_menus());
}

/// How the one window opens: `bounds`, titled [`TITLE`].
fn window_options(bounds: Bounds<gpui::Pixels>) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(SharedString::from(TITLE)),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn main() -> ExitCode {
    let loaded = match jed::gui::load() {
        Ok(loaded) => loaded,
        Err(code) => return code,
    };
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
        // The app lives while a window is open.
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1000.), px(700.)), cx);
        let opened = cx.open_window(window_options(bounds), |window, cx| {
            let root = cx.new(|cx| {
                let mut root = Root::new(app, Some(events), cx);
                root.system_mono = system_mono;
                root
            });
            register_menu_actions(root.clone(), cx);
            let focus = root.read(cx).focus.clone();
            window.focus(&focus, cx);
            // The language servers and terminals end with the program.
            let quitting = root.clone();
            cx.on_app_quit(move |cx| {
                quitting.update(cx, |root, _| root.shutdown());
                async {}
            })
            .detach();
            root
        });
        if let Err(e) = opened {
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
    use gpui::point;

    #[test]
    fn the_window_is_titled_jed() {
        let options = window_options(Bounds::new(point(px(0.), px(0.)), size(px(10.), px(10.))));
        assert_eq!(options.titlebar.and_then(|t| t.title).as_deref(), Some("jed"));
    }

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
