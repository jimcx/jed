---
id: minimap
name: Minimap
summary: a syntax-coloured, git-aware overview of the file beside the editor, in the TUI and the GUI
status: open
priority: 0
dependencies: []
---

A minimap beside each text tab (VS Code's): a scaled-down picture of the file, in its syntax colours, with git changes, diagnostics, find matches and cursors marked. A shaded band shows what's on screen, and clicking or dragging scrolls. It is drawn in both frontends from one model.
- **TUI:** Braille cells, 2×4 dots each, so one row covers 4 lines and one cell 2 columns.
- **GUI:** about 2 px per line and 1 px per column, painted as quads.

This replaces the Minimap stretch goal in PLAN.md.

**Placement.** The minimap sits on the editor's right, left of the marks column and scroll bar, which stay where they are. Text, `view.width`, popups and the find widget use the narrower area.
- `minimap_width` is in columns (TUI default 10, which covers 20 text columns per cell row) and in pixels in the GUI (default 80).
- It only shows when the editor is at least `minimap_min_editor_width` columns wide (default 60); narrower groups drop it.
- It is not shown on diff, hex, Markdown preview or shell tabs, or on a buffer that is `TooLarge` for syntax.

**Scale and scrolling** (VS Code's `minimap.size: proportional`).
- When the whole file fits in the minimap's height, it shows the whole file from the top.
- Otherwise the minimap scrolls with the editor. Its first line is placed so that the band's position in the minimap matches the editor's position in the file.
- The band covers the editor's visible lines (with soft wrap, the lines its rows show).
- Clicking outside the band centres the editor on that line. Dragging the band scrolls continuously and keeps the grab, off the minimap too, until release.
- The wheel over the minimap scrolls the editor.
- None of these focus the group or move cursors, like the scroll bar.

**Colour.** Each minimap cell (TUI) or line segment (GUI) takes the colour of the syntax token covering most of its characters, with whitespace not counted.
- TUI: the Braille dots of a cell are set where its 2×4 characters are not whitespace, in the cell's colour on `minimap.background`.
- GUI: the run of each token is a 1 px tall quad per character column, so the token shapes show. Bold and italic are ignored.
- Plain text uses `minimap.foreground`, and a buffer with no grammar draws dots in that colour alone.

**Git and decorations, layered from back to front:**
- The visible-range band: `minimapSlider.background`, `.hoverBackground` and `.activeBackground` (dragging), like the scroll bar's.
- Find matches (`minimap.findMatchHighlight`) and selection occurrences (`minimap.selectionOccurrenceHighlight`), on their lines.
- Diagnostics: error and warning colours on their lines (`minimap.errorHighlight`, `minimap.warningHighlight`). Spell marks are not shown.
- Selections and cursors: every selection's lines in `minimap.selectionHighlight`, with the primary's line marked even in an empty selection.
- Git: a strip along the minimap's left edge, 1 column in the TUI (`▎`) and 2 px in the GUI, built from `quick_diff`'s marks.
  - Added lines in `minimapGutter.addedBackground`, modified in `minimapGutter.modifiedBackground`.
  - Deleted lines are a mark at the line after the deletion, in `minimapGutter.deletedBackground`.
  - Merge conflict regions are in `merge.*` colours.
- New theme keys are added to Dark+ and Light+ with VS Code's colours (and the 256-colour fallback).

**Cost.** The minimap never stalls a frame.
- Syntax spans for minimap lines come through `Highlights::spans` in pieces, bounded by `MAX_QUERY_BYTES`.
- The per-line result is kept in a `minimap::Cache` keyed by (buffer revision, tree version), separate from the editor's regions so it doesn't evict them.
  - It holds one small summary per line: a run list of (start col, len, colour key) capped at `minimap_max_column` (default 120).
  - It is mapped through edits, so only edited lines are summarised again.
- A frame summarises at most a budget of new lines (about 2 ms). Lines not summarised yet draw in `minimap.foreground` until the next frame fills them in. A large file's first view colours in over a few frames.
- Decorations are walked with one index over each sorted list (`quick_diff` marks, diagnostics, find matches, `Selections::overlapping` the minimap's line range), so 60k selections stay O(selections · log n) per frame.

- **Settings:** `minimap` (bool, default false in the TUI, true in the GUI), `minimap_width`, `minimap_min_editor_width`, `minimap_max_column`, `minimap_show_slider` (`always` / `mouseover`, default `mouseover` like VS Code). Plus "View: Toggle Minimap" (`editor.action.toggleMinimap`, palette, unbound), which flips the setting for the session.

  - Needs: `syntax::Highlights::spans` (already designed for the minimap), `quick_diff` marks, `conflict` regions, diagnostics and spell marks (kept apart), find and occurrence matches, `Selections::overlapping`, `scrollbar.rs` (`take_column`, the grab and drag model), `layout` reserving columns, `app/scrollbar.rs`'s drag. For the GUI subtask: `gui-e` (editor element) and `gui-c` (mouse targets).
  - Done when:
    - With `minimap` on, a text tab shows the minimap in syntax colours, with the band over the visible lines and git added, modified and deleted strips at the right lines.
    - Diagnostics, find matches, occurrences and selections are marked.
    - Click, drag and wheel scroll the editor.
    - Long files scroll the minimap with the editor, and narrow groups and non-text tabs drop it.
    - A 1 MB file colours in within a few frames without a slow frame.
    - Cmd+Shift+L with 60k selections stays within `SLOW_FRAME` with the minimap on.
    - The GUI draws the same model in pixels.
  - Deferred: `minimap.renderCharacters` as real tiny glyphs (blocks and dots only); a minimap on diff tabs; `minimap.side = left`; section headers from `// MARK:` comments; hover preview of the line under the pointer
  - Subtasks (one agent and one commit each):
    - minimap-a: the model (`minimap.rs`: scale, first line, band, line ↔ position, the per-line colour `Cache` with its frame budget and edit mapping) and the settings. The TUI's Braille drawing with syntax colours and the band, with the editor's area narrowed (`layout`, `ui/editor.rs`, `ui/mod.rs`). Includes the toggle command and its palette entry.
    - minimap-b: git and decorations in the TUI: the quick diff strip, conflicts, diagnostics, find and occurrence matches, selections and cursors, and the theme keys in Dark+ and Light+. Also the mouse: click to centre, band drag with grab and continue-off, and the wheel, through `HitMap` (or `gui-c`'s `MouseTarget`s if they've landed). Budget tests for 1 MB files and 60k selections.
    - minimap-c: the GUI's minimap element from the same model: per-character-column token quads, the band, decorations and the git strip, and mouse handlers through the `gui-c` targets. Then gaps and hand checks in both frontends. Marks the task ✅.
