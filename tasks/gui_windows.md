---
id: gui_windows
name: Windows in the GUI
summary: several jed-gui windows in one process — a second launch hands off to the running one, every window in the macOS Window menu, Open Recent / New Window / Close Window focusing or opening windows
status: in-progress
priority: 0
dependencies: [gui, gui_native_chrome, kitty_recent]
---

jed-gui is one process, one `App` and one window (`jed-gui/src/main.rs`). A second `jed-gui` starts a second process with its own runtime, language servers and menu bar, and Open Recent (`app/recent.rs`) goes through the terminal's remote control (`termctl`, the `kitty_recent` task), which means nothing in a native window. This task makes jed-gui behave like VS Code: one root process owns every window, each window is one workspace (its own `App`), the macOS Window menu lists them, and opening a workspace that already has a window focuses that window.

**One process, many Apps.**
- Each window is a `Root` owning its own `App` (its workspace, tabs, language servers, terminals, session and crash backups), all on the one tokio runtime `main` enters for the program's life. Sessions and crash backups are already keyed by the root's hash (`backup.rs`), so they need no change.
- `jed::load()` (`lib.rs`) does process start-up (arguments, `logging::init`, syntax plugin registration, user settings, tasks and keymap) and workspace start-up (`Workspace::load`, the initial file or hex doc, the `Identity`) together. Split it: a once-per-process start (`jed::gui::start()`, the TUI's `load` unchanged on top of it) and a blocking per-workspace `Loaded` for a path and an optional file (`Loaded::for_path`), run in `spawn_blocking` for every window after the first.
- jed-gui keeps a registry of its windows (a gpui `Global`: each window's root path → its `WindowHandle<Root>`) and one entry point, `open_workspace(path, file, cx)`: a window whose root is `path` is activated (and opens `file` if one is given); otherwise the workspace loads off-thread and a new window opens on it, cascaded from the active one.
- The menu actions run on the active window's `Root` (`cx.active_window()`), not on a root captured at start. `App::should_quit` closes its own window only, and the process quits when the last window closes (`on_window_closed`, as today).

**Hand-off from a second launch.**
- At start, before logging and the runtime, `jed-gui` connects to a per-user well-known socket (`<socket_dir>/gui.sock` in the existing `0700` directory, `ipc::prepare_dir`). If a jed-gui answers, it sends its arguments as a new `ipc::Request` kind (`window`: the absolute folder or file, plus `line` / `col`) and exits 0. Otherwise it becomes the server (a stale socket file is replaced, as `Server` already does).
- The server routes a request through `open_workspace`, VS Code style: a folder that is already open is focused; a file under an open root (the deepest root wins) opens in that window; anything else opens a new window (a file outside every root opens in a window on its folder, as `jed-gui <file>` does today).
- macOS `on_reopen` (a Dock click with no window open) opens the most recent workspace.
- `jed -s` (single file mode) and the task terminals' `JED_IPC` (`jed <file>` from a shell inside jed) keep their behaviour: `JED_IPC` already reaches the `App` that owns the terminal.

**Window menu and titles.**
- gpui makes a menu named exactly `Window` into `NSApp.windowsMenu` (`gpui_macos/src/platform.rs`), and AppKit then lists every window by its title. jed-gui adds that menu (Minimize, Zoom, then AppKit's window list) and a `File` menu with New Window and Close Window. Linux ignores the menus.
- Every window opens with its identity's title (`Identity::title_text`, the workspace's folder or `[window] title`), not `jed`. Later changes still come from `App::take_title`. Two windows on folders with the same name stay distinguishable (the identity's existing parent-folder rule).

**Open Recent, New Window, Close Window, Quit.**
- New commands `Command::NewWindow` (palette "Window: New Window"; Cmd+Shift+N on macOS) and `Command::CloseWindow` ("Window: Close Window"; Cmd+Shift+W on macOS). On Linux, Ctrl+Shift+W already closes a shell tab (`keymap.rs`, shell context): pick bindings that don't clash and record the choice here. Like `take_title`, each is a frontend request the core records and the frontend takes (`App::take_window_request() -> Option<WindowRequest>`). The TUI says it is only in jed-gui, since `jed` in a terminal opens new terminal windows through Open Recent.
- New Window: a native folder picker (`cx.prompt_for_paths`, directories only), then `open_workspace`. Cancelling the picker does nothing.
- Close Window: the existing close path for the whole workspace (each dirty buffer's save prompt, `AfterSave`, the session saved, `App::shutdown`), then the window closes. A window closed by its title-bar button does the same; cancelling a save prompt keeps it open.
- Quit (the app menu and Cmd+Q) walks the windows one at a time, starting with the active one: each saves its session and asks about its own dirty buffers, and a Cancel in any window stops the walk, leaving the windows still open as they are.
- Open Recent (Ctrl+R) in jed-gui: picking an entry sends a `WindowRequest::Open(path)` instead of calling `termctl`, so a workspace with a window is focused and any other opens in a new window. The picker marks the workspaces that have a window (today `Entry.window` comes from the terminal's windows); jed-gui hands each `App` the registry's roots (a shared list it updates as windows open and close). The TUI's `termctl` route is unchanged.

**Process-wide state.**
- The task socket is `<socket_dir>/<pid>.sock` (`app/ipc.rs`): with several Apps in one process each needs its own (`<pid>-<n>.sock`), and `JED_IPC` in a window's terminals names that window's socket.
- `panic.rs` keeps one `IPC_SOCKET` and one `DIRTY` slot. Make them per App (a map keyed by the workspace root, with each `App` clearing its own entry on shutdown), so a panic backs up every window's dirty buffers and removes every socket, including `gui.sock`.
- Anything else process-global that assumes one workspace (statics in `jed/src`: `url::OPENED`, `history::LOCK` and the `review_drafts` maps are already process-safe) is checked once in subtask a and listed in its notes.

  - Needs: the `gui` task (jed-gui's start-up, `Root`, the loop task), `gui_native_chrome`, `kitty_recent` (`app/recent.rs`, `recent::Entry`, `termctl`), `ipc.rs` (`Server`, `client`, `socket_dir`), `panic.rs`, `lib.rs` `load` / `Loaded`, `terminal::Identity`, gpui's `WindowHandle` / `active_window` / `prompt_for_paths` / `on_reopen` and its test platform's multiple windows
  - Done when:
    - Running `jed-gui <folder>` while jed-gui is running exits at once, and the running process focuses the window on that folder or opens a new one; `jed-gui <file>` with the file under an open root opens it in that window.
    - Every window has its own `App` and workspace, and they share one process and one tokio runtime.
    - On macOS, every window is listed in the Window menu under its workspace's title, and choosing one raises it.
    - Open Recent on a workspace that has a window focuses that window and opens no new one; on any other workspace it opens a new window. The picker marks the workspaces with a window.
    - New Window opens a folder picker and then a window; Close Window asks about unsaved files and closes only that window; closing the last window quits. Quit asks window by window, and Cancel stops it.
    - A panic backs up every window's dirty buffers and removes every socket.
    - `#[gpui::test]`s cover two windows in one `TestAppContext`: `open_workspace` focusing versus opening, a hand-off request routed to the right window, Close Window and the Quit walk with a Cancel, and Open Recent's request. The model half (`take_window_request`, the picker's marks, per-App panic slots) is tested in `jed/src/gui_windows_tests.rs`. The TUI's tests pass unchanged.
  - Deferred: tearing a tab off into a new window and moving tabs between windows (needs several groups' state across Apps); native macOS window tabs (`tabbing_identifier`); Finder "Open With" and URLs (`on_open_urls`); restoring the whole set of windows at start-up; an Open Recent submenu in the File menu; one instance across user sessions or over SSH.
  - Subtasks (one agent and one commit each):
    - ✅ gui_windows-a: one process, many Apps. Split `load()` into process start-up and a per-workspace `Loaded::for_path`; jed-gui's window registry and `open_workspace`; menu actions on the active window; `should_quit` closing one window; per-App task sockets and per-root panic slots; each window's first title from its identity; the process-global audit. No visible change with one window (`gui_windows_a_*` tests open a second window through `open_workspace`).
      - Done: `jed::Process` (once per process, `Clone`) + `Loaded::for_path(&Process, path, file)` (blocking); `jed::gui::start()` gives both, `load()` = `start()` minus the `Process` (TUI unchanged). Start-up errors show in the first window only.
      - `jed-gui/src/windows.rs`: a `Global` registry keyed by each `App`'s `workspace.root` (not the argument), `open_workspace(path, file, cx)` (focus, or load in `spawn_blocking` and open cascaded 28 px), `active_root` for the menu actions; tests load on gpui's executor instead (`#[cfg(test)]`, gpui's test scheduler can't be woken from tokio). `open_workspace` / `Windows::roots` carry `allow(dead_code)` until b–d call them.
      - `Root::quit` closes its own window after `shutdown()`; the last window's close quits. First title is `identity.title_text()`.
      - Sockets: `ipc::SocketClaim` gives `<pid>.sock`, then `<pid>-<n>.sock`; `panic.rs` slots are `BTreeMap`s by root (`set_ipc_socket(root, ..)`, `set_dirty`, `clear_dirty` at `App::shutdown`); jed-gui now installs the panic hook (`jed::gui::install_panic_hook`).
      - Audit: only `panic::IPC_SOCKET` / `DIRTY` needed changing; the rest are read-only caches, id counters, test probes or path-keyed.
      - For later: a second `open_workspace` for a folder still loading is dropped with its `file` (c should queue it: `loading` as folder → pending files, applied in `opened`); the test platform has no active window, so `active_root` / the menu path have no test.
    - ✅ gui_windows-b: the Window and File menus, `Command::NewWindow` / `Command::CloseWindow` with `App::take_window_request`, the folder picker, Close Window through the save prompts, the per-window Quit walk; keymap defaults for both platforms, the cheat sheet and the `docs/terminals/README.md` table and snippets (`terminal_docs_list_every_cmd_binding`).
      - Done: `Command::NewWindow` / `CloseWindow`; `jed::gui::WindowRequest { New, Quit }` and `App::take_window_request` (no `Close`: Close Window runs the core's `request_quit` path directly; in the GUI `Quit` is a request because the walk is the frontend's; d adds `Open(PathBuf)`). The TUI says windows are only in jed-gui. `App::closing()` (derived from `should_quit` / `AfterSave::Quit` / the quit prompt) tells the frontend a close was cancelled.
      - Bindings: macOS Cmd+Shift+N / Cmd+Shift+W; Linux Ctrl+Shift+N / **Ctrl+Alt+W** (Ctrl+Shift+W stays the shell context's close tab). The kitty / ghostty snippets now send Cmd+Shift+W to jed.
      - `windows.rs`: `new_window` (a `Picker`, default `prompt_for_paths` directories only; tests inject one with `set_picker`), the title-bar close through `on_window_should_close`, the Quit walk (`quit`, `closed` replacing `prune`, `close_cancelled` from `Root::turn`); main.rs has File and `Window` menus.
      - Not testable in the harness: a clean title-bar close (`simulate_close` can't repeat on a closed window).
    - ✅ gui_windows-c: single instance. `gui.sock`, the `window` request kind, the client at start (before logging and the runtime), routing to a window by root (deepest root wins), `on_reopen`.
      - Done: `ipc::Request.window` (absolute folder or file + `line`/`col`; serde default), `<socket_dir>/gui.sock` (`ipc::gui_socket_path`). `Process::start(gui)`: jed-gui only, after `JED_IPC` and before `logging::init`, `gui_hand_off` sends the request (answered → exit 0, an error reply → exit 1, nobody listening → become the server); single file mode never hands off; the TUI's `load()` never does.
      - `jed::gui::serve_instance` (only `window` requests with absolute paths; gui.sock in the panic slots) → a tokio channel → a gpui task → `windows::route` (`jed::gui::route_target` off-thread: a folder is its root, a file the deepest open root holding it, else `root_for_file`). `loading` queues later files for a folder still loading.
      - `on_reopen` opens the most recent workspace, nothing when there is none (a Dock launch's cwd is `/`). Two racing first launches both serve; the later `gui.sock` wins (documented).
      - Untested call sites (hand checks): `if gui` in `Process::start`, `reopen`'s call to `reopen_wanted`.
    - gui_windows-d: Open Recent through `WindowRequest::Open` in jed-gui and the picker's marks from the registry; the done-when tests and gaps; docs (`docs/dev/gui.md` start-up and loop, `jed-gui/CLAUDE.md`, `docs/dev/app.md`'s recent entry, `docs/dev/modules.md` if a module is added); hand checks on macOS, Wayland and X11 (the Window menu, focus, hand-off from a terminal and the Dock, Quit with dirty files in two windows). Marks the task ✅.
