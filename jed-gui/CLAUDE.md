# jed-gui

The native window: the same `App`, keymap and neutral row models as the terminal UI, drawn with gpui. `docs/dev/gui.md` is the reference; this is its short form. `cargo run -p jed-gui [folder | file]`; the gpui pin, platform packages, the cold-build cost and `scripts/check --no-gui` are in `docs/dev/crates.md#building-jed-gui`.

## Files (`jed-gui/src/`)

- `main.rs` — start-up (`jed::gui::load`, the runtime held entered for life) and the macOS app / Edit menus (gpui `actions!` → jed `Command`s).
- `root.rs` — the `Root` view: owns the `App`, the result/timer loop task, the window's flex layout, and every key / pointer / input-method entry.
- `editor.rs` — the workspace's `Element` (the split tree laid out in pixels, tab bars in the UI font, dividers, find, popups, `after_frame`), `Frame`, `AreaGeom` / `GroupGeom` / `DividerGeom` / `TabGeom`, `Metrics`, the neutral-cell painters and the style → `Hsla` conversion. `style.rs` is the one table of the chrome's sizes (tab height and padding, sash width and grab, group minimums, the drag threshold).
- `keys.rs` / `input.rs` — gpui keystrokes as crossterm keys for jed's keymap; the input method (`EntityInputHandler`, UTF-16 ranges, marked text through `App::ime_replace`).
- `field.rs` — the one-line text field element (`FieldGeom` maps an x to a byte offset).
- `side.rs` — the activity bar and side panel (`SideLayout`, the pixel geometry, the `ROW_H` rows) with `side_search.rs`, `side_tools.rs`, `side_review.rs` for its views.
- `panel.rs`, `terminal.rs`, `status.rs` — the bottom panel, the terminal area (its own pixel split layout, border and tab bars) and the status bar elements (their `*State` geometry feeds the mouse).
- `popups.rs`, `find.rs`, `dialog.rs`, `overlay.rs`, `menu.rs` — the editor popups, find widget, modal prompt, palette / cheat sheet / Keyboard Shortcuts view and context menu: each gets the core's content (and an anchor's cell for the popups) and sizes and places its pixel box in the UI font; its rows, links, buttons, toggles and inputs are its own elements, sending the shared `MouseTarget`s.
- `markdown.rs` — a Markdown preview typeset with gpui text (layout cached per width, pointer selection).
- `font.rs` — which installed family `font_family` means, ligatures off, the fixed-width check.
- `gui_tests.rs` — every `#[gpui::test]`, `gui_<subtask>_*` (see `docs/dev/testing.md#the-gpui-window-harness-jed-gui`).

## Rules

- **The model is jed's.** Elements ask an `App::*_view` / `*_rows` / `group_content` / `tab_bar_model` method for the neutral model the TUI paints (or, for the chrome, the content a frontend lays out) and only turn cells or runs into pixels; never re-implement editor, bar or list layout here. `group_content` returns a `GroupContentFrame` (rows plus `GroupHits`); `tree_view` is the split tree read-only. No ratatui type is named in this crate: `CellRect` / `CellPos` are the cell geometry, and a model rect is hit-tested through its own method (`BannerHit::at`, `BarView::on_track`, …).
- **A tab drag is native** (`root.rs`, `gui_native_chrome-c`): a press activates the tab and arms the core's `Drag::Tab`; only after `style::DRAG_THRESHOLD` (4 px) does the `Root` send a `TabDrop`, paint the floating copy over the chrome and set gpui's `ClosedHand`. Esc and a lost release clear it; the core's `tab_drag` does the move.
- **Each element reports what it drew** (`Frame`, `SideState`, `PanelState`, `TerminalState`, `StatusState`) and the `Root` resolves the next mouse event against it. The editor's `Frame` keeps its pixel `AreaGeom` (groups, tabs, dividers), the `GroupLayouts` it collected from `group_content` and the popups' content/anchors; the `Root` resolves a press to a `MouseTarget` (a tab by id, a divider by `DividerId`, content through `group_content_target`) and a drag to a `DragPoint` (a divider's ratio in pixels), then calls `App::workspace_mouse`. The overlays, dialog, find widget and popups resolve their own presses and popup moves (`Root::overlay_press` / `dialog_press` / `find_press` / `popup_press` / `popup_move`). Mouse handling stays in `App` (`workspace_mouse`, `side_mouse`, `panel_mouse`, `status_mouse`, `mouse_on`).
- **A turn** is `App::before_frame`, a `cx.notify()` for a redraw / title, then `App::end_turn`; the editor element calls `App::after_frame` once it has painted. Don't run app work outside a turn.
- **No colours**: read `Theme::neutral(key)` / the row models' `Style` and convert with `editor::hsla`. The chrome's sizes live in `style.rs`; the side panel's own constants (48 px activity bar, 35 title, 24 header, 22 row) in `side.rs`, its width in pixels (`side_gui_width`, session key `gui_width`) with the TUI's cell width only as the first-run fallback.
- **The editor font is monospace and cell-measured** (`Metrics`); the UI font is for the tab bars, the side panel, the Markdown body, the overlays, the dialog, the find widget and the editor popups. The chrome's sizes are `style.rs`'s.
- **Tests**: `#[gpui::test]`s in `gui_tests.rs` over `Loaded::scratch` with `Root::new(app, None, cx)` and a tokio runtime entered, driving commands and real gpui events, settling with `until` (never a wall-clock bound); the model half of a done-when goes in `jed/src/gui_*_tests.rs`. `scripts/check` runs them; `--no-gui` skips the crate.
- Test-only fixtures (`demo_review`, `demo_hover`, `demo_shell`, …) are behind jed's `testing` feature, which this crate's dev-dependency turns on; a normal build never has it.
- **gpui is a git dependency pinned to one rev** in `jed-gui/Cargo.toml`; bump it as `docs/dev/crates.md` says.
