# jed-gui

The native window: the same `App`, keymap and neutral row models as the terminal UI, drawn with gpui. `docs/dev/gui.md` is the reference; this is its short form. `cargo run -p jed-gui [folder | file]`; the gpui version, platform packages, the cold-build cost and `scripts/check --no-gui` are in `docs/dev/crates.md#building-jed-gui`.

## Files (`jed-gui/src/`)

- `main.rs` — start-up (`jed::gui::start`, the runtime held entered for life) and the macOS app / File / Edit / Window menus (gpui `actions!` → jed `Command`s, run on the active window).
- `windows.rs` — the window registry (a gpui `Global`, root → `WindowHandle<Root>`), `open_window`, `open_workspace` (focus the window on a folder or load a new one off-thread), `route` (a second launch's folder or file, via `gui.sock`), `open_urls` / `launch` (Finder's `file://` URLs: `on_open_urls`, and the cold launch's first window), `active_root`, New Window's folder picker, Open Recent's `WindowRequest::Open` and shared `WindowRoots` (the picker's marks) and the Quit walk; one `Root` and `App` per window, one process.
- `root.rs` — the `Root` view: owns the `App`, the result/timer loop task, the window's flex layout, and every key / pointer / input-method entry.
- `editor.rs` — the workspace's `Element` (the pixel split tree, tab bars, dividers, find, popups, `after_frame`), `Frame`, the `*Geom` types, `Metrics`, the cell painters and the style → `Hsla` conversion. `style.rs` is the one table of the chrome's sizes.
- `keys.rs` / `input.rs` — gpui keystrokes as crossterm keys for jed's keymap; the input method (`EntityInputHandler`, UTF-16 ranges, marked text through `App::ime_replace`).
- `field.rs` — the one-line text field element (`FieldGeom` maps an x to a byte offset).
- `side.rs` — the activity bar and side panel (`SideLayout`, the pixel geometry, `ROW_H` rows) with `side_search.rs`, `side_tools.rs`, `side_review.rs`.
- `panel.rs`, `terminal.rs`, `status.rs` — the bottom panel, the terminal area (its own pixel split layout, border and tab bars) and the status bar (their `*State` geometry feeds the mouse).
- `popups.rs`, `find.rs`, `dialog.rs`, `overlay.rs`, `menu.rs` — the editor popups, find widget, modal prompt, palette / cheat sheet / Keyboard Shortcuts view and context menu: the core's content, sized and placed in pixels here; their parts are own elements sending the shared `MouseTarget`s (under test each records its painted bounds, `overlay::Piece`, which tests press).
- `markdown.rs` — a Markdown preview typeset with gpui text (layout cached per width, pointer selection).
- `image.rs` — an image tab painted natively: the core's frame (`App::group_image`) converted to BGRA once per (tab, frame) (big ones on gpui's background pool), cached per group, painted at device resolution over a checkerboard, centred; drag / wheel pans, Ctrl (macOS: Cmd) + wheel and pinch zoom around the pointer (`App::image_zoom_at` / `image_pan_by`). Zoom and pan live in the core's `ImageTab` in device pixels.
- `font.rs` — which installed family `font_family` means, ligatures off, the fixed-width check.
- `cell_glyphs.rs` — block elements and straight box-drawing lines as pixel-snapped rectangles filling the cell (no seams), not font glyphs; `paint_text` paints them.
- `gui_tests.rs` — every `#[gpui::test]`, `gui_<subtask>_*` (see `docs/dev/testing.md#the-gpui-window-harness-jed-gui`).

## Rules

- **The model is jed's.** Ask an `App::*_view` / `*_rows` / `group_content` / `tab_bar_model` method for the content and only turn cells or runs into pixels; never re-implement layout here. No ratatui type is named: `CellRect` / `CellPos` are the geometry of every model field (`docs/dev/gui.md`).
- **A tab drag is native** (`root.rs`): a press arms the core's `Drag::Tab` and the 4 px gate; past `style::DRAG_THRESHOLD` the `Root` sends a `TabDrop`, paints the copy and sets `ClosedHand`. Esc and a lost release clear it; the core moves the tab.
- **Each element reports what it drew** and the `Root` resolves the next event against it (`Frame`, `SideState`, `PanelState`, `TerminalState`, `StatusState`); mouse handling stays in `App` (`workspace_mouse`, `side_mouse`, `panel_mouse`, `status_mouse`, `mouse_on`).
- **A turn** is `App::before_frame`, a `cx.notify()` for a redraw / title, then `App::end_turn`; the editor element calls `App::after_frame` once it has painted. Don't run app work outside a turn.
- **No colours**: read `Theme::neutral(key)` / the row models' `Style` and convert with `editor::hsla`; sizes come from `style.rs` or `side.rs`.
- **The editor font is monospace and cell-measured** (`Metrics`); the UI font is for the chrome (tab bars, side panel, Markdown, overlays, dialog, find, popups — but the hover and completion list use the editor font at `style::POPUP_TEXT`).
- **Tests**: `#[gpui::test]`s in `gui_tests.rs` over `Loaded::scratch` with `Root::new(app, None, cx)` and a tokio runtime entered, driving commands and real gpui events, settling with `until`; the model half goes in `jed/src/gui_*_tests.rs`. `scripts/check` runs them; `--no-gui` skips the crate. Test-only fixtures are behind jed's `testing` feature (this crate's dev-dependency turns it on).
- **To see the real window** (Linux): `scripts/gui-vnc start`, then `shot` / `key` / `type` / `click` / `drag` / `scroll` over VNC (`docs/dev/testing.md#driving-the-real-window-over-vnc-jed-gui`).
- **gpui comes from crates.io** at one version on every gpui line of `jed-gui/Cargo.toml`; bump it as `docs/dev/crates.md` says. Its `App::open_window` returns a `Task`: await it (the registry entry is made when the handle exists).
