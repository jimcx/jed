---
id: gui_pointer_input
name: Neutral pointer input
summary: the core takes pointer events in its own vocabulary (button, click count, fractional wheel deltas), not crossterm's mouse events in cells
status: in-progress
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
  - Subtasks (one agent and one commit each):
    - ✅ gui_pointer_input-a: the vocabulary. `mouse_target.rs` gains `PointerKind { Down(Button), Up(Button), Move, Wheel { x, y, unit } }`, `Button { Left, Middle, Right, Back, Forward }` and the wheel unit; `MouseAction` carries `kind: PointerKind` plus `click_count: u8`, with crossterm left at the edges. The TUI's resolver (`app/mouse_hit.rs`) converts crossterm events and counts clicks there (`ClickTracker` moves from `app/mouse.rs`); every core match uses the new kinds, and the wheel's lines come from the event. `at` stays for now, and jed-gui compiles through a temporary constructor (its click count is 0). Tests: the event mapping (every crossterm kind, incl. back / forward) and the TUI's click counting unchanged. For b: `MouseAction` still has `at`, `MouseAction::new(MouseEventKind, at)` is the temporary seam, and `App::click_count` counts from `at` when the action has none; b removes all three. `PointerKind::Move` carries `button: Option<Button>` (crossterm's `Drag(button)` must stay button-motion for `jterm::mouse::encode`); the forward/reverse crossterm conversions live in `mouse_target.rs`. `MouseAction` lost `Eq` (f32 in `PointerKind`).
    - ✅ gui_pointer_input-b: dropping `MouseAction.at`. The TUI's resolver keeps the raw cell itself (drag points, the touch hold's swipe test, the click tracker); popup and tab-menu anchors come from the target / a model position; `Drag::Press` replays without a cell. jed-gui stops inventing cells (no `(x / advance, y / ROW_H)`, `(0, row)` or `(0, 0)`) and constructs the action without one. Tests: touch tap / hold / swipe, context menus placed from the target, targets in both frontends resolved without a cell. For c: `MouseAction` is `{ kind, modifiers, click_count, outside_side }`; `App::click_count` is gone (the five sites read `a.click_count`); the TUI's cell travels as a parameter (`route_mouse(target, a, at, replay)`, `mouse_on_with(.., at: Option<(u16,u16)>)`, `workspace_mouse_with` passes its frame cell); `MouseAction::new(MouseEventKind, click_count)` is the temporary constructor (d takes `PointerKind`); a left `Down` with count 0 is one click; gui actions count 0 until d.
    - gui_pointer_input-c: fractional scrolling in the core. `App::scroll_by(target, dx, dy)` takes fractional lines and accumulates the fraction in the core (views keep whole-row scrolling until `gui_smooth_scroll`); the TUI's wheel and sideways wheel become `Wheel` events of `WHEEL_LINES` / `SIDE_STEP` lines, and a terminal program's wheel report still gets whole lines. Tests: small deltas add up to the rows they cross on both axes, with no `ScrollUp` / `ScrollDown` replay.
    - gui_pointer_input-d: jed-gui's pointer input. gpui's `click_count` travels in `PointerKind::Down` / `Up` (the platform's double-click interval decides), and the wheel passes fractional line deltas (gpui's pixels divided by the editor's line height) straight to the core, so the `wheel_residue` replay goes; jed-gui builds no crossterm mouse event. `#[gpui::test]`s feed a platform click count and fractional deltas; docs (`docs/dev/gui.md`, `testing.md`, `conventions.md`) follow. Marks the task ✅.
