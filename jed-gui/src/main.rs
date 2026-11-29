//! `jed-gui`: jed in a native window drawn with gpui. This is the groundwork: an empty window
//! titled "jed" that quits when it closes. The editor, over `jed`'s `App`, comes in later subtasks.

use gpui::{
    App, Bounds, Context, SharedString, TitlebarOptions, Window, WindowBounds, WindowOptions, div, prelude::*, px, size,
};

/// The window's title: the application name `jed` shares with the terminal UI.
const TITLE: &str = jed::APP;

/// The root view: nothing drawn yet.
struct Root;

impl Render for Root {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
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

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        // The app lives while a window is open.
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1000.), px(700.)), cx);
        if let Err(e) = cx.open_window(window_options(bounds), |_, cx| cx.new(|_| Root)) {
            eprintln!("jed-gui: cannot open a window: {e:#}");
            cx.quit();
            return;
        }
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Bounds, TestAppContext, point};

    #[test]
    fn the_window_is_titled_jed() {
        let options = window_options(Bounds::new(point(px(0.), px(0.)), size(px(10.), px(10.))));
        assert_eq!(options.titlebar.and_then(|t| t.title).as_deref(), Some("jed"));
    }

    #[gpui::test]
    fn the_root_view_builds_in_a_test_window(cx: &mut TestAppContext) {
        cx.add_window(|_, _| Root);
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
    }
}
