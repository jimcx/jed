---
id: gui_pointer_input
name: Neutral pointer input
summary: the core takes pointer events in its own vocabulary (button, click count, fractional wheel deltas), not crossterm's mouse events in cells
status: open
priority: 0
dependencies: [gui]
---

After the `gui` task, mouse input reaches the core as `MouseAction { kind: crossterm::MouseEventKind, at: (u16, u16) }` (`mouse_target.rs`), and the core counts clicks itself from `at` (`app/mouse.rs`). `jed-gui` builds crossterm events by hand (`root.rs`), invents cells where there are none (a side panel row press as `(0, row index)`, other presses as `x / advance, y / ROW_H`), passes `(0, 0)` for moves and the wheel, and ignores gpui's `click_count`. The wheel is replayed as repeated `ScrollUp` / `ScrollDown` events of `WHEEL_LINES` (3) rows each, with the GUI keeping the fractional residue. A review of the core / frontend boundary (after gui-i3) ranked this second after the chrome (`gui_native_chrome`).

**Pointer vocabulary.** `MouseAction` becomes `{ kind: PointerKind, modifiers, click_count: u8 }` with `PointerKind { Down(Button), Up(Button), Move, Wheel { x: f32, y: f32, unit: Lines | Pixels } }` (jed's own types; `Button` includes back / forward).
- The TUI's resolver (`app/mouse_hit.rs`) converts crossterm events and counts clicks itself (`ClickTracker` moves there, behaviour unchanged).
- The GUI passes gpui's `click_count`, so the platform's double-click interval and distance apply.
- Things that needed `at` for anchoring (touch hold, popup anchors) take a model position or the target instead.

**Scrolling input.** The core gains `scroll_by(target, dx, dy)` in fractional lines (pixels are the frontend's: it divides by its line height). Views keep whole-row scrolling until `gui_smooth_scroll` adds the sub-row offset; until then the fraction accumulates in the view, not in the GUI. The TUI's wheel is `scroll_by(.., ±mouse_wheel_scroll_lines)`.

  - Needs: the `gui` task (gui-c's `MouseTarget` / `mouse_on` / `drag_*`), `app/mouse.rs`, `app/mouse_hit.rs`, jed-gui `root.rs`
  - Done when:
    - No crossterm mouse type crosses into `mouse_on` / `drag_*`; jed-gui builds no crossterm mouse event and invents no cell coordinate.
    - A double / triple click in the GUI follows the platform's click count; the TUI's click counting is unchanged (its tests pass unchanged).
    - A trackpad's small deltas accumulate into line scrolls in the core, with no replayed events.
    - `#[gpui::test]` tests feed click counts and fractional deltas.
  - Deferred: pixel-precise scrolling (`gui_smooth_scroll`); pen / touch pressure
