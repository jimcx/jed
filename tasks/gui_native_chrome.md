---
id: gui_native_chrome
name: Native chrome in the GUI
summary: jed-gui's tab bars, dividers, popups, palette, dialogs and find widget laid out by the GUI from content models, not terminal cell boxes, in a VS Code look with native tab dragging
status: in-progress
priority: 0
dependencies: [gui, gui_pointer_input]
---

After the `gui` task, everything around the text in `jed-gui` (tab bars, split dividers, popups, the palette, dialogs, the find widget) is still placed in terminal cells: the core hands the GUI ratatui `Rect`s and cell paint operations, and the GUI paints them a cell at a time in the editor font. A review of the core / frontend boundary (after gui-i3) found this the largest place where terminal conventions leak into the API. This task makes the core hand over *content* and lets each frontend lay it out: the TUI in cells as today, the GUI with gpui flex in the UI font. The models to copy are the context menu (`MenuView` + a gpui `anchored` element) and the Markdown preview (gui-i4: the core hands over `markdown::Blocks`, the GUI typesets them).

Cell grids stay where they belong: the editor's text area, diff and hex bodies, terminals (`View::fit(text_cols, rows)`, `DisplayCol`, `Canvas`). This task is about the chrome.

**Groups and tab bars.**
- `workspace_frame(cols, rows)` (`app/gui.rs`) lays groups out from `SplitTree::layout(Rect)` in cells, and `GroupFrame.bar` / `editor` / `shade` are cell `Rect`s. The core instead gives the split tree (ratios, directions, group ids); the GUI lays it out in pixels and tells the core each group's text area in cells for `fit`.
- The tab bar is a model, not paint ops (`tab_bar::Op::Fill` / `Text` in cells today): ordered tabs with label, path hint, dirty / pinned / preview / active flags, close button state, the drop indicator and the scroll offset. The TUI lays it out in cells (`TabMetrics`, unchanged output); the GUI in the UI font with padding, icons and its own height. Tab hit tests become tab ids, not cell ranges.
- Dividers: the GUI draws a thin line with a wider hit area, independent of the font size; drags report a ratio (`DragPoint::Divider` already takes one). `MouseTarget::Divider` carries a cell `jtui::split::Divider` today: it carries the split's identity instead (its tree path and whether it is the terminal area's), and the TUI keeps `Divider::ratio_at` over its own cells.
- The terminal area's groups, dividers and border (`terminal_frame`, `terminal_target`) move to the same pixel layout.
- Once the GUI lays the chrome out itself, `workspace_frame`'s cell rects, `workspace_target` / `workspace_drag_point` / `terminal_target`'s cell lookups and the GUI half of `group_bar_geometry` go. Content hits come from a per-group entry (`group_content_target(group, col, row)`, the text / diff / hex / shell half of `group_editor_target`), with the GUI finding the group and the cell inside its content rect.

**The VS Code look.** The chrome follows VS Code's defaults, not the TUI's cell grid:
- Split dividers are 1 px lines (`editorGroup.border`), with a 4 px grab area centred on the line (VS Code's sash) that shows the resize pointer. Groups meet at the line, with no blank cell between them.
- Tab bars are 35 px high. Each tab has 10 px of padding left and right, the file icon / kind and the label in the UI font, the description (the parent folder of tabs with the same name) dimmed, and a 20 px close button. The button shows on the active tab and the hovered tab; a dirty tab shows a dot in its place until hovered. 1 px separators between tabs (a new `tab.border` key). The active tab takes the editor's background and joins the editor below it, inactive tabs `tab.inactive`, the active tab of an unfocused group `tab.unfocusedActive`.
- Tabs that overflow the bar scroll sideways in pixels: the wheel and a trackpad move the strip, a thin scroll bar shows on hover at the bar's bottom edge (VS Code's), and activating a tab scrolls it into view. The GUI keeps this offset itself; the TUI's `group.scroll` / `shift` (in tab indices) stay the TUI's. No `‹ ›` arrows in the GUI.
- These sizes live in one style table in jed-gui (`style.rs`: heights, paddings, radii, sash widths, the drag threshold, animation times), read by every chrome element, so the look is tuned in one place. Colours still come from the theme's keys (`Theme::neutral`); new keys go in `own_entries` / `widget_entries` with a value in every built-in theme.

**Native tab dragging.** Dragging a tab feels like VS Code's, not a cell-snapped TUI drag:
- A press on a tab only starts a drag after it moves 4 px, so a slightly shaky click still activates the tab. The drag uses gpui's drag-and-drop (`on_drag` with a drag view): a translucent copy of the tab (icon and label) follows the pointer at the offset where it was grabbed, and the pointer shows the move shape.
- Over a tab bar, a 2 px insertion line (`tab.dropMarker`) sits in the gap between the two tabs either side of the pointer's x (each tab's midpoint decides), or after the last tab over the bar's empty end. The tabs themselves don't move.
- Over a group's content, a translucent overlay (`editorGroup.dropBackground`, a new key) covers the half that will split off, or the whole group for a move into it. VS Code's thresholds: the edges' outer third splits, the centre moves. The overlay animates between zones (about 150 ms). The terminal area's groups and the hidden terminal area's strip take shells the way they do today.
- The GUI resolves each move to the existing `TabDrop` (`TabBar { group, index }`, `Editor { group, side }`, `TerminalStrip`) and calls the shared `drag_move` / `drag_end` through `DragPoint::Tab`, so reordering, moving between groups, edge splits, `can_dock` and docking into the terminal area stay in `app/tab_drag.rs`, unchanged for the TUI. Esc cancels the drag, and so does a release outside the window or over something that isn't a drop target. The tab stays where it was.
- Drops stay inside the window: there is no tearing a tab off into a new window.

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
    - Split dividers in both the editor and the terminal area are 1 px lines that drag from a 4 px grab area. Tab bars have the VS Code sizes above, taken from the style table, and scroll sideways in pixels.
    - Dragging a tab moves a copy of it under the pointer once it has moved 4 px. The insertion line and the content overlay show where it will land. Dropping reorders it, moves it to another group or splits a group at an edge, as the TUI's drag does. Esc and a release outside the window leave the tab where it was.
    - No `GroupFrame` / `WorkspaceFrame` field is written by the frontend; `jed::gui` exports no ratatui type.
    - The TUI's output is unchanged: its tests pass unchanged.
    - `#[gpui::test]` tests check the GUI's tab bar and overlays through their models (tab ids, rows, anchors), not cell positions.
  - Deferred: theming the chrome beyond the TUI's theme keys; animations (tab open / close, popup fade, tabs sliding apart during a drag); a native macOS title bar with tabs; tearing a tab off into a new window (needs several windows over one `App`); from gui_native_chrome-a: `GroupLayout::content`/`group` and `GroupLayout::hex_rows` have no readers yet (b/e use them when the chrome moves, or drop them), and the `Drawn` (frame + `GroupLayouts`) test wrapper is copied in `gui_h_tests` / `gui_i_tests` (move it to a shared helper if a third file needs it)
  - Subtasks (one agent and one commit each):
    - ✅ gui_native_chrome-a: no writeback and neutral types. `group_*` return a `GroupLayout` with its hit data; field offsets travel in targets; a neutral cell rect replaces ratatui's in `jed::gui`. No visible change. For b: `group_*` return `GroupLayout { rows: GroupRows, hit: GroupHits }`; jed-gui collects the `GroupHits` into `GroupLayouts`, keeps the rows in its laid-out groups, and hands the layouts plus the measured find offset to `workspace_target` / `workspace_drag_point` / `workspace_mouse_with` (`fill_popups` takes them too). `WorkspaceFrame.field_at` and the editor path's `GroupFrame.grid/diff/hex/blame_hash/bars` are gone (terminal-area groups keep `shell`/`bars`, filled by `terminal_frame`). `CellRect` (`layout.rs`) is the frame geometry only; the row/hit models still use ratatui `Rect` until b–d rewrite them.
    - gui_native_chrome-b: groups, dividers and tab bars. The split tree laid out in pixels by the GUI (editor and terminal areas), dividers by their place in the tree, and the tab bar model. The TUI lays them out in cells (output unchanged), the GUI in the VS Code look from `style.rs` with its pixel sideways scroll. Tab, divider and content hits by id, ratio and `group_content_target`, and the GUI's cell geometry removed.
    - gui_native_chrome-c: native tab dragging. The 4 px threshold, the drag view, the insertion line, the animated content overlay and the terminal strip, resolved to `TabDrop`; Esc and a release outside the window cancel.
    - gui_native_chrome-d: overlays. Palette, cheat sheet, keys view, dialogs, the find widget and the editor popups as content models with model anchors, sized and placed by the GUI; `popup_place` and the dialog box become the TUI's.
    - gui_native_chrome-e: side panel units (the GUI truncates, the panel width in pixels for the GUI), then the done-when tests, gaps and hand checks on Wayland, X11 and macOS. Marks the task ✅.
