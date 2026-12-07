//! The process's windows: each is a [`Root`] over its own `App` on one workspace, all on the one
//! tokio runtime `main` enters. [`Windows`] (a gpui `Global`) lists them by workspace root and
//! holds how a workspace is loaded; [`open_workspace`] focuses the window on a folder or opens a
//! new one (the load runs in `spawn_blocking`); the menu's actions run on [`active_root`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    App, AppContext as _, Bounds, Global, Pixels, SharedString, TitlebarOptions, WindowBounds, WindowHandle,
    WindowOptions, point, px, size,
};
use jed::gui::{App as JedApp, EventSource, Loaded};

use crate::root::Root;

/// A file to open in a window and where: the command line's `(path, line:col)`.
pub type FileArg = (PathBuf, Option<(usize, usize)>);

/// How a workspace window's `Loaded` is made from its folder and file (blocking, so it runs in
/// `spawn_blocking`): the process's `Loaded::for_path`; tests give a scratch start.
pub type Loader = Arc<dyn Fn(PathBuf, Option<FileArg>) -> Result<Loaded, String> + Send + Sync>;

/// How far a new window sits from the one it opens beside.
const CASCADE: f32 = 28.;

/// The window registry.
pub struct Windows {
    loader: Loader,
    system_mono: Option<String>,
    /// Each open window's workspace root (as the `App` has it) and its handle.
    entries: Vec<(PathBuf, WindowHandle<Root>)>,
    /// Folders whose window is loading, so a second request for one doesn't open two.
    loading: Vec<PathBuf>,
}

impl Global for Windows {}

/// Makes the registry. Call once, before the first window.
pub fn init(loader: Loader, system_mono: Option<String>, cx: &mut App) {
    cx.set_global(Windows {
        loader,
        system_mono,
        entries: Vec::new(),
        loading: Vec::new(),
    });
}

impl Windows {
    /// The open windows' roots, in the order they opened.
    // Used by the Window menu and Open Recent's marks (later subtasks).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn roots(&self, cx: &App) -> Vec<PathBuf> {
        self.live(cx).map(|(root, _)| root.clone()).collect()
    }

    /// The window on `root`.
    pub fn window_for(&self, root: &Path, cx: &App) -> Option<WindowHandle<Root>> {
        self.live(cx).find(|(r, _)| r == root).map(|(_, w)| *w)
    }

    /// Whether a window on `path` is loading (tests: a request for an open folder starts no load).
    #[cfg(test)]
    pub fn is_loading(&self, path: &Path) -> bool {
        self.loading.iter().any(|p| p == path)
    }

    fn live<'a>(&'a self, cx: &'a App) -> impl Iterator<Item = &'a (PathBuf, WindowHandle<Root>)> {
        let open = cx.windows();
        self.entries.iter().filter(move |(_, w)| open.contains(&(*w).into()))
    }
}

/// Forgets windows that have closed (`on_window_closed`).
pub fn prune(cx: &mut App) {
    let open = cx.windows();
    if let Some(windows) = registry(cx) {
        windows.entries.retain(|(_, w)| open.contains(&(*w).into()));
    }
}

/// The window's title when it opens: its identity's (`Identity::title_text`).
pub(crate) fn first_title(app: &JedApp) -> String {
    app.identity.title_text()
}

pub(crate) fn window_options(bounds: Bounds<Pixels>, title: String) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(SharedString::from(title)),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Where a new window opens: beside the active window, else centered.
fn new_bounds(cx: &mut App) -> Bounds<Pixels> {
    let beside = cx
        .active_window()
        .and_then(|w| w.update(cx, |_, window, _| window.bounds()).ok());
    match beside {
        Some(mut bounds) => {
            bounds.origin += point(px(CASCADE), px(CASCADE));
            bounds
        }
        None => Bounds::centered(None, size(px(1000.), px(700.)), cx),
    }
}

/// Opens a window on `app` (started: `App::begin`; `events` its detached results) and registers
/// it. The window is titled from the app's identity; its `App` is shut down when the program
/// quits.
pub fn open_window(app: JedApp, events: Option<EventSource>, cx: &mut App) -> gpui::Result<WindowHandle<Root>> {
    let bounds = new_bounds(cx);
    let title = first_title(&app);
    let root_path = app.workspace.root.clone();
    let system_mono = cx.try_global::<Windows>().and_then(|w| w.system_mono.clone());
    let handle = cx.open_window(window_options(bounds, title), |window, cx| {
        let root = cx.new(|cx| {
            let mut root = Root::new(app, events, cx);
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
    })?;
    if let Some(windows) = registry(cx) {
        windows.entries.push((root_path, handle));
    }
    Ok(handle)
}

/// The `Root` of the active window, if it is one of ours.
pub fn active_root(cx: &App) -> Option<WindowHandle<Root>> {
    cx.active_window()?.downcast::<Root>()
}

/// Opens `path` as a workspace: the window on that folder is activated (and shows `file` when
/// given); otherwise the workspace loads off-thread and a new window opens on it, beside the
/// active one. A load that fails is logged. A request for a folder already loading is dropped.
// The entry point of the menus, the hand-off and Open Recent (later subtasks).
#[cfg_attr(not(test), allow(dead_code))]
pub fn open_workspace(path: PathBuf, file: Option<FileArg>, cx: &mut App) {
    let Some(windows) = cx.try_global::<Windows>() else {
        return;
    };
    let path = std::path::absolute(&path).unwrap_or(path);
    if let Some(handle) = windows.window_for(&path, cx) {
        show(handle, file, cx);
        return;
    }
    if windows.loading.contains(&path) {
        tracing::info!(path = %path.display(), "workspace already loading");
        return;
    }
    let loader = windows.loader.clone();
    if let Some(windows) = registry(cx) {
        windows.loading.push(path.clone());
    }
    cx.spawn(async move |cx| {
        let (load_path, load_file) = (path.clone(), file.clone());
        // gpui's test scheduler fails a test whose task is woken from a tokio thread, so tests
        // load on gpui's own executor.
        #[cfg(test)]
        let result = cx
            .background_executor()
            .spawn(async move { loader(load_path, load_file) })
            .await;
        #[cfg(not(test))]
        let result = tokio::task::spawn_blocking(move || loader(load_path, load_file))
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
        cx.update(|cx| {
            if let Some(windows) = registry(cx) {
                windows.loading.retain(|p| p != &path);
            }
            match result {
                Ok(loaded) => opened(loaded, file, cx),
                Err(e) => tracing::warn!(path = %path.display(), error = %e, "can't open the workspace"),
            }
        });
    })
    .detach();
}

/// A loaded workspace: its window, or if the folder turned out to have one already (the path was
/// spelled differently), that window.
fn opened(loaded: Loaded, file: Option<FileArg>, cx: &mut App) {
    let mut app = loaded.into_app_gui();
    let existing = cx
        .try_global::<Windows>()
        .and_then(|w| w.window_for(&app.workspace.root, cx));
    if let Some(handle) = existing {
        show(handle, file, cx);
        return;
    }
    app.begin();
    let events = (!cfg!(test)).then(|| app.detach_events());
    if let Err(e) = open_window(app, events, cx) {
        tracing::error!(error = %e, "can't open a window");
        return;
    }
    cx.activate(true);
}

/// Raises `handle`'s window, and opens `file` there.
fn show(handle: WindowHandle<Root>, file: Option<FileArg>, cx: &mut App) {
    let _ = handle.update(cx, |root, window, cx| {
        if let Some((path, goto)) = file {
            root.app.open_path(path, goto);
            root.turn(cx);
        }
        window.activate_window();
    });
}

/// The registry, if `init` has run.
fn registry(cx: &mut App) -> Option<&mut Windows> {
    cx.has_global::<Windows>().then(|| cx.global_mut::<Windows>())
}
