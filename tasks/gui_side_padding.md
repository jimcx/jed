---
id: gui_side_padding
name: Tighter side bar in the GUI
summary: jed-gui's side panel loses its wasted space — a thin section divider instead of a blank row, no scroll bar gutter on every row, a smaller tree indent, one table of side sizes
status: open
priority: 0
dependencies: [gui, gui_native_chrome]
---

jed-gui's side panel (`jed-gui/src/side.rs`, `side_search.rs`, `side_tools.rs`, `side_review.rs`) carries spacing over from the terminal's cell grid and from guesses, and looks looser than VS Code's: in the Explorer the File History and Git History sections each start with a whole blank 22 px row (`history_section`'s divider: a 1 px line in the middle of a `ROW_H` row), every list row ends 15 px short of the panel's edge (`ROW_PR = BAR_W + SASH_W`) whether or not a scroll bar is showing, and the tree indents 12 px a level. The padding values are literals scattered through the four files (`.px(px(8.))`, `.px(px(12.))`, `.py(px(4.))`, `.pl(px(16.))`, `.gap(px(6.))`), so they drift between views. This task tightens them, GUI only: the TUI's cell layout is unchanged.

**Section dividers.**
- A history section's divider is a 1 px `sideBar.border` line on the header's top edge (VS Code's pane separator), with a `style::SASH_GRAB`-sized grab band straddling it, instead of a row of its own. The header row stays 22 px; the row the divider used goes to the section's list (or the tree above it).
- The core counts sections in rows (`side_sections::split`: "a divider row, a header…", `SECTION_MIN`), shared with the TUI. The GUI keeps that model and its row counts but no longer gives the divider row height: decide whether the GUI asks `split` for one more row of body per section or the core gains a frontend flag for a zero-height divider, and record the choice here. Either way `SideLayout::target_at` / `body_row` (which skip the divider and header as rows 0 and 1 of a history region) and the drawing must agree, a divider drag (`Drag::HistoryDivider` / `FileHistoryDivider`, `history_height_for`) still lands on the row under the pointer, and the row-resize pointer shows over the grab band only.

**Row padding.**
- The side list scroll bar overlays the rows' right end, as VS Code's does, so rows no longer reserve `BAR_W` for it: `ROW_PR` becomes a small inset from the sash (about 4 px), and a row's trailing content (a git letter, a count badge, the Tools state) stays readable under the hover-shown bar.
- The tree's indent per level drops from 12 px to VS Code's 8 px (`INDENT`); the chevron box and gap stay so names at depth 0 don't move.
- The notes that replace an empty list ("No history", Source Control's and Search's messages) lose their extra padding (`.py(px(4.))`, `.px(px(12.))`) and line up with the rows' text.
- The title row (`TITLE_H`, 16 px left padding) and section headers (8 px) line up their text with the rows' chevron column.

**One table.**
- Every side size — `ACTIVITY_W`, `TITLE_H`, `HEADER_H`, `ROW_H`, `INDENT`, `SASH_W`, `BAR_W`, `ROW_PR` and the paddings, gaps and text sizes now written as literals in `side*.rs` — becomes a named constant in one place (`style.rs`'s side block, or a `side.rs` block that `style.rs` points to), and the four files read them. Values that don't change keep their names.

  - Needs: the `gui` and `gui_native_chrome` tasks (`side.rs`, `style.rs`, `SideLayout`, `SideState`'s regions), `side_sections` (the core's section rows), `app/gui.rs` (the divider drags and pointer shapes), `scripts/gui-vnc` to see the result
  - Done when:
    - With File History and Git History open, neither section has a blank row above its header: a 1 px line sits on the header's top edge and dragging it resizes the section as before.
    - List rows' text and trailing marks reach to within a few pixels of the panel's right edge; the scroll bar draws over them when shown.
    - A nested tree row is indented 8 px per level; depth-0 names are where they were.
    - No padding, gap or size literal is left in `side*.rs` outside the one table (the `px(2.)` activity marker and similar one-offs included).
    - `#[gpui::test]`s in `gui_tests.rs` (`gui_side_padding_*`): pressing at the divider line's y starts a divider drag and pressing just below it hits the header; the first history row is directly under the header; a row's hit test still matches where it is painted with the tree scrolled by a fraction of a row. The TUI's side tests pass unchanged.
    - Hand check over `scripts/gui-vnc` (Explorer with both history sections, Search with results, Source Control, Tools, Review) and on macOS: nothing clipped or overlapping at the narrowest panel width (`SIDE_MIN_W`).
  - Deferred: shrinking an empty history section to its header (sizing, not padding); a user setting for the tree indent (VS Code's `workbench.tree.indent`); indent guides; the TUI's side panel.
