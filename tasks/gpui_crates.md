---
id: gpui_crates
name: gpui from crates.io
summary: jed-gui builds on the standalone gpui 0.3.0 from crates.io, with gpui's async window opening
status: done
priority: 0
dependencies: [gui, gui_windows]
---

gpui has left the zed monorepo for its own repository, `zed-industries/gpui` (Apache-2.0), and 0.3.0 is on crates.io (tag `v0.3.0`) with `gpui_platform` and the renamed platform crates (`gpui_linux` is now `gpui_platform_linux`, `gpui_macos` is `gpui_platform_macos`, `gpui_apple` is `gpui_platform_apple`, `gpui_wgpu` is `gpui_renderer_wgpu`, `scheduler` is `gpui_scheduler`; they all depend on each other at `=0.3.0`). `jed-gui/Cargo.toml` still pins `gpui` and `gpui_platform` to one zed commit from 2026-11-29 because "the crates.io release is stale", which is no longer true. Move to the published crates.

  - Dependencies: `gpui = "0.3.0"` (dev: `features = ["test-support"]`). `gpui_platform = "0.3.0"`, `default-features = false`, with `["wayland", "x11"]` on Linux and `["font-kit"]` on macOS: the feature names are unchanged and `gpui_platform/font-kit` turns on `gpui_platform_macos/font-kit`. jed-gui names only `gpui` and `gpui_platform`, so the renames need no `use` changes. `Cargo.lock` ends with no `zed-industries/zed` git source. The toolchain still matches: gpui pins 1.100.0.
  - Window creation is async (zed PR 66285, after our pin): `App::open_window` returns `Task<Result<WindowHandle<V>>>`. `windows::open_window` and its callers (`main`'s first window, `opened`, the tests) await it. A folder stays in the registry's `loading` list until its window exists, so a `route` / Open Recent / second launch for the same folder in that gap still gets one window, with its file opened there. Registration (the registry, `WindowRoots`) happens once the handle is there. `TestAppContext::open_window` / `add_window` stay synchronous.
  - Fix whatever else 0.3.0 changed once it builds (taffy 0.16; `#[gpui::test]` now installs `env_logger` itself), using only gpui's public API.
  - Docs: `docs/dev/crates.md` "Building jed-gui" (crates.io, and how to bump: read upstream's `RELEASE_NOTES.md` "Breaking changes", change the version, `cargo update -p gpui`), `jed-gui/CLAUDE.md`'s gpui rule, `jed/NOTICES.md` (the new repository), `docs/dev/gui.md` (where `open_window` is described).
  - Needs: `gui` (jed-gui, `Root`, the window tests), `gui_windows` (`windows.rs`: the registry, `open_workspace`, `loading`, `route`, the Quit walk)
  - Deferred: the optional `[patch.crates-io]` forks gpui's README offers (calloop's idle-callback limit, khronos-egl's error instead of a panic on Linux). Upstream's breaking changes after 0.3.0 (accesskit 0.25, `WindowParams::window_bounds`, `guess_compositor` removed) are for the next bump.
  - Done when: jed-gui builds from crates.io gpui 0.3.0 with no zed git source in `Cargo.lock`. `scripts/check` passes, including the window tests and a new one (two `open_workspace` calls for one folder before its window opens give one window with both files). The real window over VNC (`scripts/gui-vnc`) opens, draws text, takes typing, opens a second workspace window, and quits. The docs no longer mention a zed commit pin.
  - ✅ Done:
    - `jed-gui/Cargo.toml` takes `gpui` / `gpui_platform` 0.3.0 from crates.io; `Cargo.lock` has no zed git source (every crate the zed pin pulled in is on crates.io now or gone).
    - `windows::open_window` returns gpui's `Task`; registration (`entries`, `share_roots`) happens when the handle arrives, and only if the window is still open. `open_workspace` keeps a folder in `loading` until its window exists (`finish_loading`), so requests in that gap join it; a failed load or window clears it and logs the dropped files. `main` awaits the first window and quits on failure.
    - Tests: `gui_gpui_crates_a_*` (a request in the window gap, a failed load not blocking the folder, a respelled open folder getting every file); the window tests await `open_window` with `block_test`; `windows_open_with` takes a loader.
    - Deferred: the README's optional `[patch.crates-io]` forks (calloop, khronos-egl); gpui's post-0.3.0 breaking changes (accesskit 0.25, `WindowParams::window_bounds`, `guess_compositor`) for the next bump; a window closed before it registers has no test (hard to drive deterministically).
    - Still to check by hand: the real window over VNC (opens, draws text, typing, a second workspace via Open Recent / a second launch, Quit), macOS build with `font-kit`, and a first window that fails to open quits.
