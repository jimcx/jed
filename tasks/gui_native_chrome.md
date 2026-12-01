---
id: gui_native_chrome
name: Native chrome in the GUI
summary: jed-gui's tab bars, dividers, popups, palette, dialogs and find widget laid out by the GUI from content models, not terminal cell boxes
status: open
priority: 0
dependencies: [gui, gui_pointer_input]
---

After the `gui` task, everything around the text in `jed-gui` (tab bars, split dividers, popups, the palette, dialogs, the find widget) is still placed in terminal cells: the core hands the GUI ratatui `Rect`s and cell paint operations, and the GUI paints them a cell at a time in the editor font. A review of the core / frontend boundary (after gui-i3) found this the largest place where terminal conventions leak into the API. This task makes the core hand over *content* and lets each frontend lay it out: the TUI in cells as today, the GUI with gpui flex in the UI font. The models to copy are the context menu (`MenuView` + a gpui `anchored` element) and the Markdown preview (gui-i4: the core hands over `markdown::Blocks`, the GUI typesets them).

Cell grids stay where they belong: the editor's text area, diff and hex bodies, terminals (`View::fit(text_cols, rows)`, `DisplayCol`, `Canvas`). This task is about the chrome.

**Groups and tab bars.**
- `workspace_frame(cols, rows)` (`app/gui.rs`) lays groups out from `SplitTree::layout(Rect)` in cells, and `GroupFrame.bar` / `editor` / `shade` are cell `Rect`s. The core instead gives the split tree (ratios, directions, group ids); the GUI lays it out in pixels and tells the core each group's text area in cells for `fit`.
- The tab bar is a model, not paint ops (`tab_bar::Op::Fill` / `Text` in cells today): ordered tabs with label, path hint, dirty / pinned / preview / active flags, close button state, the drop indicator and the scroll offset. The TUI lays it out in cells (`TabMetrics`, unchanged output); the GUI in the UI font with padding, icons and its own height. Tab hit tests become tab ids, not cell ranges.
- Dividers: the GUI draws a thin line with a wider hit area, independent of the font size; drags report a ratio (`DragPoint::Divider` already takes one).

**Overlays.**
- `palette_view(area)`, `cheat_sheet_view`, `keys_pane` (`app/gui_overlays.rs`), `dialog_view(cols, rows)`, the find widget (`find_view`) and the editor popups (`popup_place::place`, painted at `px_of(cell)`) return content: rows, pieces, the selected row, fields, and an anchor as a model position (a `ByteIdx` in a group, a row, the window). The GUI sizes and places each box itself (gpui `anchored` / flex), in the UI font, with hover docs wrapping to a pixel width. Cell placement (`popup_place`, the centred dialog box) becomes the TUI's job.
- Clicks on overlay parts resolve to the same `MouseTarget`s as today (`PaletteRow`, `FindPart`, dialog buttons, …), from the GUI's own elements.

**No writeback through the frame.**
- jed-gui stores `GroupFrame.grid` / `diff` / `hex` / `blame_hash` after calling `group_layout` / `group_diff` / `group_hex`, and sets `WorkspaceFrame.field_at` before each pointer event: an order nothing enforces. `group_*` return a `GroupLayout` that carries its own hit data, and a field offset travels in its target (as `FindPart::Input(field, offset)` already does).

**Side panel units.**
- `side_search(rows, cols)` / `side_review(rows, cols)` cut and wrap text by cell count while the GUI draws it in a proportional font; the GUI truncates itself (it already does in `side_review.rs`). `SidePoint.width` and the saved `side_width` are cells of the editor font: the GUI keeps its panel width in pixels (its own session key), the TUI in cells.

**Public types.** `jed::gui` stops re-exporting ratatui's `Rect` / `Position`: a small neutral cell rect for the cell areas that remain, and nothing ratatui-typed in jed-gui. crossterm `KeyEvent` stays the key vocabulary (keymap, recording and PTY encoding share it), converted only at the GUI's root.

  - Needs: the `gui` task (all of it, especially gui-f's tab bars, gui-h's popups and overlays, gui-g's side panel), `gui_pointer_input` (pointer events without cell coordinates), `tab_bar.rs`, `layout.rs` `SplitTree`, `popup_place.rs`, `overlay_rows.rs`, `dialog_rows.rs`, `find_rows.rs`
  - Done when:
    - The GUI's tab bars, dividers, palette, cheat sheet, keys view, dialogs, find widget and popups are laid out by gpui in the UI font (tab height and padding independent of the editor font; hover docs wrap to a pixel width), and every one still works with the mouse.
    - No `GroupFrame` / `WorkspaceFrame` field is written by the frontend; `jed::gui` exports no ratatui type.
    - The TUI's output is unchanged: its tests pass unchanged.
    - `#[gpui::test]` tests check the GUI's tab bar and overlays through their models (tab ids, rows, anchors), not cell positions.
  - Deferred: theming the chrome beyond the TUI's theme keys; animations (tab open / close, popup fade); a native macOS title bar with tabs
  - Subtasks (one agent and one commit each):
    - gui_native_chrome-a: no writeback and neutral types. `group_*` return a `GroupLayout` with its hit data; field offsets travel in targets; a neutral cell rect replaces ratatui's in `jed::gui`. No visible change.
    - gui_native_chrome-b: groups and tab bars. The split tree and the tab bar model; the TUI lays them out in cells (output unchanged), the GUI with flex in the UI font; tab and divider hits by id and ratio.
    - gui_native_chrome-c: overlays. Palette, cheat sheet, keys view, dialogs, the find widget and the editor popups as content models with model anchors, sized and placed by the GUI; `popup_place` and the dialog box become the TUI's.
    - gui_native_chrome-d: side panel units (the GUI truncates, the panel width in pixels for the GUI), then the done-when tests, gaps and hand checks on Wayland, X11 and macOS. Marks the task ✅.
