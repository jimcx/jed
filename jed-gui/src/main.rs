//! `jed-gui`: jed in a native window drawn with gpui. The window shows the active group's active
//! text tab: the same `App` as the terminal UI runs behind it, driven by gpui's keys, mouse and
//! input method; the other tab kinds, tabs, panels and popups come in later subtasks.
//!
//! Start-up is `jed::gui::load` (the command line, settings, keymap), a tokio runtime held
//! entered for the app's whole life (background work spawns on it), then gpui's event loop with
//! one window whose `Root` view owns the `App`.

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
mod terminal;

use std::process::ExitCode;

use gpui::{App, AppContext, Bounds, SharedString, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use root::Root;

/// The window's title: the application name `jed` shares with the terminal UI.
const TITLE: &str = jed::APP;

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
    let mut app = loaded.into_app(false);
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
}
