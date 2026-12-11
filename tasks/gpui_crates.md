---
id: gpui_crates
name: gpui from crates.io
summary: build jed-gui on the standalone gpui 0.3.0 release from crates.io instead of a pinned commit of the zed repository
status: open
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
