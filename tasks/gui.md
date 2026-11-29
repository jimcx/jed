---
id: gui
name: Native GUI (gpui)
summary: a jed-gui binary drawing jed natively with Zed's gpui, sharing App with the TUI (gui-a groundwork, gui-b fitting, gui-c mouse targets, gui-d theme / event loop and gui-e window / runtime / editor done)
status: in-progress
priority: 0
dependencies: []
---

A second frontend, `jed-gui`, drawing jed in a native window with gpui (Zed's GPU UI framework, Apache-2.0) on Linux (Wayland and X11) and macOS. `jed` stays the terminal UI. Both share `App`: the buffer, edits, commands, keymaps, settings, language servers, git, syntax and background work are unchanged. The GUI is native gpui, not a ratatui cell buffer painted on a GPU: flex layout, pixel positions and gpui mouse handlers. Monospace areas (the editor, terminals, hex) keep their cell grid, sized from the font's advance and line height.

- **gpui source:** a pinned git commit of `zed-industries/zed` (`gpui`, `gpui_platform`). The crates.io release is stale. Nothing is copied from Zed's GPL `crates/editor`.
- **Frontend-neutral seams first** (`gui-b` to `gui-d`), keeping every TUI test unchanged:
  - Render-time writeback becomes model `fit` methods that take sizes in cells and rows.
  - Mouse handling splits into a TUI `HitMap` → `MouseTarget` step and a shared `App::mouse(target, action)`, with drags as `drag_start` / `drag_move` / `drag_end`.
  - The theme stores a neutral `Style`, which the TUI converts to ratatui and the GUI to `Hsla`.
  - `App::run`'s steps become methods both frontends and the test `pump` call.
- **Keys:** crossterm's `KeyEvent` stays the key vocabulary, because the keymap, key recording and PTY encoding use it. The GUI converts gpui keystrokes to it at the root, and jed's keymap does the lookup (no gpui `actions!`).
- **Runtime:** the GUI builds the tokio runtime as `main.rs` does and holds `runtime.enter()` for the app's lifetime. A gpui foreground task awaits `app.rx` and the next timer, then runs the frame steps and `cx.notify()`.
- **IME:** the editor implements gpui's `EntityInputHandler`. Its UTF-16 ↔ `ByteIdx` conversions live in `buffer::pos`.
- **Settings (GUI only):** `font_family` and `font_size`.

  - Needs: `App`, `ui/` (the layered editor walk, every widget's render-time state), `layout::HitMap`, `app/mouse.rs` and the other mouse handlers, `jtui::theme` / `style` / `split`, `jterm` (`Run::screen`, `keys::encode`), `HexTab::fit`, `MarkdownTab::fit`, `App::fit_commit_tabs`
  - Done when:
    - `cargo run -p jed-gui -- <workspace>` opens jed in a window on Linux (Wayland and X11) and macOS, with every view the TUI has: editor, tabs and groups, side panel views, bottom panel, popups, palette, dialogs, diff / hex / Markdown tabs, shell and task terminals, and the status bar.
    - Typing, IME composition, multi-cursor (60k selections within `SLOW_FRAME`), mouse selection, drags, completion, hover and rename all work.
    - The TUI's tests pass unchanged.
    - `#[gpui::test]` tests in `jed-gui` drive each view through commands and the mouse and check `App` state.
  - Deferred: Windows; gpui-component widgets (gpui and gpui-component must come from one source, which is fragile while gpui is git-only); proportional fonts in the editor (the `gui_proportional_fonts` task); smooth or pixel scrolling (line-granular at first; the `gui_smooth_scroll` task); a GUI theme picker beyond the TUI's
  - Subtasks (one agent and one commit each):
    - ✅ gui-a: groundwork. Bump `rust-toolchain.toml` to the Rust version gpui needs (1.100) and fix new lints. Split jed into a lib and a bin (`jed/src/lib.rs` holds the modules and tests; `main.rs` parses args and calls `jed::run_tui`). Add a `jed-gui/` workspace member with gpui pinned to a git commit that opens an empty window. Document the Fedora and macOS build dependencies in `docs/dev/crates.md`. Measure what gpui adds to `scripts/check`, and add a `--no-gui` option if it is large.
      - Done: toolchain 1.100 (three new `needless_range_loop` fixes); `jed/src/lib.rs` holds every module, the arg parsing and `pub fn run_tui()` (test modules register there now; `main.rs` is 5 lines); `jed-gui/` pins `gpui` / `gpui_platform` to zed rev `9fa23a0c` (Wayland + X11 on Linux), opens an empty window titled `jed::APP`, has a plain and a `#[gpui::test]` test; build deps in `docs/dev/crates.md` ("Building jed-gui"); CI installs them on Linux.
      - For later subtasks: jed's modules are still private, so `jed-gui` reaches `App` only once something is made `pub`. gpui turns on serde_json `preserve_order` for the workspace (not for `cargo build -p jed`): nothing may compare JSON text. Cargo 1.100's build layout moved test exes, so tests find workspace binaries through `jterm::testing::workspace_bin(name)`.
      - Measured: warm `scripts/check` +~10 s, cold `cargo build -p jed-gui` 1m46s, `target/` 11 → 24 GB, so `scripts/check --no-gui` leaves `jed-gui` out of clippy and tests.
      - Deferred: check `cargo build -p jed-gui` and the window on macOS (Metal shaders need full Xcode, else the `runtime_shaders` feature) and the Ubuntu apt list on a real CI run; a gpui entry in `jed/NOTICES.md` when `jed-gui` ships (gui-k).
    - ✅ gui-b: fitting. Every render-time writeback becomes a model method taking plain sizes, called by `ui/`:
      - `View::fit(text_cols, rows, wrapping, tab_width, rope, revision)`: the top-line re-anchor and the `reveal_*` handling now in `ui/editor.rs`
      - list `set_height` and scroll clamps (side, search, panel, scm, tools, review, palette, keys, cheat sheet)
      - tab bar reveal
      - diff layout and caret sync
      - `fit_commit_tabs` taking widths
      - `App::fit_terminal(id, rows, cols)` for shell and task PTYs
      - an `App::screen` size replacing the reads of `hits.regions.status`

      State-only unit tests for each.
      - Done: `View::fit` (view.rs) holds the editor's size / wrap writes, re-anchor and reveals; lists fit through one `fit(.., height)` each (`Explorer`, `GitHistory`, `FileHistoryView`, `SearchView`, `ListState` for Problems / Locations, `ScmView`, `ToolsView` and `ReviewView` (both settle), `Conversations`, `Palette`, `KeysView`, `CheatSheet`); `Group::fit_tabs(widths, bar_width, metrics)` in group.rs (with `max_scroll` / `max_offset`, re-exported by `ui/tabs.rs`); `DiffTab::fit(width, height, tab_width) -> inline`; `Tasks::fit(rows, cols)`; `App::fit_terminal(RunId, rows, cols)`; `App::screen: (cols, rows)`, set by `ui::render` after its too-small return, with `App::status_row()` replacing the `hits.regions.status` reads. End-to-end tests in `jed/src/gui_b_tests.rs`.
      - For later subtasks: the TUI's shell tab still calls `shell.run.resize` itself (its area comes from the borrowed group), so `fit_terminal` is `expect(dead_code)` outside tests until jed-gui calls it. `start_task` still reads `hits.regions.title` for the title row. `fit_commit_tabs` already took widths and is unchanged; the GUI measures a group's text width itself.
      - Deferred: state-only `fit` tests of their own for `ScmView`, `GitHistory` and `FileHistoryView` (set-then-clamp wrappers, covered by the TUI tests).
    - ✅ gui-c: mouse targets. Each `app/*` mouse handler splits into the TUI resolving a `HitMap` hit to a `MouseTarget` (editor position, tab, divider, scroll thumb, list row, button, …) and a shared `App::mouse(target, MouseAction)`. Click counting stays shared. Drags (selection, tab, divider, scroll thumb, explorer) become `App::drag_start` / `drag_move` / `drag_end`. `HitMap` becomes TUI-only. State-only tests drive the targets directly.
      - Done: `jed/src/mouse_target.rs` holds the neutral `MouseTarget` (model payloads: Explorer entry index, history rows, `SideHit`, `EditorHit { group, view: ViewPoint, special }`, `BarPoint`, popup rows, find / palette / cheat sheet / keys parts), `MouseAction { kind, modifiers, at, outside_side }` (`at` only for click counting, anchoring and touch) and `DragPoint`. `app/mouse_hit.rs` is the TUI resolver (`mouse_target`, `drag_point`, `mouse_action`, `pointer_at`): the only app code reading `HitMap` for the mouse. `app/mouse.rs`: `App::mouse_on` (press, wheel, move), `drag_start` / `drag_move` / `drag_end`, `route_mouse` (the TUI's way in: touch hold, `Drag::Report`, then drag or plain). Every sub-handler takes `(&MouseTarget, &MouseAction)`. End-to-end tests in `jed/src/gui_c_tests.rs`.
      - For later subtasks: the shared entry is `mouse_on` (`App::mouse(kind, x, y)` stays the cell-based test helper). `Drag` is still private in `app::mouse` and `tab_drag` is `pub(crate)`, so jed-gui reaches `drag_*` only once they are made `pub` (gui-e / gui-f). `Hit` is still the resolver's first step; `HitMap` stays in `layout.rs` (doc'd as the TUI's). Non-mouse `hits` readers left: `commit_tabs.rs` and `shell.rs` sizing, `tasks.rs` title row, `tab_drag.rs`'s terminal-strip shade (draw time).
      - Deferred: `handle_mouse` resolves both `mouse_target` and `drag_point` on each drag move (cheap; fold into one when the GUI needs it).
    - ✅ gui-d: theme and event loop.
      - Theme: `jtui::theme` / `style` store a neutral `Style { fg, bg, mods }` with RGB colours. `theme.get` converts to ratatui at the edge, so `ui/` is unchanged.
      - Event loop: `App::run` splits into `before_frame` (the `sync_*` steps), `after_frame` (`sync_markdown`, `sync_hex_pages`, crash snapshot), `handle_event`, `handle_app_event`, `next_timer` / `on_timer`, and `title` / `pointer`. The TUI's `run` and the test `pump` / `settle` call them in place of their own copies.
      - Done: `jtui::style` holds the neutral `Rgb`, `Mods` and `Style { fg, bg, underline, mods }` (ratatui-like builders); `jtui::theme::Theme::new` takes neutral entries, keeps each key's neutral style beside its ratatui conversion (made once, so `get` / `find` stay lookups) and `Theme::style(key)` gives the neutral (always RGB) one; `widget_entries()` / `own_entries()` lost their `truecolor` parameter. `App::before_frame` (the sync list), `after_frame` (markdown / hex pages, after each draw), `end_turn` (crash snapshot), `take_title() -> Option<String>` (the title text; the TUI wraps it as OSC 2) and `pointer()`; `run`, `pump` and `settle` share them. Tests in `jed/src/gui_d_tests.rs`.
      - For later subtasks: the crash snapshot is `end_turn`, not part of `after_frame` (which runs up to twice a turn). `handle_event` is `pub`; `handle_app_event`, `next_timer` and `on_timer` stay private because `AppEvent` / `Timer` are (clippy `private_interfaces`).
      - Deferred: gui-e needs public wrappers for the event / timer steps (e.g. `App::pump_app_events()`, a public next deadline and `fire_due()`), or `AppEvent` / `Timer` made visible.
    - ✅ gui-e: the window, runtime and editor.
      - Runtime: `App` lives in an `Entity`. tokio is entered for the app's lifetime, and the foreground event pump drives the frame steps.
      - Model: a neutral `editor_rows` row model is extracted from `ui/editor.rs`'s layered walk (syntax, brackets, diagnostics, spell marks, occurrences, find matches, selections, blame, gutter markers). It keeps the overlap-only, O(selections · log n) rules, and the TUI paints from it with unchanged output.
      - Element: a custom gpui editor element in a monospace font. It sizes the view through `View::fit`, shapes rows into `TextRun`s from `editor_rows`, and paints selections, cursors (primary and secondary styles) and squiggles.
      - Input: gpui keystrokes convert to `KeyEvent` and go through the keymap. IME goes through `EntityInputHandler`, with UTF-16 conversions in `buffer::pos`. Editor mouse uses the `gui-c` targets.
      - Settings: `font_family` and `font_size`.
      - Done: `jed/src/editor_rows.rs` holds the layered walk (`editor_rows(..) -> EditorRows`: rows of merged neutral-styled `Run`s, gutter, cursor cell, merge button / blame hash cells, rulers); `ui/editor.rs` only paints it (TUI output unchanged). Neutral `Style::patch`, `Theme::neutral` / `dim_neutral` / `token_neutral`. `jed::load` / `Loaded::into_app` / `Loaded::scratch` split out of `run_tui`; `pub mod gui` is jed-gui's facade; `app/gui.rs` holds the GUI's App API (`begin`, `detach_events` → `EventSource::wait(&mut Deadline) -> Wake`, `handle_wake`, `take_redraw`, `editor_layout`, `EditorGrid` / `editor_mouse`, `ime_*`, `run_command`). `pos::byte_to_utf16` / `utf16_to_byte`. `font_family` / `font_size` settings (new `ValueKind::Float`). jed-gui: `root.rs` (the `Root` entity, loop task, turns), `editor.rs` (`EditorElement`, `Metrics`), `keys.rs`, `input.rs` (`EntityInputHandler`). Tests: `jed/src/gui_e_tests.rs`, `jed-gui/src/gui_tests.rs`.
      - For later subtasks: only the active group's active editor is drawn (other tab kinds a plain background; no tabs, side panel, popups, status bar or scroll bars). Only the left button and the wheel are forwarded (right / middle would open undrawn popups). jed-gui tests build `Root` with no loop task (a tokio worker waking gpui's test scheduler panics). `Root::shutdown` blocks on `App::shutdown` with `Handle::block_on` (multi-thread runtime, entered only). New theme key `editorCursor.foreground`.
      - Deferred: tests for `root.rs`'s `run_loop` / deadline re-arm / shutdown (a gpui-friendly executor, or the select logic moved into jed behind `EventSource`); `Style::patch` can't remove modifiers (ratatui's `sub_modifier`; nothing needs it yet); IME ranged replace and marking collapse several selections to the primary; no cursor blink; `bounds_for_range` falls back to the cursor cell while wrapping; no dim modifier in the GUI.
      - Still to check by hand: the window on Wayland, X11 and macOS (text, cursor, selections, squiggles aligned; real font metrics; CJK / wide chars, tabs, rendered whitespace); a real IME (ibus / fcitx, macOS Japanese) with the popup at the cursor and no double input; Alt / AltGr / dead keys, macOS Option characters; click, drag, double-click, drag outside the window; trackpad / wheel speed; quit by closing and by command; resize re-fits.
    - gui-f: tabs and groups. Tab bars (overflow scrolling, dirty marks, a shell title's state glyph, the group number) and the split tree as flex layout. Dividers drag through `gui-c`. Tab drag and drop includes edge drops that split. Add the splash view for an empty group.
    - gui-g: the activity bar and side panel. Explorer (including the Git and File History sections), Search, Source Control, Tools and Code Review, each a virtual list sized through `gui-b`, with their buttons, inputs and context menus.
    - gui-h: popups and overlays.
      - Popups: hover, completion, code actions, the lightbulb, the context menu, the gutter's quick diff peek and the tab tooltip.
      - Overlays: palette, cheat sheet, keyboard shortcuts view, the find widget, inline rename and dialogs.
      - Placement: anchored from the editor element's cell → pixel mapping.
    - gui-i: the other tab kinds. Diff tabs (side by side and inline, Stage / Revert buttons, review threads), hex tabs, Markdown preview tabs and the changed-on-disk banner.
    - gui-j: terminals and the bottom panel. A grid element paints `jterm` `Run::screen()`. It covers colours, cursor, selection, search matches and links, resizes through `fit_terminal`, and sends keys through `jterm::keys::encode`. Shell and task tabs, the terminal area and the bottom panel (Problems, Locations).
    - gui-k: polish, gaps and docs.
      - Status bar, window title, cursor blink and pointer shapes.
      - Theme colours checked against the TUI.
      - macOS app menu basics: Quit, and Edit for IME.
      - Write `docs/dev/gui.md` and `jed-gui/CLAUDE.md`, and add a line to the root CLAUDE.md.
      - Hand checks on Wayland, X11 and macOS. Marks the task ✅.
