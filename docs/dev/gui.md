# The native GUI (detail)

`jed-gui/` is jed in a native window: the same `App`, keymap and neutral row models as the terminal frontend, drawn with gpui. `jed-gui/CLAUDE.md` is the short form (its files and the rules before editing); this is the reference. Where a module's `//!` doc says more, it is the source.

The build (the gpui git pin, platform packages, the cold-build cost, `scripts/check --no-gui`) is in [crates.md](crates.md#building-jed-gui). `cargo run -p jed-gui [folder | file]` takes the same arguments as `jed`.

## Start-up (`main.rs`)

`jed::gui::load()` parses the command line and loads the workspace, `.workspace`, settings, tasks and keybindings exactly as the TUI's `run_tui` does (it returns the exit code to use on failure). A multi-thread tokio runtime with `enable_all` is built and **entered for the program's life**: background work and timers spawn on it. Then, inside `gpui_platform::application().run`:

- `Loaded::into_app_gui()` (no terminal, so no kitty keyboard protocol warning: gpui reports every key), `App::begin()` (which sets `App::gui` and runs `App::start`: watcher, first listing, servers), and `detach_events()` (the result receiver leaves the app for `Root`'s loop task).
- `font::system_monospace()` finds fontconfig's `monospace` match once (Linux), kept as the fallback family.
- The window opens centred at 1000 × 700, titled `jed` (`window_options`, `TITLE` = `jed::APP`). Closing the last window quits the program.
- One `Root` entity owns the `App`; `register_menu_actions` wires the menu actions to it and sets the menu bar (`app_menus`): the app menu (Services, Quit) and an Edit menu with Undo / Redo / Cut / Copy / Paste / Select All, each with its gpui `OsAction` so macOS's input-method menu items work. Linux ignores menus.
- `cx.on_app_quit` calls `Root::shutdown` (`App::shutdown`, blocking the UI thread because the window is going away), and `cx.activate(true)`.

## The loop and a frame (`root.rs`)

`Root` holds the `App`, the focus handle, what each element laid out last (`frame`, `side`, `panel`, `terminal`, `status`), drag state, the editor font, the pending window title, the blink phase, the pointer shape and two tasks.

- **The loop task** (`run_loop`, only when `Root::new` gets an `EventSource`; tests pass `None` and run turns by hand): each pass takes `App::deadline()` (the earliest pending timer) and `tokio::select!`s `EventSource::wait` against `poke`, a `Notify` the app's turns ring when input moved a deadline. A wake goes to `App::handle_wake`; every result already queued is drained into the same turn (a burst is one frame); then `Root::turn`.
- **`turn`**: `App::before_frame()` (all the `sync_*` steps and the due computations), `App::take_title()` → `pending_title` and `cx.notify()`, `App::take_redraw()` → `cx.notify()` (a frame that asked for another, e.g. the sideways scroll bar's row appearing), `App::end_turn()`, then `poke.notify_one()` and `cx.quit()` when `App::should_quit`. Keys, the pointer and the input method call it right where they arrive; background results call it from the loop task.
- **Render** (`Root::render`): applies `pending_title` to the window once; resolves the editor font and measures `Metrics`; builds a flex column — the activity bar and the side panel (`side::activity_bar`, `side::side_panel`) beside the editor column (`EditorElement` in `flex_1`, then `PanelElement` at `App::column_heights`'s panel rows, then `TerminalElement` at its terminal rows; each row is `line_height`), with the hidden terminal strip shaded when a shell drag targets it; then the overlays (`overlay_areas`: the palette over the whole window, the cheat sheet / Keyboard Shortcuts view over the editor area), the dialog, the context menu, and the status bar as the window's **last row** (`StatusElement`, one `line_height`). It writes `App::screen` (the window's cells), `terminal_y` and `terminal_strip`.
- **The editor element** (`editor.rs`, the workspace's element): `prepaint` measures the font, asks `App::workspace_frame(cols, rows)` for the groups' tab bars, editor rects and dividers, then per group lays out what it shows — `App::group_bar_geometry` / `group_bar_views` for text / diff / hex / shell (re-laying the rows once when the sideways bar's reserve changed), `group_diff` / `group_hex` / `group_shell` / `group_layout` for the content, the banner, the splash, and `typeset_markdown` for a preview. Each `group_*` returns a `GroupLayout` (the rows to paint plus a small `GroupHits`); the element keeps the rows, attaches `group_bar_views`' result to the hits, collects the `GroupLayouts`, calls `App::fill_popups(&layout, &layouts)`, and keeps a `Frame { bounds (the focused group's editor), metrics, grid, cursor, origin, layout, layouts }`. `paint` registers the mouse handlers (`listen`), paints the groups' rows or cells, banners, bars, tab bars, dividers, drop shade, find widget and popups, and calls `App::after_frame()` once it has painted. `Root.frame` is therefore last frame's truth: the mouse resolves against it, the way the TUI uses last frame's `HitMap`, and hands its `layouts` back to `workspace_target` / `workspace_mouse_with` / `workspace_drag_point`.
- **`Frame`** converts pixels to cells (`window_cell_at` from the workspace's top left, `cell_at` from the focused editor) and cells to pixels (`text_cell_origin`, `cell_bounds`, which takes a `CellRect` or a ratatui `Rect`). `Metrics` is the cell: the editor font at `font_size`, `advance` = the em advance of `m`, `line_height` = ascent − descent (at least `font_size`).

## The elements and what they paint

Every element fills its parent, asks an `App::*_view` method for the neutral model the TUI paints too, paints it as cells (monospace widgets) or gpui text (the side panel and Markdown), and reports its geometry back to the `Root` for the mouse.

| Module | Paints | Model |
| --- | --- | --- |
| `editor` | every group: tab bar, text rows, diff / hex / shell cells, splash, banner, bars and marks, dividers | `WorkspaceFrame`, `GroupLayout` (`EditorRows`, `DiffRows`, `HexRows`, `TermRows`, `GroupHits`), `GroupBarViews`, `splash_items` |
| `side` | the activity bar and the side panel: Explorer tree, File / Git History sections, Source Control list and COMMITS pane, the resize sash | `App::activity_items`, `side_explorer`, `side_scm` |
| `side_search` | the Search view: header rows (query, toggles, replace, details, messages) and the fitted results list; its inputs are `FieldElement`s | `App::side_search` |
| `side_tools` | the Tools view: one row per tool | `App::side_tools` |
| `side_review` | the Code Review view: summary, FILES, CONVERSATIONS and PENDING as `ROW_H` rows | `App::side_review` |
| `panel` | the bottom panel: tab strip, Problems / Locations lists, a task tab's frame and terminal | `App::panel_view` |
| `terminal` | the terminal area: its border row, the groups' tab bars and shell grids | `App::terminal_frame` |
| `status` | the window's bottom row | `App::status_view` |
| `popups` | the hover, completion list, code actions and lightbulb over the editor | `WorkspaceFrame::popups` |
| `find` | the find / replace widget over the active editor; inputs are `FieldElement`s | `FindView` |
| `dialog` | the modal prompt over everything, its field a `FieldElement` | `DialogView` |
| `overlay` | the palette, cheat sheet and Keyboard Shortcuts view, as backdrops that take outside presses and the wheel | `PaletteView`, `CheatView`, `KeysPane` |
| `menu` | the context menu at its anchor pixel (`deferred`, kept in the window) | `App::context_menu_view` |
| `markdown` | a Markdown preview tab typeset with gpui text: proportional body, scaled headings, monospace code and tables, a layout cached per (document, width, font), pointer selection of the rendered text | `jed::gui::markdown::Blocks` |
| `field` | a one-line text field: text, placeholder, selection, caret, sideways scroll; `FieldGeom` maps a pointer x to a byte offset | `FieldText` |
| `font` | which installed family `font_family` means (the requested one when installed, else fontconfig's monospace match, else a known list), ligatures off, and one warning per resolve when the family was replaced or isn't fixed-width | — |

## Keys, the input method and the pointer

- **Keys** (`keys.rs`): a gpui key event becomes the crossterm `KeyEvent` jed's keymap and `handle_event` take; the keymap (data, shared with the TUI) does every lookup, so no gpui `actions!` exist for keys. `Root::key_down` first shows the caret (`note_input`) and asks `keys::types_text`: a keystroke that types text and isn't bound to anything is left to gpui, which hands it to the input handler. Everything else goes through `App::handle_event(Event::Key)` and `turn`.
- **The input method** (`input.rs`): `EntityInputHandler` over the active text tab. Ranges are UTF-16 code units of the whole document (`pos::byte_to_utf16` / `utf16_to_byte`). Unmarked text is typed like keys (`App::ime_type`), so completion, pairs and an open prompt see it; a composition replaces its marked range through `App::ime_replace` (one `Buffer::edit`). `Root.marked` keeps the marked range and the buffer revision, so an edit elsewhere drops it.
- **The pointer** (`Root::pointer`, the editor element's handlers): a press focuses the window. A drag in the dialog's field, an overlay drag, a side drag and a panel drag keep the events while they last (moves and the release, even outside the element); otherwise the element's `Pointer` maps to a `PointerKind` (`Down` / `Up` / `Move { button }`), a press carrying gpui's `ev.click_count` (the platform's own double-click interval and distance) and moves and releases 0, which `MouseAction::new(kind, click_count)` makes the action out of. The action carries no cell: the window cell `Root` resolved stays beside it (`workspace_mouse_with` gets `x`, `y`) and anchors the terminal frontend's menus. Over a find input the element measures the byte offset under the pointer and passes it with the event (`workspace_target` / `workspace_mouse_with` take it; nothing is written back to the frame). The target is `App::terminal_target` below `terminal_y`, else `App::workspace_target`; `App::pointer_for` gives its neutral shape, which the editor element applies with `set_window_cursor_style` (`cursor_style_for`); `App::workspace_mouse_with` handles the event. A right press on a tab opens the menu below the tab (placed from its cell), elsewhere at the pixel.
- The side panel, activity bar, panel, terminal area, status bar and menu elements each report their own presses and moves (`Root::side_down`, `side_context`, `side_bar_down` / `side_bar_move`, `panel_event`, `terminal_event`, `status_event`, `menu_event`): they only say *where* the pointer is; `Root` resolves it against the last layout and sends the shared `MouseTarget` / `MouseAction` to `App::mouse_on` or the area's `*_mouse`. Drags that begin in an element continue through `Root::pointer` so a release outside it still ends them. The wheel goes through `Root::wheel` / `side_wheel` / `panel_wheel` / `terminal_wheel` / `overlay_wheel`: one fractional `PointerKind::Wheel` action per gpui event, the elements turning `ScrollDelta` through `editor::scroll_lines` (`ScrollDelta::Lines` is `WHEEL_LINES` rows a notch (`SIDE_STEP` columns sideways), `ScrollDelta::Pixels` lines by dividing by the cell). The core keeps the fraction per surface, so the GUI keeps no residue; a terminal program still gets whole notches, the core accumulating its lines.
- `MouseTarget`, `MouseAction` and `DragPoint` are jed's frontend-neutral vocabulary (`mouse_target.rs`); the GUI resolves exactly the targets the TUI's `HitMap` does. `MouseAction` carries a `PointerKind` and a `click_count` (0 on a left press is one click; the core never counts from a cell), and a wheel's size is in the event; it carries no cell. The TUI's resolver keeps the raw cell and supplies it where the core needs one (the drag points, the touch hold, a menu anchor); the GUI places its menus at the pixel (`Root::menu_at`).

## The neutral style → gpui

The row models carry `jtui::style::Style` (foreground, background, an optional underline colour, modifiers). `editor::hsla` turns an `Rgb` into gpui's `Hsla`; `colors(style, base)` resolves a cell's foreground and background, letting the base fill an open side and swapping them for `REVERSED`; `paint_text` paints a run's background, then shapes the glyphs with a forced advance (one cell per plain char, a wide grapheme's own width), with bold / italic fonts, underline (wavy when `style.underline` is a colour: diagnostics, spelling) and strikethrough. Colours come from the theme's neutral styles (`Theme::neutral(key)`) only; no colour is constructed outside a `theme.rs`.

## Layout constants

Pixels are the side panel's unit, cells the editor column's.

- The activity bar is 48 px wide (`side::ACTIVITY_W`); the side panel's title row 35 px (`TITLE_H`), a section header 24 px (`HEADER_H`), every list row 22 px (`ROW_H`), a tree level's indent 12 px, the resize sash's grab area 5 px.
- The side panel's width is `side_width` **cells of the editor font** (so the terminal's border drag keeps its unit), clamped between `MIN_SIDE_WIDTH` (12) and the window's cells right of the activity bar less `MIN_EDITOR_WIDTH` (20); its body rows are `(height − body_top) / ROW_H`. Search, Tools and Code Review have no header row.
- The editor column's rows are the window's cells less the status bar's one; `App::column_heights` gives the bottom panel's and terminal area's heights (their settings, clamped so the editor keeps `MIN_EDITOR_HEIGHT` 5 and each area gets `MIN_PANEL_HEIGHT` / `MIN_TERMINAL_HEIGHT` 4 when it fits). The status bar is one `line_height`.
- The editor grid is `Metrics::cells(bounds)`; the window opens 1000 × 700.

## The status bar (gui-k1)

`StatusElement` fills the window's last row, asks `App::status_view(cols)` for `status_rows`' neutral row (base colour, runs, and each clickable item's rect) and paints it with the editor font, reporting `StatusState { view, metrics, origin }`. A press or move inside the bar goes to `Root::status_event` → `App::status_target(view, x, y)` (`MouseTarget::StatusProblems` / `StatusIndentation` / `StatusLanguage` / `StatusEnvironment`, else `Status` inside the bar, else `Nothing`, and `Nothing` while a prompt is open) → `App::status_mouse`, which lets a prompt or overlay take it and otherwise runs `mouse_on`. The bar's row is carved out of everything above it: the editor column's rows, the overlay areas and the side panel all stop above it. Its items are the TUI's: problem counts (toggle the panel), indentation and language (their pickers), the task environment.

## Scroll bars and the marks column (gui-k2)

`App::group_bar_geometry(group, area)` carves a group's editor area into the content rect plus its bars: a vertical bar (always reserved; a diff tab's track starts below its header), a marks column one cell left of it (text and diff tabs always keep it, even with no marks), and for a text or diff tab the sideways bar's row (kept only while wanted). `App::group_bar_views(group, &bars, text)` then resolves, after the rows are laid out, each `BarView`'s `Scroll`, look and `ScrollBarHit` and its neutral cells (the thumb in the slider colours, the marks in their key), and `MarksView` for the changed lines (`scrollbar_rows::text_marks` / `diff_marks`); `relayout` says the sideways bar's reserve changed, so the editor element lays the rows out again within the same frame. The views go into the group's `GroupHits::bars`, which the element collects into its `GroupLayouts` for the pointer: `workspace_target` turns a bar cell into `MouseTarget::ScrollBar`, and `workspace_drag_point` a drag into `DragPoint::ScrollBar`. A terminal-area group still carries them in `GroupFrame::bars`, filled by `terminal_frame`. Text, diff, hex and shell tabs and the terminal area all have bars; the wheel and track presses work over each. The TUI paints the same cells from `jtui::scrollbar_draw`, so the two frontends' bars cannot drift.

## Window polish (gui-k3)

- **Title**: `App::take_title` (the `.workspace` `[window] title`, else the branch) is taken once per change by `Root::turn`, and the next frame sets the window's title.
- **Caret blink**: a 500 ms task (`blink_loop`) toggles `Root::blink` while `cursor_blinking` is set; `cursor_visible` hides the caret in the off half and is always true without blinking; any input (`note_input`) shows it again at once. The editor element draws the caret only when `cursor_visible`.
- **Pointer shapes**: `App::pointer_for(&MouseTarget)` is the neutral shape (I-beam over text and fields, resize arrows over borders and dividers, a hand over clickable items, a shell or task program's OSC 22 shape); `editor::cursor_style_for` maps it to gpui's cursor, which the editor element applies each frame (not while a prompt or overlay takes the mouse, whose native elements set their own cursors).
- **Menus**: `main.rs`'s app and Edit menus (see Start-up).
- **Theme parity**: `gui_k3_each_area_paints_its_tui_theme_key` checks that each area's neutral model is its TUI theme key and that `hsla` gives the TUI's colour.

## The model seams (`jed::gui`)

The GUI builds on the `pub mod gui` facade in `jed/src/lib.rs`: everything else in jed stays private, and a new frontend need goes there. It re-exports:

- `App`, `Loaded`, `load`, `Command`, `Motion`, the settings types and `pos`; `App::begin` / `detach_events` / `deadline` / `handle_wake` / `take_redraw` / `request_redraw` / `should_quit` / `shutdown` are its loop API.
- The `App` methods in `app/gui*.rs` (see [app.md](app.md#app-submodules-detail)): the workspace / side / panel / terminal / status / overlay / dialog views and their pointer entry points, the row builders and the `demo_*` test hooks. `group_layout` / `group_diff` / `group_hex` / `group_shell` return a `GroupLayout` (the rows plus `GroupHits`); the frontend hands its `GroupLayouts` back to the pointer entries.
- The neutral row and view modules shared with `ui/`: `editor_rows`, `diff_rows`, `hex_rows`, `term_rows`, `panel_rows`, `status_rows`, `scrollbar_rows`, `tab_bar`, `overlay_rows`, `popup_rows`, `dialog_rows`, `find_rows`, `splash`, and the side views' models (`explorer_rows`, `history_rows`, `scm_rows`, `search_rows`, `tools_rows`, `review_rows`). They carry `jtui::style::Style` cells (`Canvas`) and draw nothing.
- The mouse vocabulary (`mouse_target`), the layout types (`CellRect`, `Rect`, `Position`, `GroupId`, `ScrollTarget`, `ScrollBarHit`, the `MIN_*` constants), the crossterm events `App::handle_event` takes, `jtui` (style, theme, scrollbar, split, terminal) and, under `testing`, `jterm::testing`.

## Tests (`gui_tests.rs`)

All the window tests are `#[gpui::test]`s in one file (`gui_tests.rs`; `main.rs` has two plain unit tests for the title and menus), named `gui_<subtask>_*` (`gui_e_*` typing and the input method, `gui_f_*` tabs and groups, `gui_g_*` side panel, `gui_h_*` popups and overlays, `gui_i_*` diff / hex / Markdown, `gui_j_*` terminals and panel, `gui_k*` status bar, bars and window polish). Each runs the real `Root`, elements and handlers in gpui's test platform (a no-op text system with 8.4 px cells) over `Loaded::scratch` (a temp-dir workspace with no terminal), with a tokio runtime entered and no loop task (`Root::new(app, None, cx)`: a tokio worker waking the test scheduler panics): `until` pumps results and due timers by hand, `run` runs a command and a turn. The helpers are in [testing.md](testing.md#the-gpui-window-harness-jed-gui).

The model half of each subtask's done-when is a `jed/src/gui_*_tests.rs` (plain `#[test]` / `#[tokio::test]`s against `App` and the neutral models, no window); the two halves together cover the task's done-when.
