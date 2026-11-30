//! The Code Review panel, in the side panel below its title: the merge request's summary (`!42
//! title` with `‹1/3›` when the branch has several, `head → base`, files and viewed counts and
//! state), then `▾ FILES` and one row per changed file: the viewed `✓`, git's status letter (in
//! `review.*` colours), the path and `+added -deleted` at the right. Under them, sized by
//! `side_sections::split`, the CONVERSATIONS and PENDING sections (a divider row, a collapsing
//! header; PENDING's submit buttons). Without a merge request, the
//! reason in words (`Empty::text`); a failed lookup's error in `review.error` on top of what was
//! shown before. Only the rows on screen are drawn.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use unicode_width::UnicodeWidthStr;

use super::scrollbar;
use crate::app::{App, Focus};
use crate::command::Command;
use crate::layout::{ReviewHit, ScrollBarHit, ScrollTarget, SidePanel};
use crate::review::{Content, Pane};
use crate::review_rows::{
    DraftState, conv_row, counts_line, draft_status, files_header_selected, review_drafts, review_split, title_line,
    truncate, verdict_lines, wrap,
};

/// Draws the panel in `area` (the side panel below its title, without its border), the file
/// list's scroll bar in its last column. Sets the list's height and keeps its selection on its file.
pub fn render(f: &mut Frame, area: Rect, app: &mut App) -> (Option<ReviewHit>, Option<ScrollBarHit>) {
    if area.width < 8 || area.height < 1 {
        return (None, None);
    }
    let look = scrollbar::look(app, ScrollTarget::Side(SidePanel::Review));
    let forge_name = app.review.review().map(|r| r.kind.display_name());
    let pending_on = app.pending_review_id().and(forge_name);
    let drafts_on_forge = app.settings.review_drafts_on_forge;
    let theme = &app.theme;
    let base = theme.get("sideBar");
    // Foreground only, for text over a highlighted row (the row's background stays).
    let dim_fg = theme.get("sideBar.dim");
    let error_fg = theme.get("review.error");
    let dim = base.patch(dim_fg);
    let header = base.patch(theme.get("sideBar.header"));
    let error = base.patch(theme.get("review.error"));
    let focused = app.ui.focus == Focus::SidePanel && app.prompt.is_none() && app.palette.is_none();
    let inactive = base.patch(theme.get("list.inactive"));
    let selected_style = if focused { theme.get("list.active") } else { inactive };
    let out = f.buffer_mut();
    let width = area.width as usize;
    let mut y = area.y;
    let end = area.y + area.height;
    let state = &mut app.review;
    // Lines of text, wrapped, until the area's end.
    let text = |out: &mut ratatui::buffer::Buffer, y: &mut u16, limit: u16, s: &str, style| {
        for line in wrap(s, width.saturating_sub(2)) {
            if *y >= limit {
                return;
            }
            out.set_stringn(area.x + 1, *y, &line, width - 1, style);
            *y += 1;
        }
    };
    if let Some(e) = &state.error {
        text(out, &mut y, end, e, error);
    }
    let mut hit = ReviewHit {
        list: Rect::default(),
        rows: Vec::new(),
        summary: Rect::default(),
        ..ReviewHit::default()
    };
    let Content::Loaded(review) = &state.content else {
        let message = match &state.content {
            Content::Empty(e) => e.text(),
            _ if state.loading => "Looking for a merge request…".into(),
            _ if state.error.is_some() => String::new(),
            _ => "No merge request looked up yet.".into(),
        };
        text(out, &mut y, end, &message, dim);
        return (Some(hit), None);
    };

    // The summary.
    let (title, mark) = title_line(review);
    hit.summary = Rect { y, height: 1, ..area };
    let shown = truncate(&title, width - 2);
    if !mark.is_empty() && shown.ends_with(&mark) {
        let w = mark.chars().count() as u16;
        hit.switcher = Rect::new(area.x + 1 + (shown.chars().count() as u16 - w), y, w, 1);
    }
    text(out, &mut y, end, &shown, header);
    if state.view.summary {
        out.set_style(hit.summary, base.patch(selected_style));
    }
    let branches = format!("{} → {}", review.mr.head.name, review.mr.base.name);
    text(out, &mut y, end, &truncate(&branches, width - 2), dim);
    let viewed = state.viewed_count();
    let review = state.review().expect("loaded above");
    let counts = counts_line(review, viewed);
    text(out, &mut y, end, &truncate(&counts, width - 2), dim);
    for (line, key) in verdict_lines(review) {
        let style = base.patch(theme.get(key));
        text(out, &mut y, end, &truncate(&line, width - 2), style);
    }
    // Submit Review needs local HEAD to be the merge request's head.
    if let Some(banner) = review.head_banner(app.git.status.as_ref().and_then(|s| s.head_id.as_deref())) {
        text(out, &mut y, end, banner, error);
    }
    // FILES, then CONVERSATIONS and PENDING (each a divider, a header and a body) share the rest.
    if y >= end {
        return (Some(hit), None);
    }
    let region = Rect {
        y,
        height: end - y,
        ..area
    };
    let (files_h, conv_h, pending_h) = review_split(state, usize::from(region.height));
    let drafts = review_drafts(&state.content, &state.drafts);
    let (files_h, conv_h, pending_h) = (files_h as u16, conv_h as u16, pending_h as u16);
    let files_collapsed = state.view.files_collapsed;
    hit.body = region;
    let Content::Loaded(review) = &state.content else {
        unreachable!()
    };
    let files_end = y + files_h;
    hit.files_header = Rect { y, height: 1, ..area };
    let header_selected = files_header_selected(state);
    let files_label = format!(" {} FILES", if files_collapsed { '▸' } else { '▾' });
    let files_head = if header_selected {
        base.patch(selected_style)
    } else {
        header
    };
    out.set_style(hit.files_header, files_head);
    out.set_stringn(area.x, y, &files_label, width, files_head);
    y += 1;
    if let Some(e) = &review.files_error {
        text(out, &mut y, files_end, e, error);
    }
    let mut bar = None;
    if y < files_end && !files_collapsed {
        let mut list = Rect {
            y,
            height: files_end - y,
            ..area
        };
        let track = scrollbar::take_column(&mut list);
        let files = &review.files;
        state.view.fit(files, list.height as usize);
        let top = state.view.scroll(files.len());
        let selected = state.view.selected_row(files);
        let scroll = state.view.scrollable(files.len());
        bar = track.map(|track| {
            let scroll = crate::scrollbar::Scrollable::scroll(&scroll);
            scrollbar::render(out, track, scroll, look, base, theme)
        });
        hit.list = list;
        let files_style = if state.view.conv.focused || state.view.files_header {
            inactive
        } else {
            selected_style
        };
        for (i, file) in files.iter().enumerate().skip(top).take(list.height as usize) {
            let row_y = list.y + (i - top) as u16;
            let style = if selected == Some(i) {
                let s = base.patch(files_style);
                out.set_style(
                    Rect {
                        y: row_y,
                        height: 1,
                        ..list
                    },
                    s,
                );
                s
            } else {
                base
            };
            let is_viewed = state.viewed.as_ref().is_some_and(|v| {
                let key = crate::review::Viewed::key(&review.repo, review.mr.number, &file.path);
                v.is_viewed(&key, &file.hash)
            });
            if is_viewed {
                out.set_stringn(list.x + 1, row_y, "✓", 1, style.patch(theme.get("review.viewed")));
            }
            let key = crate::review_rows::status_key(file.status);
            out.set_stringn(
                list.x + 3,
                row_y,
                file.status.encode_utf8(&mut [0; 4]),
                1,
                style.patch(theme.get(key)),
            );
            // The counts at the right edge.
            let mut right = list.x + list.width;
            let mut put = |s: String, key: &str, right: &mut u16| {
                let w = s.width() as u16;
                if *right >= list.x + 5 + w {
                    *right -= w;
                    out.set_stringn(*right, row_y, &s, w as usize, style.patch(theme.get(key)));
                    *right = right.saturating_sub(1);
                }
            };
            if file.deletions > 0 {
                put(format!("-{}", file.deletions), "review.deleted", &mut right);
            }
            if file.additions > 0 {
                put(format!("+{}", file.additions), "review.added", &mut right);
            }
            let room = right.saturating_sub(list.x + 5) as usize;
            out.set_stringn(list.x + 5, row_y, truncate(&file.path, room), room, style);
            hit.rows.push(file.path.clone());
        }
    }

    // CONVERSATIONS: a divider row (a border, left blank), the header, two-line rows.
    state.view.conv.fit(0);
    if conv_h > 0 {
        let divider_y = files_end;
        hit.dividers.push((
            Rect {
                y: divider_y,
                height: 1,
                ..area
            },
            Pane::Conversations,
        ));
        hit.conv_header = Rect {
            y: divider_y + 1,
            height: 1,
            ..area
        };
        let len = review.conv_len();
        let conv = &mut state.view.conv;
        let label = format!(" {} CONVERSATIONS ({len})", if conv.collapsed { '▸' } else { '▾' });
        out.set_stringn(area.x, divider_y + 1, &label, width, header);
        let mut by = divider_y + 2;
        let body_end = divider_y + conv_h;
        if by < body_end
            && let Some(e) = &review.comments_error
        {
            out.set_stringn(area.x + 1, by, truncate(e, width - 2), width - 1, error);
            by += 1;
        }
        let rows = (body_end.saturating_sub(by) / 2) as usize;
        conv.fit(rows);
        let top = conv.top(len);
        let selected = conv.selected(len);
        hit.conv_list = Rect {
            y: by,
            height: rows as u16 * 2,
            ..area
        };
        hit.conv_top = top;
        hit.conv_len = len;
        for i in top..(top + rows).min(len) {
            let y1 = by + ((i - top) * 2) as u16;
            let mut row_style = base;
            if selected == Some(i) {
                row_style = base.patch(if conv.focused { selected_style } else { inactive });
                out.set_style(
                    Rect {
                        y: y1,
                        height: 2,
                        ..area
                    },
                    row_style,
                );
            }
            let row = conv_row(review, i);
            let (glyph, glyph_key, label, tag, faded) = (row.glyph, row.glyph_key, row.label, row.tag, row.faded);
            let fade = if faded { dim_fg } else { Style::new() };
            out.set_stringn(area.x + 1, y1, glyph, 1, row_style.patch(theme.get(glyph_key)));
            let tag_w = if tag.is_empty() { 0 } else { tag.width() + 1 };
            let room = width.saturating_sub(4 + tag_w);
            out.set_stringn(area.x + 3, y1, truncate(&label, room), room, row_style.patch(fade));
            if !tag.is_empty() {
                let x = area.x + (width - tag.width() - 1) as u16;
                out.set_stringn(x, y1, &tag, tag.width(), row_style.patch(dim_fg));
            }
            let text_room = width.saturating_sub(4);
            out.set_stringn(
                area.x + 3,
                y1 + 1,
                truncate(&row.first, text_room),
                text_room,
                row_style.patch(dim_fg),
            );
        }
    }
    // PENDING: a divider row, the header, the submit buttons, one-line rows.
    if pending_h > 0 {
        let divider_y = files_end + conv_h;
        hit.dividers.push((
            Rect {
                y: divider_y,
                height: 1,
                ..area
            },
            Pane::Pending,
        ));
        let len = drafts.len();
        let p = &mut state.view.pending;
        hit.pending_header = Rect {
            y: divider_y + 1,
            height: 1,
            ..area
        };
        let arrow = if p.collapsed { '▸' } else { '▾' };
        let label = match pending_on {
            Some(name) => format!(" {arrow} PENDING ({len}, on {name})"),
            None => format!(" {arrow} PENDING ({len})"),
        };
        out.set_stringn(area.x, divider_y + 1, &label, width, header);
        let body_end = divider_y + pending_h;
        let mut by = divider_y + 2;
        // The buttons flow onto as many rows as they need (each row taken from the list's).
        if by < body_end && !p.collapsed {
            let buttons = [
                (" Submit ", Command::ReviewSubmitComment, "review.composer.button"),
                (" Approve ", Command::ReviewSubmitApprove, "review.thread.button"),
                (
                    " Request Changes ",
                    Command::ReviewSubmitRequestChanges,
                    "review.thread.button",
                ),
            ];
            let right = area.x + area.width - 1;
            let mut x = area.x + 1;
            for (label, command, key) in buttons {
                let w = label.width() as u16;
                if x + w > right && x > area.x + 1 {
                    by += 1;
                    x = area.x + 1;
                }
                if by >= body_end || x + w > right {
                    break;
                }
                out.set_stringn(x, by, label, w as usize, theme.get(key));
                hit.pending_buttons.push((Rect::new(x, by, w, 1), command));
                x += w + 1;
            }
            by = (by + 1).min(body_end);
        }
        let rows = body_end.saturating_sub(by) as usize;
        p.fit(rows);
        let top = p.top(len);
        let selected = p.selected(len);
        hit.pending_list = Rect {
            y: by,
            height: rows as u16,
            ..area
        };
        hit.pending_top = top;
        hit.pending_len = len;
        for (k, row) in drafts.iter().enumerate().skip(top).take(rows) {
            let ry = by + (k - top) as u16;
            let mut row_style = base;
            if selected == Some(k) {
                row_style = base.patch(if p.focused { selected_style } else { inactive });
                out.set_style(
                    Rect {
                        y: ry,
                        height: 1,
                        ..area
                    },
                    row_style,
                );
            }
            out.set_stringn(area.x + 1, ry, "●", 1, row_style.patch(theme.get("review.unresolved")));
            let place = row.draft.place();
            let room = width.saturating_sub(4);
            let place = truncate(&place, room);
            out.set_stringn(area.x + 3, ry, &place, room, row_style);
            let used = place.width() + 2;
            if used < room {
                let failed = state.drafts.errors.get(&row.draft.id);
                let local_why = state.drafts.local_why.get(&row.draft.id);
                let (text, kind) = draft_status(row, failed, forge_name, drafts_on_forge, local_why);
                let style = match kind {
                    DraftState::Failed => row_style.patch(error_fg),
                    DraftState::Held => row_style.patch(theme.get("review.pending.held")),
                    DraftState::Normal => row_style.patch(dim_fg),
                };
                out.set_stringn(
                    area.x + 3 + used as u16,
                    ry,
                    truncate(&text, room - used),
                    room - used,
                    style,
                );
            }
        }
    }
    (Some(hit), bar)
}
