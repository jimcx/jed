---
id: gui_proportional_fonts
name: Proportional fonts in the GUI editor
summary: jed-gui's editor laid out and hit-tested by shaped glyph widths, so any font works
status: open
priority: 0
dependencies: [gui]
---

`jed-gui`'s editor can use a proportional font (`font_family = "Inter"`) as well as a monospace one. It also gets the shaping a GUI font allows: kerning, and ligatures when the font has them, behind `font_ligatures`, off by default. The terminal UI is unchanged: a cell is a cell.

**Measuring.** `DisplayCol` stays the unit for everything that means "columns". That covers `insert_spaces` indentation, rulers set in columns, the status bar's `Col`, and tab stops (`tab_width` × the width of a space). Screen x becomes a separate measure the GUI supplies.
- **Measure trait.** `buffer::pos` gains a `Measure` trait: the advance of a grapheme at an x position, from which tabs and the x ↔ byte conversions follow.
  - `Cells` is the monospace implementation. It is today's `display_grapheme` maths, used by the TUI and by a monospace GUI font, so nothing slows down when the font is fixed-width.
  - The GUI's `Shaped` implementation reads widths from gpui's `ShapedLine` (`x_for_index`, `closest_index_for_x`).
  - Conversions stay in `buffer::pos`, per the position invariant.
- **Shaped line cache.** Shaped lines are cached per (line text, font, size), and kept per view only for drawn lines, so shaping happens once per edited or newly visible line.

**What reads x instead of columns** (behind `Measure`, monospace unchanged):
- Up and down movement's goal column becomes a goal x (VS Code). This includes moving past a shorter line and back, and Cmd+Up and Down with many selections. It stays O(selections · log n) through `pos::LineWalker`.
- Mouse hit-testing in the editor and drag selection. Alt + drag box selection lays out by x and makes one selection per line where the box crosses it.
- Soft wrap breaks at a pixel width (`wrap::Wrap` takes a `Measure`). Continuation rows keep the line's indentation width.
- Horizontal scrolling, the horizontal scroll bar, and `reveal_*` in x.
- Popup anchoring (hover, completion, signature, code actions, rename, the find widget's match reveal), the bracket-match and indent-guide positions, whitespace dots, and the squiggle, occurrence and selection rectangles.

**Diff and Markdown.** Diff tabs use the same font and `Measure`; the Markdown preview is typeset by the GUI already (gui-i4). Hex tabs, terminals and the cheat sheet stay monospace.

- **Settings (GUI only):**
  - `font_family` takes any family, with a monospace fallback chain when a glyph is missing.
  - `font_ligatures` (bool, default false).
  - `line_height` (multiplier, default 1.3).

  - Needs: the `gui` task (especially `gui-e`'s editor element and `editor_rows`), `buffer::pos`, `wrap::Wrap`, `edit.rs` movement, the `gui-c` editor mouse targets, `ui/popup.rs` placement
  - Done when:
    - The GUI editor in a proportional font draws, wraps, scrolls and hit-tests correctly. Clicks land between the right graphemes, up and down keep the goal x, and box selection follows x.
    - The behaviour with a monospace font is unchanged: TUI tests unchanged, and the GUI's monospace tests still pass.
    - Ligatures render when `font_ligatures` is on and split cleanly when the cursor or a selection edge is inside one.
    - Cmd+Shift+L with 60k selections still renders within `SLOW_FRAME` in a proportional font.
  - Deferred: proportional fonts in terminals or hex (never); per-token font styles beyond bold and italic; bidirectional text (right-to-left runs drawn, but logical-order cursor movement only); variable-width fonts in the TUI (not possible)
  - Subtasks (one agent and one commit each):
    - gui_proportional_fonts-0: the rows carry their source and carets are a list (found by a review of the core / frontend boundary after gui-i3). `editor_rows::Run` gains its `ByteIdx` range (whitespace dots and tab arrows map to the bytes they stand for), so hit tests and the IME's `bounds_for_range` / `editor_cell_of` read the laid-out rows instead of re-deriving `line_of` / `display_col` (and work while wrapping). `EditorRows` returns `carets: Vec<(row, col, primary)>` instead of one `cursor` with the secondary carets baked into run styles; the TUI keeps drawing a secondary as a reversed cell, the GUI draws every caret alike (and can blink them). TUI output unchanged.
    - gui_proportional_fonts-a: the `Measure` trait in `buffer::pos` with the `Cells` implementation. Port `display_col` / `byte_at_col` callers that mean screen x (movement goal, wrap, hit-tests, horizontal scroll, popups) to go through it, with no behaviour change. Tests show `Cells` equals the old maths over the fuzz corpus.
    - gui_proportional_fonts-b: the GUI's `Shaped` measure with its shaped-line cache. The editor element paints and hit-tests through it, covering clicks, drags, selections, cursors, squiggles, whitespace and indent guides. Includes the `font_family` fallback and the `line_height` setting.
    - gui_proportional_fonts-c: goal-x vertical movement, box selection by x, wrap at a pixel width, horizontal scroll and reveal in x, and popup anchoring. Diff tabs share the font (the Markdown preview is already typeset: gui-i4). Then `font_ligatures` (cursor and selection inside a ligature), the 60k-selection budget test, and hand checks. Marks the task ✅.
