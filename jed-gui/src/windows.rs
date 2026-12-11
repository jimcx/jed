//! The process's windows: each is a [`Root`] over its own `App` on one workspace, all on the one
//! tokio runtime `main` enters. [`Windows`] (a gpui `Global`) lists them by workspace root and
//! holds how a workspace is loaded; [`open_workspace`] focuses the window on a folder or opens a
//! new one (the load runs in `spawn_blocking`); the menu's actions run on [`active_root`].

use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, AppContext as _, Bounds, EntityId, Global, PathPromptOptions, Pixels, SharedString, Task, TitlebarOptions,
    WindowBounds, WindowHandle, WindowOptions, point, px, size,
};
use jed::gui::{App as JedApp, EventSource, Loaded, WindowRoots};

use crate::root::Root;

/// A file to open in a window and where: the command line's `(path, line:col)`.
pub type FileArg = (PathBuf, Option<(usize, usize)>);

/// How a workspace window's `Loaded` is made from its folder and file (blocking, so it runs in
/// `spawn_blocking`): the process's `Loaded::for_path`; tests give a scratch start.
pub type Loader = Arc<dyn Fn(PathBuf, Option<FileArg>) -> Result<Loaded, String> + Send + Sync>;

/// Asks for a folder: the native picker (`prompt_for_paths`, directories only), `None` when
/// cancelled. Tests answer it themselves.
pub type Picker = Arc<dyn Fn(&mut App) -> Pin<Box<dyn Future<Output = Option<PathBuf>>>>>;

/// The system's folder picker.
fn system_picker() -> Picker {
    Arc::new(|cx| {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open".into()),
        });
        Box::pin(async move { answer.await.ok()?.ok()??.into_iter().next() })
    })
}

/// A Quit in progress: the windows still to close, and the one being closed.
struct Walk {
    pending: VecDeque<WindowHandle<Root>>,
    current: Option<(WindowHandle<Root>, EntityId)>,
}

/// How far a new window sits from the one it opens beside.
const CASCADE: f32 = 28.;

/// The window registry.
pub struct Windows {
    loader: Loader,
    system_mono: Option<String>,
    /// Each open window's workspace root (as the `App` has it) and its handle.
    entries: Vec<(PathBuf, WindowHandle<Root>)>,
    /// Folders whose window is loading, with the files later requests asked for meanwhile (opened
    /// once the window is there), so a second request for one doesn't open two.
    loading: Vec<(PathBuf, Vec<FileArg>)>,
    /// `route`s whose target is still being resolved off-thread: they may yet open a window, so
    /// `quit_if_windowless` waits for them.
    resolving: usize,
    /// `entries`' roots, shared with every `App` (Open Recent's marks).
    shared: WindowRoots,
    /// New Window's folder picker.
    picker: Picker,
    /// Shutdowns of closed windows' `App`s (`Root::detach_shutdown`) the program waits for.
    shutdowns: Vec<Shutdown>,
    /// Tests: while set, a closing window's shutdown waits (it proves the close doesn't).
    #[cfg(test)]
    hold: Option<Hold>,
    /// Tests: how often `quit_if_windowless` quit.
    #[cfg(test)]
    quits: usize,
    /// Tests: `route` resolves this target only once the gate is released.
    #[cfg(test)]
    resolve_gate: Option<(PathBuf, Gate)>,
    /// The Quit walk, while one runs.
    walk: Option<Walk>,
}

/// Tests: a one-shot latch `route` waits on.
#[cfg(test)]
type Gate = Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Receiver<()>>>>;

impl Global for Windows {}

/// Makes the registry. Call once, before the first window.
pub fn init(loader: Loader, system_mono: Option<String>, cx: &mut App) {
    cx.set_global(Windows {
        loader,
        system_mono,
        entries: Vec::new(),
        loading: Vec::new(),
        resolving: 0,
        shared: WindowRoots::default(),
        picker: system_picker(),
        shutdowns: Vec::new(),
        #[cfg(test)]
        hold: None,
        #[cfg(test)]
        quits: 0,
        #[cfg(test)]
        resolve_gate: None,
        walk: None,
    });
}

/// Replaces the folder picker (tests answer it).
#[cfg(test)]
pub fn set_picker(picker: Picker, cx: &mut App) {
    if let Some(windows) = registry(cx) {
        windows.picker = picker;
    }
}

impl Windows {
    /// The open windows' roots, in the order they opened.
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
        self.loading.iter().any(|(p, _)| p == path)
    }

    /// Publishes the open windows' roots to the `App`s.
    fn share_roots(&self) {
        let roots = self.entries.iter().map(|(r, _)| r.clone()).collect();
        if let Ok(mut shared) = self.shared.lock() {
            *shared = roots;
        }
    }

    fn live<'a>(&'a self, cx: &'a App) -> impl Iterator<Item = &'a (PathBuf, WindowHandle<Root>)> {
        let open = cx.windows();
        self.entries.iter().filter(move |(_, w)| open.contains(&(*w).into()))
    }
}

/// A window closed (`on_window_closed`): forgets it, and goes on with the Quit walk when the
/// window it was waiting for is the one that went.
pub fn closed(cx: &mut App) {
    let open = cx.windows();
    let Some(windows) = registry(cx) else { return };
    windows.entries.retain(|(_, w)| open.contains(&(*w).into()));
    windows.share_roots();
    let waiting = windows
        .walk
        .as_ref()
        .and_then(|walk| walk.current)
        .is_some_and(|(w, _)| !open.contains(&w.into()));
    if waiting {
        walk_next(cx);
    }
}

/// New Window: asks for a folder and opens it (`open_workspace`); cancelling does nothing.
pub fn new_window(cx: &mut App) {
    let Some(picker) = cx.try_global::<Windows>().map(|w| w.picker.clone()) else {
        return;
    };
    let answer = picker(cx);
    cx.spawn(async move |cx| {
        if let Some(path) = answer.await {
            cx.update(|cx| open_workspace(path, None, cx));
        }
    })
    .detach();
}

/// Quit: closes the windows one at a time, the active one first. Each saves and asks about its
/// own unsaved files; a Cancel in any stops the walk and leaves the rest open. A Quit during a
/// walk is ignored.
pub fn quit(cx: &mut App) {
    let active = active_root(cx);
    let mut order: VecDeque<WindowHandle<Root>> = cx.windows().into_iter().filter_map(|w| w.downcast()).collect();
    if let Some(i) = active.and_then(|a| order.iter().position(|w| *w == a))
        && let Some(first) = order.remove(i)
    {
        order.push_front(first);
    }
    let Some(windows) = registry(cx) else { return };
    if windows.walk.is_some() {
        return;
    }
    windows.walk = Some(Walk {
        pending: order,
        current: None,
    });
    walk_next(cx);
}

/// The walk's next window: raised, and asked to close. It closes at once when nothing is
/// unsaved (`closed` then goes on), else it shows its prompt and the walk waits for the answer.
fn walk_next(cx: &mut App) {
    loop {
        let next = registry(cx)
            .and_then(|w| w.walk.as_mut())
            .and_then(|walk| walk.pending.pop_front());
        let Some(handle) = next else {
            if let Some(windows) = registry(cx) {
                windows.walk = None;
            }
            return;
        };
        let Ok(entity) = handle.entity(cx) else { continue };
        if let Some(walk) = registry(cx).and_then(|w| w.walk.as_mut()) {
            walk.current = Some((handle, entity.entity_id()));
        }
        let asked = handle.update(cx, |root, window, cx| {
            window.activate_window();
            root.app.close_window();
            root.turn(cx);
        });
        if asked.is_ok() {
            return;
        }
    }
}

/// The window `root` was asked to close and didn't (its prompt was cancelled, a save failed):
/// the Quit walk stops.
pub fn close_cancelled(root: EntityId, cx: &mut App) {
    let walking = cx
        .try_global::<Windows>()
        .and_then(|w| w.walk.as_ref())
        .and_then(|walk| walk.current)
        .is_some_and(|(_, id)| id == root);
    if walking && let Some(windows) = registry(cx) {
        windows.walk = None;
    }
}

/// The window's title when it opens: its identity's (`Identity::title_text`).
pub(crate) fn first_title(app: &JedApp) -> String {
    app.identity.title_text()
}

/// The windows' application id: the Wayland `app_id` (X11 `WM_CLASS`). gpui's Wayland
/// `activate_window` asks the compositor for focus only when the window has one, so without it
/// Open Recent or a hand-off to an open workspace can't raise that window.
pub(crate) const APP_ID: &str = "jed";

pub(crate) fn window_options(bounds: Bounds<Pixels>, title: String) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        app_id: Some(APP_ID.to_string()),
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
/// quits. gpui creates the window asynchronously: the task resolves once it exists and is
/// registered.
pub fn open_window(app: JedApp, events: Option<EventSource>, cx: &mut App) -> Task<gpui::Result<WindowHandle<Root>>> {
    let bounds = new_bounds(cx);
    let title = first_title(&app);
    let root_path = app.workspace.root.clone();
    let system_mono = cx.try_global::<Windows>().and_then(|w| w.system_mono.clone());
    let mut app = app;
    if let Some(windows) = cx.try_global::<Windows>() {
        app.set_window_roots(windows.shared.clone());
    }
    let created = cx.open_window(window_options(bounds, title), |window, cx| {
        let root = cx.new(|cx| {
            let mut root = Root::new(app, events, cx);
            root.system_mono = system_mono;
            root
        });
        let focus = root.read(cx).focus.clone();
        window.focus(&focus, cx);
        // The title bar's close button goes through the close path: unsaved files are asked
        // about, and the window stays unless that ends in a close.
        let closing = root.downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            let Some(closing) = closing.upgrade() else { return true };
            closing.update(cx, |root, cx| {
                if root.is_shut_down() {
                    return true;
                }
                root.app.close_window();
                root.turn(cx);
                false
            })
        });
        // The language servers and terminals end with the program.
        // Weak: a closed window's `Root` (and its `App`) must be freed, not kept by this.
        let quitting = root.downgrade();
        cx.on_app_quit(move |cx| {
            if let Some(quitting) = quitting.upgrade() {
                quitting.update(cx, |root, _| root.shutdown());
            }
            // The program's end: wait for the windows closed earlier too.
            wait_shutdowns(cx);
            async {}
        })
        .detach();
        root
    });
    cx.spawn(async move |cx| {
        let handle = created.await?;
        cx.update(|cx| {
            // A window closed in the gap (`closed` ran before it was registered) isn't.
            let open = cx.windows().contains(&handle.into());
            if open && let Some(windows) = registry(cx) {
                windows.entries.push((root_path, handle));
                windows.share_roots();
            }
        });
        Ok(handle)
    })
}

/// A closed window's `App` shutdown, until it has finished.
type Shutdown = Rc<RefCell<Option<Pin<Box<dyn Future<Output = ()>>>>>>;

/// Runs a closed window's `shutdown` (its `App` is not `Send`) as a task on the UI thread's
/// executor, polling it between frames; the program's end finishes it if still pending
/// (`wait_shutdowns`).
pub fn detach_shutdown(shutdown: Pin<Box<dyn Future<Output = ()>>>, cx: &mut App) {
    // Tests: gpui's test scheduler refuses wakes from tokio's threads, so the shutdown runs to
    // its end inside one poll (after the test's gate, when it set one).
    #[cfg(test)]
    let shutdown: Pin<Box<dyn Future<Output = ()>>> = {
        let hold = registry(cx).and_then(|w| w.hold.clone());
        Box::pin(async move {
            if let Some(hold) = hold {
                std::future::poll_fn(|task| {
                    let mut hold = hold.borrow_mut();
                    if hold.0 {
                        hold.1 = Some(task.waker().clone());
                        std::task::Poll::Pending
                    } else {
                        std::task::Poll::Ready(())
                    }
                })
                .await;
            }
            tokio::runtime::Handle::current().block_on(shutdown)
        })
    };
    let slot: Shutdown = Rc::new(RefCell::new(Some(shutdown)));
    if let Some(windows) = registry(cx) {
        windows.shutdowns.retain(|s| s.borrow().is_some());
        windows.shutdowns.push(slot.clone());
    }
    // The slot is polled from here and, at the end, from `wait_shutdowns`; whichever takes the
    // future out polls it, so it runs once.
    cx.spawn(async move |_| {
        std::future::poll_fn(|task| poll_slot(&slot, task)).await;
    })
    .detach();
}

fn poll_slot(slot: &Shutdown, task: &mut std::task::Context<'_>) -> std::task::Poll<()> {
    let Some(mut future) = slot.borrow_mut().take() else {
        return std::task::Poll::Ready(());
    };
    match future.as_mut().poll(task) {
        std::task::Poll::Ready(()) => std::task::Poll::Ready(()),
        std::task::Poll::Pending => {
            *slot.borrow_mut() = Some(future);
            std::task::Poll::Pending
        }
    }
}

/// A test's gate on closing windows' shutdowns: held while `.0`, and the waker to run on release.
#[cfg(test)]
pub type Hold = Rc<RefCell<(bool, Option<std::task::Waker>)>>;

/// Shutdowns of closed windows that haven't finished (tests).
#[cfg(test)]
pub fn pending_shutdowns(cx: &App) -> usize {
    cx.try_global::<Windows>()
        .map_or(0, |w| w.shutdowns.iter().filter(|s| s.borrow().is_some()).count())
}

/// Holds (`true`) or releases closing windows' shutdowns (tests).
#[cfg(test)]
pub fn hold_shutdowns(hold: Hold, cx: &mut App) {
    if let Some(windows) = registry(cx) {
        windows.hold = Some(hold);
    }
}

/// Blocks until every closed window's shutdown has finished (the program is ending, or a test
/// drives its runtime); returns how many were still pending.
pub fn wait_shutdowns(cx: &mut App) -> usize {
    let pending = registry(cx)
        .map(|w| std::mem::take(&mut w.shutdowns))
        .unwrap_or_default();
    let mut n = 0;
    for slot in pending {
        let future = slot.borrow_mut().take();
        if let Some(future) = future {
            n += 1;
            tokio::runtime::Handle::current().block_on(future);
        }
    }
    n
}

/// The `Root` of the active window, if it is one of ours.
pub fn active_root(cx: &App) -> Option<WindowHandle<Root>> {
    cx.active_window()?.downcast::<Root>()
}

/// Opens `path` as a workspace: the window on that folder is activated (and shows `file` when
/// given); otherwise the workspace loads off-thread and a new window opens on it, beside the
/// active one. A load that fails is logged. A request for a folder already loading waits for the
/// window and its file is opened there then.
pub fn open_workspace(path: PathBuf, file: Option<FileArg>, cx: &mut App) {
    let Some(windows) = cx.try_global::<Windows>() else {
        return;
    };
    let path = std::path::absolute(&path).unwrap_or(path);
    if let Some(handle) = windows.window_for(&path, cx) {
        show(handle, file, cx);
        return;
    }
    if let Some(i) = windows.loading.iter().position(|(p, _)| p == &path) {
        tracing::info!(path = %path.display(), "workspace already loading");
        if let Some(file) = file
            && let Some(windows) = registry(cx)
        {
            windows.loading[i].1.push(file);
        }
        return;
    }
    let loader = windows.loader.clone();
    if let Some(windows) = registry(cx) {
        windows.loading.push((path.clone(), Vec::new()));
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
        let waiting = cx.update(|cx| match result {
            Ok(loaded) => opened(loaded, file, path.clone(), cx),
            Err(e) => {
                let later = finish_loading(&path, cx);
                tracing::warn!(
                    path = %path.display(),
                    error = %e,
                    dropped_files = later.len(),
                    "can't open the workspace"
                );
                quit_if_windowless(cx);
                None
            }
        });
        // The folder stays in `loading` until its window exists, so a request meanwhile opens
        // no second one.
        if let Some(window) = waiting {
            let handle = window.await;
            let handle_failed = handle.is_err();
            cx.update(|cx| {
                let later = finish_loading(&path, cx);
                match handle {
                    Ok(handle) => {
                        for file in later {
                            show(handle, Some(file), cx);
                        }
                        cx.activate(true);
                    }
                    Err(e) => tracing::error!(
                        error = %e,
                        dropped_files = later.len(),
                        "can't open a window"
                    ),
                }
                if handle_failed {
                    quit_if_windowless(cx);
                }
            });
        }
    })
    .detach();
}

/// A launch whose only window never came (a Finder URL whose workspace can't load, or whose window
/// can't open) would leave the program running with none, and `on_window_closed` never fires:
/// quit, as closing the last window does.
fn quit_if_windowless(cx: &mut App) {
    let busy = registry(cx).is_some_and(|w| !w.loading.is_empty() || w.resolving > 0);
    if busy || !cx.windows().is_empty() {
        return;
    }
    #[cfg(test)]
    if let Some(w) = registry(cx) {
        w.quits += 1;
    }
    cx.quit();
}

/// Takes `path` out of `loading`: the files later requests asked for meanwhile.
fn finish_loading(path: &Path, cx: &mut App) -> Vec<FileArg> {
    let Some(windows) = registry(cx) else { return Vec::new() };
    match windows.loading.iter().position(|(p, _)| p == path) {
        Some(i) => windows.loading.remove(i).1,
        None => Vec::new(),
    }
}

/// A loaded workspace: its window (the task resolves when it exists), or if the folder turned
/// out to have one already (the path was spelled differently), that window and no task.
fn opened(
    loaded: Loaded,
    file: Option<FileArg>,
    path: PathBuf,
    cx: &mut App,
) -> Option<Task<gpui::Result<WindowHandle<Root>>>> {
    let mut app = loaded.into_app_gui();
    let existing = cx
        .try_global::<Windows>()
        .and_then(|w| w.window_for(&app.workspace.root, cx));
    if let Some(handle) = existing {
        let later = finish_loading(&path, cx);
        for file in file.into_iter().chain(later) {
            show(handle, Some(file), cx);
        }
        return None;
    }
    app.begin();
    let events = (!cfg!(test)).then(|| app.detach_events());
    Some(open_window(app, events, cx))
}

/// A hand-off from a second `jed-gui` (or any request for a folder or file): the window on a
/// folder is focused; a file opens in the window of the deepest open root holding it, else in a
/// window on the folder `jed-gui <file>` would pick (`jed::gui::route_target`).
pub fn route(target: PathBuf, at: Option<(usize, usize)>, cx: &mut App) {
    let roots = cx.try_global::<Windows>().map(|w| w.roots(cx)).unwrap_or_default();
    #[cfg(test)]
    let gate = cx
        .try_global::<Windows>()
        .and_then(|w| w.resolve_gate.clone())
        .filter(|(path, _)| path == &target)
        .map(|(_, gate)| gate);
    if let Some(windows) = registry(cx) {
        windows.resolving += 1;
    }
    cx.spawn(async move |cx| {
        #[cfg(test)]
        if let Some(gate) = gate {
            let waiting = gate.lock().unwrap().take();
            if let Some(waiting) = waiting {
                let _ = waiting.await;
            }
        }
        let resolve = move || jed::gui::route_target(&target, &roots);
        // Tests resolve on gpui's own executor (a tokio wake fails its scheduler).
        #[cfg(test)]
        let resolved = Some(cx.background_executor().spawn(async move { resolve() }).await);
        #[cfg(not(test))]
        let resolved = tokio::task::spawn_blocking(resolve).await.ok();
        cx.update(|cx| {
            if let Some((root, file)) = resolved {
                open_workspace(root, file.map(|f| (f, at)), cx);
            }
            if let Some(windows) = registry(cx) {
                windows.resolving = windows.resolving.saturating_sub(1);
            }
            quit_if_windowless(cx);
        });
    })
    .detach();
}

/// A Dock click with no window open (macOS `on_reopen`): the most recent workspace. Nothing while a
/// window is open, and nothing without a recent workspace (a Dock launch's current folder is `/`).
pub fn reopen(cx: &mut App) {
    let windows_open = !cx.windows().is_empty();
    if !reopen_wanted(windows_open) {
        return;
    }
    cx.spawn(async move |cx| {
        let pick = || jed::gui::recent_workspaces().into_iter().next();
        #[cfg(test)]
        let path = cx.background_executor().spawn(async move { pick() }).await;
        #[cfg(not(test))]
        let Ok(path) = tokio::task::spawn_blocking(pick).await else {
            return;
        };
        if let Some(path) = path {
            cx.update(|cx| open_workspace(path, None, cx));
        }
    })
    .detach();
}

/// The paths of the `file://` URLs among `urls` (Finder's Open With, a Dock drop, `open -a`),
/// percent-decoded; any other URL is logged (scheme only) and dropped.
pub(crate) fn file_paths(urls: &[String]) -> Vec<PathBuf> {
    urls.iter()
        .filter_map(|url| {
            let Some(rest) = url.strip_prefix("file://") else {
                let scheme = url.split(':').next().unwrap_or("").chars().take(16).collect::<String>();
                tracing::info!(scheme, "ignoring a URL that is not file://");
                return None;
            };
            // `file:///p` and `file://localhost/p`; a host that is not this machine isn't a path.
            let path = rest.strip_prefix("localhost").unwrap_or(rest);
            if !path.starts_with('/') {
                tracing::info!("ignoring a file:// URL with a remote host");
                return None;
            }
            let path = path.split(['?', '#']).next().unwrap_or(path);
            Some(PathBuf::from(percent_decode(path)))
        })
        .collect()
}

/// `%XX` escapes decoded as UTF-8 bytes (a malformed escape stays as it is).
fn percent_decode(text: &str) -> std::ffi::OsString {
    use std::os::unix::ffi::OsStringExt;
    let bytes = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(hi), Some(lo)) = (
                bytes.get(i + 1).and_then(|&b| hex(b)),
                bytes.get(i + 2).and_then(|&b| hex(b)),
            )
        {
            out.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    std::ffi::OsString::from_vec(out)
}

/// Files and folders handed over by the system (gpui's `on_open_urls`): each `file://` URL is
/// routed like a second launch's target. Several in one folder share one window (`loading`).
pub fn open_urls(urls: Vec<String>, cx: &mut App) {
    for path in file_paths(&urls) {
        route(path, None, cx);
    }
}

/// The first window. With `file://` URLs among `pending` (the launch's open-URLs event: a cold
/// launch by Open With or `open -a Jed file`) the window is the files' workspace and `first` is
/// never called, so the recent workspace doesn't open too; otherwise `first` makes the `App` and
/// its events and its window opens. `None` when the URLs are routed instead.
pub fn launch(
    pending: Vec<String>,
    first: impl FnOnce() -> (JedApp, Option<EventSource>),
    cx: &mut App,
) -> Option<Task<gpui::Result<WindowHandle<Root>>>> {
    if file_paths(&pending).is_empty() {
        let (app, events) = first();
        return Some(open_window(app, events, cx));
    }
    open_urls(pending, cx);
    None
}

/// Tests: how many times `quit_if_windowless` quit.
#[cfg(test)]
pub(crate) fn quits(cx: &mut App) -> usize {
    registry(cx).map_or(0, |w| w.quits)
}

/// Whether a Dock click does anything: only with no window open.
pub(crate) fn reopen_wanted(windows_open: bool) -> bool {
    !windows_open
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

/// Tests: `route` resolves `target` only after one `()` is sent on the returned sender.
#[cfg(test)]
pub(crate) fn gate_resolve(target: PathBuf, cx: &mut App) -> tokio::sync::oneshot::Sender<()> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    if let Some(w) = registry(cx) {
        w.resolve_gate = Some((target, Arc::new(std::sync::Mutex::new(Some(rx)))));
    }
    tx
}

#[cfg(test)]
mod url_tests {
    use super::*;

    /// `%2F`, `%3F` and `%23` stay in the name (decoded after `?` / `#` are cut), `+` is a plus,
    /// non-UTF-8 bytes survive, and a query or fragment is cut.
    #[test]
    fn escapes_decode_to_bytes() {
        use std::os::unix::ffi::OsStrExt;
        assert_eq!(
            paths(&["file:///a+b/c%3Fd%23e.txt?x=1#f"]),
            [PathBuf::from("/a+b/c?d#e.txt")]
        );
        assert_eq!(paths(&["file:///a%FFb"])[0].as_os_str().as_bytes(), b"/a\xFFb");
        assert_eq!(paths(&["file:///tmp/a.txt#x"]), [PathBuf::from("/tmp/a.txt")]);
        assert_eq!(
            paths(&["http:///etc/x", "jed:///tmp/a", "xfile:///tmp/a"]),
            Vec::<PathBuf>::new()
        );
        assert_eq!(paths(&["file://localhost"]), Vec::<PathBuf>::new());
        assert_eq!(paths(&["file://localhostx/a"]), Vec::<PathBuf>::new());
    }

    fn paths(urls: &[&str]) -> Vec<PathBuf> {
        file_paths(&urls.iter().map(|u| u.to_string()).collect::<Vec<_>>())
    }

    /// `file://` URLs become paths (an empty or `localhost` host, escapes decoded, a folder's
    /// trailing slash kept); anything else is dropped.
    #[test]
    fn file_urls_become_paths_and_others_are_dropped() {
        assert_eq!(
            paths(&[
                "file:///Users/alice/a.txt",
                "file://localhost/Users/alice/b.txt",
                "file:///Users/alice/My%20Docs/caf%C3%A9.rs",
                "file:///Users/alice/proj/",
                "http://example.com/a.txt",
                "jed:open",
                "file://other-host/a.txt",
                "not a url",
            ]),
            [
                "/Users/alice/a.txt",
                "/Users/alice/b.txt",
                "/Users/alice/My Docs/café.rs",
                "/Users/alice/proj/",
            ]
            .map(PathBuf::from)
        );
        assert_eq!(
            paths(&["file:///a%zz%4"]),
            [PathBuf::from("/a%zz%4")],
            "malformed escapes stay"
        );
    }
}
