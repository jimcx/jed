//! `jed-gui`: jed in a native window drawn with gpui. Each window draws every view the terminal UI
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
mod image;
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
actions!(
    jed_gui,
    [
        Quit,
        NewWindow,
        CloseWindow,
        Minimize,
        Zoom,
        Undo,
        Redo,
        Cut,
        Copy,
        Paste,
        SelectAll
    ]
);

/// The macOS menu bar: the app menu (Services, Quit), File (New Window, Close Window), an Edit
/// menu for undo / redo and the clipboard (each with its `OsAction` so the input method's menu
/// items work too) and the Window menu (Minimize, Zoom; macOS lists the windows). Linux ignores
/// the menus.
fn app_menus() -> [Menu; 4] {
    [
        Menu::new(TITLE).items([
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Quit", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Window", NewWindow),
            MenuItem::action("Close Window", CloseWindow),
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
        // gpui makes the menu named `Window` the system's window menu: macOS lists every window
        // under its title after these items.
        Menu::new("Window").items([MenuItem::action("Minimize", Minimize), MenuItem::action("Zoom", Zoom)]),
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
    cx.on_action(|_: &Quit, cx| windows::quit(cx));
    cx.on_action(|_: &NewWindow, cx| windows::new_window(cx));
    cx.on_action(|_: &CloseWindow, cx| run_command(Command::CloseWindow, cx));
    cx.on_action(|_: &Minimize, cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, _| window.minimize_window());
        }
    });
    cx.on_action(|_: &Zoom, cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, _| window.zoom_window());
        }
    });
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
    let system_mono = font::system_monospace();
    // Single instance: a second `jed-gui` hands its folder or file to this one over `gui.sock`.
    // Without the socket (it can't be made) this is just the one process.
    let (hand_offs, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let instance = jed::gui::instance_socket().and_then(|socket| {
        jed::gui::serve_instance(&socket, move |request, responder| {
            let _ = hand_offs.send((request, responder));
        })
    });
    if let Err(e) = &instance {
        tracing::warn!(error = %e, "single instance off: can't listen on gui.sock");
    }
    let application = gpui_platform::application();
    application.on_reopen(windows::reopen);
    // Files from Finder (Open With, a Dock drop, `open -a`): on a cold launch AppKit delivers
    // them before the run callback, so the first window waits for them (as Zed's does).
    let (url_tx, mut url_rx) = tokio::sync::mpsc::unbounded_channel::<Vec<String>>();
    application.on_open_urls(move |urls| {
        let _ = url_tx.send(urls);
    });
    application.run(move |cx: &mut App| {
        cx.spawn(async move |cx| {
            while let Some((request, responder)) = requests.recv().await {
                cx.update(|cx| windows::route(request.path, request.at, cx));
                responder.answer(jed::gui::Reply::opened());
            }
        })
        .detach();
        // The program lives while a window is open.
        cx.on_window_closed(|cx, _| {
            windows::closed(cx);
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let loader: windows::Loader = std::sync::Arc::new(move |path, file| Loaded::for_path(&process, path, file));
        windows::init(loader, system_mono, cx);
        register_menu_actions(cx);
        let mut pending = Vec::new();
        while let Ok(urls) = url_rx.try_recv() {
            pending.extend(urls);
        }
        // The loaded workspace is only started when it is the first window.
        let first = move || {
            let mut app = loaded.into_app_gui();
            app.begin();
            let events = app.detach_events();
            (app, Some(events))
        };
        let opening = windows::launch(pending, first, cx);
        cx.spawn(async move |cx| {
            while let Some(urls) = url_rx.recv().await {
                cx.update(|cx| windows::open_urls(urls, cx));
            }
        })
        .detach();
        let Some(opening) = opening else {
            cx.activate(true);
            return;
        };
        cx.spawn(async move |cx| match opening.await {
            Ok(_) => cx.update(|cx| cx.activate(true)),
            Err(e) => {
                eprintln!("jed-gui: cannot open a window: {e:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The macOS bundle's `Info.plist` template names this binary and the icon, never claims a
    /// default handler, and has the version placeholder `scripts/bundle-macos` fills.
    #[test]
    fn the_macos_info_plist_template_matches_the_binary_and_icon() {
        let plist = include_str!("../../assets/macos/Info.plist");
        let value = |key: &str| {
            let rest = plist
                .split(&format!("<key>{key}</key>"))
                .nth(1)
                .unwrap_or_else(|| panic!("{key}"));
            let rest = rest
                .trim_start()
                .strip_prefix("<string>")
                .unwrap_or_else(|| panic!("{key} string"));
            rest.split("</string>").next().unwrap().to_string()
        };
        let manifest = include_str!("../Cargo.toml");
        assert!(manifest.contains("name = \"jed-gui\""));
        assert_eq!(value("CFBundleExecutable"), "jed-gui");
        assert_eq!(value("CFBundleIconFile"), "jed");
        assert!(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/jed.icns")).exists());
        assert_eq!(value("CFBundleIdentifier"), "io.github.jimcx.jed");
        assert_eq!(value("CFBundlePackageType"), "APPL");
        assert_eq!(value("CFBundleShortVersionString"), "@VERSION@");
        assert_eq!(value("CFBundleVersion"), "@BUILD@");
        let types = plist.matches("<key>LSItemContentTypes</key>").count();
        assert_eq!(types, 2);
        assert_eq!(plist.matches("<string>Alternate</string>").count(), types);
        for t in [
            "public.plain-text",
            "public.source-code",
            "public.script",
            "public.data",
            "public.folder",
        ] {
            assert!(plist.contains(&format!("<string>{t}</string>")), "{t}");
        }
    }
    /// The app menu has Quit; the Edit menu has Undo / Redo, a separator and the clipboard items,
    /// each with its `OsAction` where macOS knows one.
    #[test]
    fn the_menus_hold_quit_the_windows_and_the_edit_actions() {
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
        let [app, file, edit, window] = app_menus();
        assert_eq!(app.name, "jed");
        assert!(matches!(item(&app, "Quit"), MenuItem::Action { .. }));
        assert_eq!(file.name, "File");
        for name in ["New Window", "Close Window"] {
            assert!(matches!(item(&file, name), MenuItem::Action { .. }), "{name}");
        }
        assert_eq!(window.name, "Window", "gpui's system window menu is named exactly so");
        for name in ["Minimize", "Zoom"] {
            assert!(matches!(item(&window, name), MenuItem::Action { .. }), "{name}");
        }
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
