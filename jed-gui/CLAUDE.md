# jed-gui

The native window: the same `App`, keymap and neutral row models as the terminal UI, drawn with gpui. `docs/dev/gui.md` is the reference; this is its short form. `cargo run -p jed-gui [folder | file]`; the gpui pin, platform packages, the cold-build cost and `scripts/check --no-gui` are in `docs/dev/crates.md#building-jed-gui`.

## Files (`jed-gui/src/`)

- `main.rs` — start-up (`jed::gui::load`, the runtime held entered for life) and the macOS app / Edit menus (gpui `actions!` → jed `Command`s).
- `root.rs` — the `Root` view: owns the `App`, the result/timer loop task, the window's flex layout, and every key / pointer / input-method entry.
- `editor.rs` — the workspace's `Element` (all groups, tab bars, dividers, find, popups, `after_frame`), `Frame`, `Metrics`, the neutral-cell painters and the style → `Hsla` conversion.
- `keys.rs` / `input.rs` — gpui keystrokes as crossterm keys for jed's keymap; the input method (`EntityInputHandler`, UTF-16 ranges, marked text through `App::ime_replace`).
- `field.rs` — the one-line text field element (`FieldGeom` maps an x to a byte offset).
- `side.rs` — the activity bar and side panel (`SideLayout`, the pixel geometry, the `ROW_H` rows) with `side_search.rs`, `side_tools.rs`, `side_review.rs` for its views.
- `panel.rs`, `terminal.rs`, `status.rs` — the bottom panel, the terminal area and the status bar elements (their `*State` geometry feeds the mouse).
- `popups.rs`, `find.rs`, `dialog.rs`, `overlay.rs`, `menu.rs` — the editor popups, find widget, modal prompt, palette / cheat sheet / Keyboard Shortcuts view and context menu.
- `markdown.rs` — a Markdown preview typeset with gpui text (layout cached per width, pointer selection).
- `font.rs` — which installed family `font_family` means, ligatures off, the fixed-width check.
- `gui_tests.rs` — every `#[gpui::test]`, `gui_<subtask>_*` (see `docs/dev/testing.md#the-gpui-window-harness-jed-gui`).

## Rules

- **The model is jed's.** Elements ask an `App::*_view` / `*_rows` / `group_*` method for the neutral rows the TUI paints and only turn cells or runs into pixels; never re-implement editor, bar or list layout here. `group_*` returns a `GroupLayout` (the rows plus the small `GroupHits` the pointer resolves).
- **Each element reports what it drew** (`Frame`, `SideState`, `PanelState`, `TerminalState`, `StatusState`) and the `Root` resolves the next mouse event against it. The editor's `Frame` also keeps the `GroupLayouts` it collected from `group_*` (and `group_bar_views`), which the `Root` hands back to `workspace_target` / `workspace_mouse_with` / `workspace_drag_point` along with the find input's measured byte offset; nothing is written back into the frame. Mouse handling stays in `App` (`workspace_mouse_with`, `side_mouse`, `panel_mouse`, `status_mouse`, `mouse_on`).
- **A turn** is `App::before_frame`, a `cx.notify()` for a redraw / title, then `App::end_turn`; the editor element calls `App::after_frame` once it has painted. Don't run app work outside a turn.
- **No colours**: read `Theme::neutral(key)` / the row models' `Style` and convert with `editor::hsla`. Layout constants (48 px activity bar, 35 title, 24 header, 22 row) live in `side.rs`; the side panel's width is in editor-font cells.
- **The editor font is monospace and cell-measured** (`Metrics`); the TUI's proportional UI font is only for the side panel and Markdown body.
- **Tests**: `#[gpui::test]`s in `gui_tests.rs` over `Loaded::scratch` with `Root::new(app, None, cx)` and a tokio runtime entered, driving commands and real gpui events, settling with `until` (never a wall-clock bound); the model half of a done-when goes in `jed/src/gui_*_tests.rs`. `scripts/check` runs them; `--no-gui` skips the crate.
- Test-only fixtures (`demo_review`, `demo_hover`, `demo_shell`, …) are behind jed's `testing` feature, which this crate's dev-dependency turns on; a normal build never has it.
- **gpui is a git dependency pinned to one rev** in `jed-gui/Cargo.toml`; bump it as `docs/dev/crates.md` says.
