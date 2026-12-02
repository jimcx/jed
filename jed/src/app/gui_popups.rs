//! The editor's popups for jed-gui (gui-h1, h2): the hover, the completion list, the code action list, the quick diff peek, the tab tooltip
//! and the lightbulb as neutral views in window cells (`popup_rows`, placed with `popup_place`
//! from a group's editor area), and the pointer on them as `MouseTarget`s (`popup_target`, which
//! `workspace_target` asks first). The TUI's `ui::hover` / `completion` / `code_action` build the
//! same views while drawing.

use ratatui::layout::{Position, Rect};

use super::App;
use super::gui::{GroupContent, GroupLayouts, WorkspaceFrame};
use crate::layout::GroupId;
use crate::mouse_target::{MouseTarget, PeekPart};
use crate::popup_place::{BulbSpot, bulb_rect, cell_of, tip_rect};
use crate::popup_rows::{self, HoverView, ListView, PeekView};
use unicode_width::UnicodeWidthStr;

/// The editor popups drawn over a workspace, in window cells (`App::fill_popups`).
#[derive(Debug, Clone, Default)]
pub struct EditorPopups {
    pub hover: Option<HoverView>,
    pub completion: Option<ListView>,
    pub code_actions: Option<ListView>,
    /// The lightbulb: its group and the two cells over the gutter.
    pub bulb: Option<(GroupId, Rect)>,
    /// The gutter's quick diff peek.
    pub peek: Option<PeekView>,
    /// The tab tooltip: its one row and its text.
    pub tab_tip: Option<(Rect, String)>,
}

/// The list row at window row `y` of a list whose first shown item is `top`.
fn list_row(view: &ListView, y: u16) -> Option<usize> {
    (y >= view.inner.y && y < view.inner.y + view.inner.height).then(|| view.top + (y - view.inner.y) as usize)
}

impl App {
    /// Builds the popups of `frame` into `frame.popups`, from the hit data the frontend laid out
    /// (`layouts`), fitting each popup to what it shows (scroll, selection) as drawing does.
    pub fn fill_popups(&mut self, frame: &mut WorkspaceFrame, layouts: &GroupLayouts) {
        let mut popups = EditorPopups::default();
        self.code_actions.bulb_hit = None;
        let bulb = self.bulb_line();
        let wrapping = self.word_wrap() == crate::edit::WordWrap::On;
        for g in &frame.groups {
            let editor = Rect::from(g.editor);
            if g.content == GroupContent::Diff {
                // A review diff: only the hover (its anchor's row, in the right side's text column).
                let (Some(h), Some(buf)) = (
                    layouts.get(g.id).and_then(|h| h.diff.as_ref()),
                    self.hover.popup.as_ref().and_then(|p| self.buffers.get(p.buffer)),
                ) else {
                    continue;
                };
                let tab_width = self.settings.for_buffer(buf).tab_width;
                let Some(d) = self.groups.get(g.id).and_then(|grp| grp.active_diff()) else {
                    continue;
                };
                let Some(p) = self.hover.popup.as_mut().filter(|p| p.group == g.id) else {
                    continue;
                };
                if let Some((x, y)) = crate::popup_place::diff_cell_of(&buf.rope, d, h, p.anchor, tab_width) {
                    popups.hover = popup_rows::hover_view(p, (editor.x + x, editor.y + y), editor);
                }
                continue;
            }
            if g.content != GroupContent::Text {
                continue;
            }
            let Some(hit) = layouts.get(g.id) else {
                continue;
            };
            let text = Rect::new(
                editor.x + hit.grid.gutter_cols as u16,
                editor.y,
                hit.grid.text_cols as u16,
                hit.grid.rows as u16,
            );
            let Some(tab) = self.groups.get_mut(g.id).and_then(|grp| grp.active_tab_mut()) else {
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
                .filter(|p| p.group == g.id && p.buffer == tab.buffer)
                && let Some(anchor) = cell_of(&buf.rope, &mut tab.view, text, p.anchor, tab_width)
            {
                popups.hover = popup_rows::hover_view(p, anchor, editor);
            }
            if let Some(p) = self
                .completion
                .popup
                .as_mut()
                .filter(|p| p.anchor.group == g.id && p.anchor.buffer == tab.buffer)
            {
                let head = tab.view.selections.primary().head;
                if let Some(anchor) = cell_of(&buf.rope, &mut tab.view, text, p.anchor.start, tab_width) {
                    popups.completion =
                        popup_rows::completion_view(p, &mut self.completion.filter, &buf.rope, head, anchor, editor);
                }
            }
            if let Some(p) = self
                .code_actions
                .popup
                .as_mut()
                .filter(|p| p.group == g.id && p.buffer == tab.buffer)
                && let Some(anchor) = cell_of(&buf.rope, &mut tab.view, text, p.anchor, tab_width)
            {
                popups.code_actions = popup_rows::code_actions_view(p, anchor, editor);
            }
            if let Some(p) = self
                .quick_diff
                .peek
                .as_ref()
                .filter(|p| p.group == g.id && p.buffer == tab.buffer)
            {
                popups.peek = popup_rows::peek_view(p, &buf.rope, &mut tab.view, (text, editor), tab_width);
            }
            if let Some((bg, line)) = bulb
                && bg == g.id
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
                popups.bulb = Some((g.id, at));
                self.code_actions.bulb_hit = Some((g.id, at));
            }
        }
        if let Some(shown) = &self.tab_tip.shown
            && let Some(g) = frame.group(shown.group)
            && let Some(tab) = g.tab_bar.hit.tabs.iter().find(|t| t.index == shown.index)
        {
            let screen = Rect::new(0, 0, frame.size.0, frame.size.1);
            let bottom = self.touch() && self.settings.tabs_at_bottom;
            popups.tab_tip = tip_rect(screen, Rect::from(g.bar), tab.x0, shown.text.width(), bottom)
                .map(|r| (r, shown.text.clone()));
        }
        frame.popups = popups;
    }

    /// The popup under window cell (`x`, `y`) of `frame`, if any (they cover what's below).
    pub(super) fn popup_target(&self, frame: &WorkspaceFrame, x: u16, y: u16) -> Option<MouseTarget> {
        let at = Position { x, y };
        let p = &frame.popups;
        if let Some(v) = p.code_actions.as_ref().filter(|v| v.rect.contains(at)) {
            return Some(MouseTarget::CodeActions {
                row: list_row(v, y).filter(|_| v.inner.contains(at)),
            });
        }
        if let Some(v) = p.completion.as_ref().filter(|v| v.rect.contains(at)) {
            return Some(MouseTarget::Completion {
                row: list_row(v, y).filter(|_| v.inner.contains(at)),
            });
        }
        if let Some(v) = p.peek.as_ref().filter(|v| v.rect.contains(at)) {
            return Some(MouseTarget::QuickDiff(if v.stage.contains(at) {
                PeekPart::Stage
            } else if v.close.contains(at) {
                PeekPart::Close
            } else {
                PeekPart::Body
            }));
        }
        if let Some(v) = p.hover.as_ref().filter(|v| v.rect.contains(at)) {
            let link = v.link.is_some_and(|r| v.inner.y + r as u16 == y);
            return Some(MouseTarget::Hover { link });
        }
        None
    }

    /// Where the lightbulb's group has it in `frame`, as `Special::Bulb`'s hit test.
    pub(super) fn bulb_at(&self, frame: &WorkspaceFrame, x: u16, y: u16) -> Option<GroupId> {
        frame
            .popups
            .bulb
            .filter(|(_, r)| r.contains(Position { x, y }))
            .map(|(g, _)| g)
    }

    /// A hover of `rows` plain rows at the active tab's cursor, for frontend tests (jed-gui's):
    /// what a server's answer would show, without one.
    #[cfg(any(test, feature = "testing"))]
    #[doc(hidden)]
    pub fn demo_hover(&mut self, rows: usize) {
        use crate::buffer::pos::ByteIdx;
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
            lines: (0..rows)
                .map(|i| Line {
                    text: format!("hover row {i}"),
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
