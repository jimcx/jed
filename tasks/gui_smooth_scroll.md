---
id: gui_smooth_scroll
name: Smooth pixel scrolling in the GUI
summary: jed-gui scrolls by pixels, follows trackpad deltas and animates jumps, in editors, lists and terminals
status: in-progress
priority: 0
dependencies: [gui, gui_pointer_input]
---

At first, `jed-gui` scrolls the way the TUI does, a whole row at a time. This task makes it scroll by pixels.

**Model.** A view keeps its anchor as today (`top_line`, plus `top_row` within a wrapped line) and gains a sub-row offset, `top_px: f32` in 0 ≤ `top_px` < `line_height`.
- The model clamps it, carries whole rows into the anchor, and maps it through edits as the anchor is mapped.
- The TUI never sets it, so its behaviour and tests are unchanged.
- `View::fit` reports one extra row when `top_px > 0`, so the partly visible bottom row is drawn.

**Input.** Through `gui_pointer_input`'s `scroll_by` (fractional lines). gpui's `ScrollDelta::Pixels` (trackpads, precise wheels) scrolls by exactly that amount. `ScrollDelta::Lines` (a notched wheel) scrolls `mouse_wheel_scroll_lines` × `line_height` pixels.
- Momentum and rubber-banding come from the OS's events on macOS. They aren't simulated on Linux.
- Horizontal deltas scroll horizontally, and Shift + wheel turns vertical into horizontal, as the TUI does.

**Animation.** Behind `smooth_scrolling` (bool, default true, GUI only), a scroll the keyboard or a command causes animates over about 120 ms with an ease-out curve, driven by gpui animation frames. This covers page up and down, reveals, go to line and definition, back and forward, and scroll bar track clicks.
- During the animation the model's position is already the target, so commands, the mouse and tests see the final state at once. Only the drawn offset animates.
- Typing and cursor moves that only nudge the view by a row or so don't animate.
- `smooth_scrolling = false`, and tests, jump straight to the target.

**Where it applies:**
- The editor, including soft wrap (the offset counts screen rows) and the gutter, blame and inline review threads, which move with the text.
- Diff tabs (side by side, with both sides in lock step), Markdown preview and hex tabs.
- The side panel lists, the bottom panel lists, the palette, completion and the cheat sheet. Each list's row model gains the same sub-row offset.
- Shell and task terminals in their scrollback. The live screen stays row-aligned: scrolling back starts at the bottom row's edge, and output arriving while scrolled back keeps the position, as it does today.

**Scroll bars.** These become pixel-precise: the thumb's position and size are in pixels, and drags follow the pointer exactly. The TUI's cell bar is unchanged.

**Popups.** Popups anchored to text (hover, completion, signature help, code actions, the find match, inline rename) follow the offset while open, and close when their anchor scrolls out of view, as the TUI's do.

- **Settings (GUI only):** `smooth_scrolling` (bool, default true); `mouse_wheel_scroll_lines` (default 3, if the TUI doesn't already have it); `scroll_beyond_last_line` keeps its current meaning, measured in pixels.

  - Needs: the `gui` task (`gui-b`'s fit methods and list scroll API, `gui-e` to `gui-j`'s elements), `view.rs` scrolling (`scroll_lines`, `set_top`, `reveal_*`), `wrap::Wrap` row counts, `scrollbar.rs`, `jterm` scrollback offsets
  - Done when:
    - A trackpad scrolls the editor, diff, Markdown, lists and terminal scrollback by exact pixel amounts, with partly visible rows at both edges drawn and clipped.
    - Page down, go to line and reveal animate when the setting is on and jump when it is off, and state reads after the command see the target at once.
    - Wrapped files scroll smoothly through wrapped rows.
    - Scroll bar drags are pixel-precise.
    - Editing while partly scrolled keeps the text still.
    - TUI tests unchanged, and `#[gpui::test]` tests feed pixel and line deltas and check `top_line` / `top_px`.
  - Deferred: hex tabs with the data inspector below the rows (narrow windows) scroll whole rows; `View::scroll_rows_frac` doesn't use `carry_frac` (wrapped rows aren't a plain row index); while the text eases, the scroll bar thumb and marks draw at the target, and popup anchors come from the target layout (one out of view at the target closes at once instead of showing on the way); with wrapping, `View::top_rows` / `set_top_rows` sum the wrap counts up to the top line (O(lines), GUI only; a prefix sum in `wrap::Counts` would make them and `line_at` O(log n)); `bar_in_pixels` is true for text tabs in terminal-area groups, whose wheel still scrolls whole rows (c: make them consistent); `Drag::ScrollBar::grab` is a `u16`, so a pixel thumb drag can drift under 1 px (make it f32 if visible); docs/dev/conventions.md#settings lists GUI-only settings without `mouse_wheel_scroll_lines`; simulated inertia on Linux; smooth horizontal animation for horizontal reveals (jumps); sticky scroll (the scopes pinned at the top); overscroll glow
  - Subtasks (one agent and one commit each):
    - ✅ gui_smooth_scroll-a: the model. Add `top_px` to `View`, with carry, clamp, mapping through edits, and `fit`'s extra row. Apply pixel and line deltas, use pixel-precise scroll bar maths, and draw the editor element offset and clipped. State tests include wrapped files and edits while partly scrolled. For b and c: the offset is `View::top_frac`, a fraction of a row in [0, 1) (the core has no line height; the GUI draws `top_frac × line_height`), not `top_px`. `View::scroll_rows_frac` carries and clamps (no offset on the first or last row); `set_top_line` / `set_top` / reveals zero it, `fit` / `map_through` keep it; `View::draw_rows()` is `height + 1` while partly scrolled (`fit` unchanged; `editor_rows` lays out `draw_rows()`, `EditorRows::top_frac`, `GroupHits::top_frac`). Only a pixel frontend (`App::gui`) routes a text tab's vertical wheel to it (`scroll_text_frac` in `app/mouse.rs`; terminal-area text tabs excluded); everything else still takes whole rows from `WheelFrac`. New GUI-only setting `mouse_wheel_scroll_lines` (default 3) for `ScrollDelta::Lines`. The GUI text tab's vertical bar is pixel-precise: jtui `Scroll::thumb_px` / `top_at_px` (`MIN_THUMB_PX`), `BarView::px` (`PxThumb`), `DragPoint::ScrollBar` in pixels for that bar (`App::bar_in_pixels`), `TextScroll::set_top_f`. jed-gui paints rows from `editor::rows_origin` (shifted up, clipped by a content mask) and `Frame::target` adds the offset for editor hits. Popups, inline review threads, the lightbulb and the find match are still row-anchored (b). `scroll_beyond_last_line` doesn't exist as a setting, so nothing re-measured.
    - ✅ gui_smooth_scroll-b: animation (`smooth_scrolling`, where the target is set at once and only drawing is animated) for the editor's command-driven scrolls, and popups following the offset. For c: the model jumps at once; `View::fit` records the target as absolute rows (`top_rows`, wrapped rows counted) only when `View::track_target()` was called (the GUI's `group_layout`; the TUI computes nothing new) and, while `App::draw_scroll_at(group, Some(row))` is set, lays rows out at the drawn row and `group_layout` restores the target. `EditorRows` carries `target_rows` / `target_by_pointer` / `scroll_key` (buffer, revision, size, wrapping). Pointer scrolls call `View::mark_pointer_scroll` (wheel, thumb drag, touch; a track click doesn't, so it animates). jed-gui's `Root::ease_scroll` keeps a per-group `ScrollAnim` (ease-out cubic, `style::SCROLL_ANIM_MS` 120, jumps for ≤ `SCROLL_ANIM_MIN_ROWS` 2, a pointer scroll, a new `scroll_key`, `smooth_scrolling` off or reduce motion); an animating frame lays out twice. Popups shift by `GroupGeom::row_shift` and hide once their anchor row leaves the area (a row partly above it counts as gone). New GUI-only setting `smooth_scrolling` (default true). Diff / Markdown / hex / lists / terminals don't animate yet.
    - ✅ gui_smooth_scroll-c: tab content and terminals. Diff (both sides in lock step), Markdown (already pixel-scrolled since gui-i4: check it), hex, and shell and task terminals in their scrollback, with a shared carry / clamp helper the lists reuse. (Split from the original c, which also held the lists: about 15 list views was too much for one agent.) For d: the shared carry is `jtui::scrollbar::carry_frac(top, frac, delta_rows, max_top) -> (usize, f32)` (0 at both ends). A list adopts it like `DiffTab`: a `top_frac: f32` on its row model, its pixel wheel calls `carry_frac` with `ListScroll::max_top(len)`, anything setting the top by command / reveal / clamp zeroes it, the row model lays out one extra row while `top_frac > 0`, jed-gui paints with `editor::paint_cells_shifted` (`CellShift { frac, pinned, cols }`) or its own shift, and both the click and the drag hit test add the offset (`GroupGeom::drag_cell` / `Frame::drag_cell` for groups). `App::scroll_frac_surface` (`app/mouse.rs`) routes text, diff, hex, shell and the task terminal when `App::gui`; terminal-area text tabs now take it too. Diff (`DiffTab::top_frac`, header pinned), hex (`HexTab::top_frac`, only the byte rows beside the inspector; with the inspector below, whole rows) and terminals (`Run::scroll_by_frac` / `scroll_frac` in jterm, non-zero only while scrolled back, zeroed by `Run::scroll`) are done; Markdown needed nothing (already pixels, Lines notches use `mouse_wheel_scroll_lines`). Their scroll bars are still cell bars (a bar drag zeroes the offset): d makes them pixel-precise through `Frame::px_track` / `App::bar_in_pixels`, which handle only text bars so far.
    - gui_smooth_scroll-d: the list views (side and bottom panels, palette, completion, cheat sheet) through the same helper. Then gaps and hand checks on Wayland, X11 and macOS trackpads. Marks the task ✅.
