---
id: gui_smooth_scroll
name: Smooth pixel scrolling in the GUI
summary: jed-gui scrolls by pixels, follows trackpad deltas and animates jumps, in editors, lists and terminals
status: open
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
  - Deferred: simulated inertia on Linux; smooth horizontal animation for horizontal reveals (jumps); sticky scroll (the scopes pinned at the top); overscroll glow
  - Subtasks (one agent and one commit each):
    - gui_smooth_scroll-a: the model. Add `top_px` to `View`, with carry, clamp, mapping through edits, and `fit`'s extra row. Apply pixel and line deltas, use pixel-precise scroll bar maths, and draw the editor element offset and clipped. State tests include wrapped files and edits while partly scrolled.
    - gui_smooth_scroll-b: animation (`smooth_scrolling`, where the target is set at once and only drawing is animated) for the editor's command-driven scrolls, and popups following the offset.
    - gui_smooth_scroll-c: the rest. Diff (both sides in lock step), Markdown, hex, the list views (side and bottom panels, palette, completion, cheat sheet) and terminal scrollback. Then gaps and hand checks on Wayland, X11 and macOS trackpads. Marks the task ✅.
