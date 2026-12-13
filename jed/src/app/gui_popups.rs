//! The editor's popups for jed-gui (gui-h1, h2, d): the hover, the completion list, the code
//! action list, the quick diff peek and the tab tooltip as content (`popup_rows`' rows, runs and
//! fields) with the anchor the frontend maps to pixels: a `ByteIdx` in a group, a diff row, a
//! peek's line, a tab index. The cells are the core's mapping of that model position, in the
//! group's editor area. The frontend sizes and places each pixel box itself (it tells
//! `fill_popups` how many rows it wraps each hover line into, so the hover scrolls by them);
//! presses on them go through `App::mouse_on` from the frontend's own elements. The lightbulb
//! stays two cells in the gutter, editor-local, which the frontend hit-tests at their pixels.

use ratatui::layout::Rect;

use super::App;
use super::gui::{GroupContent, GroupLayouts, PopupArea};
use super::mouse::ListSurface;
use crate::buffer::pos::ByteIdx;
use crate::layout::{CellRect, GroupId};
use crate::popup_place::{BulbSpot, bulb_rect, cell_of};
use crate::popup_rows::{self, HoverContent, ListContent, PeekContent};

/// The editor popups as content, each with the group and model position it anchors to.
#[derive(Debug, Clone, Default)]
pub struct EditorPopups {
    pub hover: Option<HoverPop>,
    /// The signature help: drawn like the hover (above its anchor), no scrolling.
    pub signature: Option<HoverPop>,
    pub completion: Option<ListPop>,
    pub code_actions: Option<ListPop>,
    /// The lightbulb: its group and its two cells over the gutter, local to the group's editor
    /// area (the rows `group_content` laid out).
    pub bulb: Option<(GroupId, CellRect)>,
    /// The gutter's quick diff peek.
    pub peek: Option<PeekPop>,
    /// The tab tooltip: the group and tab it belongs to, and its text.
    pub tab_tip: Option<TabTipPop>,
}

/// The hover: its group, the anchor byte in the group's active tab and the anchor's cell
/// (editor-local, the core's mapping of `at`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverPop {
    pub group: GroupId,
    pub at: ByteIdx,
    pub cell: (u16, u16),
    pub content: HoverContent,
}

/// A completion or code action list: its anchor byte (below it, flipped above when it doesn't
/// fit), the anchor's cell and the rows.
#[derive(Debug, Clone, PartialEq)]
pub struct ListPop {
    pub group: GroupId,
    pub at: ByteIdx,
    pub cell: (u16, u16),
    pub content: ListContent,
}

/// The gutter's quick diff peek: the group, the line it is about (its anchor) and the rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeekPop {
    pub group: GroupId,
    pub line: usize,
    pub cell: (u16, u16),
    pub content: PeekContent,
}

/// The tab tooltip: the tab (the frontend has its pixel bounds) and the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabTipPop {
    pub group: GroupId,
    pub index: usize,
    pub text: String,
}

impl App {
    /// Builds the editor popups from the groups the frontend laid out (`areas`; `layouts` has
    /// each group's hit data, whose grids the anchors are mapped in), fitting each popup to what
    /// it shows (scroll, selection) as drawing does. `hover_rows(group, text, heading)` is how
    /// many rows the frontend wraps a hover line into in that group's box.
    pub fn fill_popups(
        &mut self,
        areas: &[PopupArea],
        layouts: &GroupLayouts,
        hover_rows: &mut dyn FnMut(GroupId, &str, bool) -> usize,
    ) -> EditorPopups {
        let mut popups = EditorPopups::default();
        let bulb = self.bulb_line();
        let frac = self.list_frac(ListSurface::Completion);
        let wrapping = self.word_wrap() == crate::edit::WordWrap::On;
        for g in areas {
            let Some(hit) = layouts.get(g.group) else {
                continue;
            };
            if g.content == GroupContent::Diff {
                // A review diff: only the hover (its anchor's row, in the right side's text column).
                let (Some(h), Some(buf)) = (
                    hit.diff.as_ref(),
                    self.hover.popup.as_ref().and_then(|p| self.buffers.get(p.buffer)),
                ) else {
                    continue;
                };
                let tab_width = self.settings.for_buffer(buf).tab_width;
                let Some(d) = self.groups.get(g.group).and_then(|grp| grp.active_diff()) else {
                    continue;
                };
                let Some(p) = self.hover.popup.as_mut().filter(|p| p.group == g.group) else {
                    continue;
                };
                if let Some(cell) = crate::popup_place::diff_cell_of(&buf.rope, d, h, p.anchor, tab_width) {
                    popups.hover = Some(HoverPop {
                        group: g.group,
                        at: p.anchor,
                        cell,
                        content: popup_rows::hover_content(p, |text, heading| hover_rows(g.group, text, heading)),
                    });
                }
                continue;
            }
            if g.content != GroupContent::Text {
                continue;
            }
            // The text area in editor-local cells (the anchor mapping the frontend turns into
            // pixels, and the lightbulb's gutter cells).
            let editor = Rect::new(
                0,
                0,
                (hit.grid.gutter_cols + hit.grid.text_cols) as u16,
                hit.grid.rows as u16,
            );
            let text = Rect::new(
                hit.grid.gutter_cols as u16,
                0,
                hit.grid.text_cols as u16,
                hit.grid.rows as u16,
            );
            let Some(tab) = self.groups.get_mut(g.group).and_then(|grp| grp.active_tab_mut()) else {
                continue;
            };
            let Some(buf) = self.buffers.get(tab.buffer) else {
                continue;
            };
            let tab_width = self.settings.for_buffer(buf).tab_width;
            if let Some(p) = self
                .hover
                .popup
                .as_mut()
                .filter(|p| p.group == g.group && p.buffer == tab.buffer)
                && let Some(cell) = cell_of(&buf.rope, &mut tab.view, text, p.anchor, tab_width)
            {
                popups.hover = Some(HoverPop {
                    group: g.group,
                    at: p.anchor,
                    cell,
                    content: popup_rows::hover_content(p, |text, heading| hover_rows(g.group, text, heading)),
                });
            }
            if let Some(p) = self
                .signature
                .popup
                .as_ref()
                .filter(|p| p.group == g.group && p.buffer == tab.buffer)
                && let Some(cell) = cell_of(&buf.rope, &mut tab.view, text, p.anchor, tab_width)
            {
                popups.signature = Some(HoverPop {
                    group: g.group,
                    at: p.anchor,
                    cell,
                    content: popup_rows::signature_content(&p.help, |text, heading| hover_rows(g.group, text, heading)),
                });
            }
            if let Some(p) = self
                .completion
                .popup
                .as_mut()
                .filter(|p| p.anchor.group == g.group && p.anchor.buffer == tab.buffer)
            {
                let head = tab.view.selections.primary().head;
                if let Some(cell) = cell_of(&buf.rope, &mut tab.view, text, p.anchor.start, tab_width)
                    && let Some(content) =
                        popup_rows::completion_content(p, &mut self.completion.filter, &buf.rope, head, frac)
                {
                    popups.completion = Some(ListPop {
                        group: g.group,
                        at: p.anchor.start,
                        cell,
                        content,
                    });
                }
            }
            if let Some(p) = self
                .code_actions
                .popup
                .as_mut()
                .filter(|p| p.group == g.group && p.buffer == tab.buffer)
                && let Some(cell) = cell_of(&buf.rope, &mut tab.view, text, p.anchor, tab_width)
                && let Some(content) = popup_rows::code_actions_content(p)
            {
                popups.code_actions = Some(ListPop {
                    group: g.group,
                    at: p.anchor,
                    cell,
                    content,
                });
            }
            if let Some(p) = self
                .quick_diff
                .peek
                .as_ref()
                .filter(|p| p.group == g.group && p.buffer == tab.buffer)
            {
                use crate::buffer::pos;
                let last = p.lines.end.saturating_sub(1).min(pos::line_count(&buf.rope) - 1);
                if let Some(cell) = cell_of(
                    &buf.rope,
                    &mut tab.view,
                    text,
                    pos::line_start(&buf.rope, last),
                    tab_width,
                ) {
                    popups.peek = Some(PeekPop {
                        group: g.group,
                        line: last,
                        cell,
                        content: popup_rows::peek_content(p, &buf.rope),
                    });
                }
            }
            if let Some((bg, line)) = bulb
                && bg == g.group
                && let Some(at) = bulb_rect(
                    &mut tab.view,
                    &buf.rope,
                    buf.revision(),
                    tab_width,
                    BulbSpot {
                        editor,
                        text,
                        wrapping,
                        line,
                    },
                )
            {
                popups.bulb = Some((g.group, at.into()));
            }
        }
        if let Some(shown) = &self.tab_tip.shown {
            popups.tab_tip = Some(TabTipPop {
                group: shown.group,
                index: shown.index,
                text: shown.text.clone(),
            });
        }
        popups
    }

    /// The lightbulb's group when editor-local cell (`x`, `y`) of `group` is on it: the cell
    /// frame tests' stand-in for the frontend's pixel test.
    #[cfg(test)]
    pub fn bulb_at(&self, popups: &EditorPopups, group: GroupId, x: u16, y: u16) -> Option<GroupId> {
        popups
            .bulb
            .filter(|(g, r)| *g == group && r.contains(crate::layout::CellPos { x, y }))
            .map(|(g, _)| g)
    }

    /// A hover of `rows` plain rows at the active tab's cursor, for frontend tests (jed-gui's):
    /// what a server's answer would show, without one.
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn demo_hover(&mut self, rows: usize) {
        let lines: Vec<String> = (0..rows).map(|i| format!("hover row {i}")).collect();
        self.demo_hover_text(&lines);
    }

    /// A hover of these plain lines at the active tab's cursor, for frontend tests (jed-gui's):
    /// a long line is a paragraph the frontend wraps.
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn demo_hover_text(&mut self, text: &[String]) {
        use crate::hover::{Kind, Line, Popup};
        let group = self.groups.active;
        // A text tab's cursor, or the start of a review diff's file.
        let (buffer, anchor) = match self.groups.get(group).and_then(|g| g.active_tab()) {
            Some(tab) => (tab.buffer, tab.view.selections.primary().head),
            None => {
                let Some(b) = self
                    .groups
                    .get(group)
                    .and_then(|g| g.active_diff())
                    .and_then(|d| self.buffer_of(&d.path))
                else {
                    return;
                };
                (b, ByteIdx(0))
            }
        };
        let Some(revision) = self.buffers.get(buffer).map(|b| b.revision()) else {
            return;
        };
        let scroll = self.scroll_of(group, buffer).unwrap_or_default();
        self.hover.popup = Some(Popup {
            group,
            buffer,
            revision,
            scroll,
            anchor,
            range: (anchor, anchor),
            lines: text
                .iter()
                .map(|t| Line {
                    text: t.clone(),
                    kind: Kind::Text,
                    code: Vec::new(),
                })
                .collect(),
            fixes_at: 0,
            diagnostics: None,
            link_row: None,
            mouse: false,
            top: 0,
            rows: 0,
            shown: 0,
        });
        self.needs_redraw = true;
    }

    /// A spelling mark on the word under the active tab's cursor (so the lightbulb is drawn and
    /// Cmd+. lists its fixes) and a hover over it with the "Quick Fix…" link row, for frontend
    /// tests (jed-gui's): what a server's answer would give, without one.
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn demo_quick_fixes(&mut self) {
        use crate::spellcheck::Misspelling;
        let Some(tab) = self.groups.get(self.groups.active).and_then(|g| g.active_tab()) else {
            return;
        };
        let (buffer, head) = (tab.buffer, tab.view.selections.primary().head);
        let Some(buf) = self.buffers.get(buffer) else {
            return;
        };
        let Some((start, end)) = crate::buffer::pos::word_at(&buf.rope, head) else {
            return;
        };
        let word = buf.rope.slice(start.0..end.0).to_string();
        self.spell_apply(
            buffer,
            &[],
            true,
            vec![Misspelling {
                range: start..end,
                word,
            }],
        );
        self.demo_hover(0);
        if let Some(p) = &mut self.hover.popup {
            p.lines
                .push(crate::hover::Line::link(crate::code_action::QUICK_FIX_ROW));
            let (group, buffer, revision, range) = (p.group, p.buffer, p.revision, p.range);
            let action = |title: &str| crate::code_action::Action {
                title: title.into(),
                kind: None,
                preferred: false,
                disabled: None,
                edit: None,
                command: None,
                literal: true,
                raw: serde_json::Value::Null,
                spell: None,
            };
            self.code_actions.hover = Some(crate::code_action::HoverFixes {
                group,
                buffer,
                revision,
                range,
                source: crate::code_action::Source {
                    server: crate::lsp::ServerId::SPELL,
                    encoding: Default::default(),
                    resolve: false,
                },
                actions: vec![action("Make it right")],
            });
        }
        self.needs_redraw = true;
    }
}
