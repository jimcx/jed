//! The Source Control view, in the side panel below its title: the branch (`Status::label`),
//! then VS Code's sections — "Merge Changes" (conflicted files, only while there are any),
//! "Staged Changes" and "Changes" (both only with files) — each a header row (`▾` / `▸`, title,
//! the count in a badge at the right) and its files: the name in its change's `gitDecoration.*`
//! colour (struck through when deleted), the folder dimmed, the change's letter at the right
//! edge. The hovered and the selected rows (the picked files too) show their button left of the
//! letter / badge: `+` stage, `−` unstage (a header's: the whole section). No repository, still
//! reading, or nothing changed: a line of text instead. Only the rows on screen are drawn.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use unicode_width::UnicodeWidthStr;

use super::scrollbar;
use crate::app::{App, Focus};
use crate::layout::{HistoryHit, ScmHit, ScrollBarHit, ScrollTarget, SidePanel};
use crate::scm_rows::{NO_CHANGES, NO_REPO, READING, ScmRowKind, scm_rows};
use crate::scrollbar::Scrollable;
use crate::side_sections::split;

/// The commit history pane under the list: its hits and scroll bar.
pub type HistoryPane = (Option<HistoryHit>, Option<ScrollBarHit>);

/// Draws the view in `area` (the side panel below its title, without its border): the changes
/// with their scroll bar, and under them the branch's commit history pane (`ui::side`'s
/// history rows) when there is a repository and room.
pub fn render(f: &mut Frame, area: Rect, app: &mut App) -> (Option<ScmHit>, Option<ScrollBarHit>, Option<HistoryPane>) {
    if area.width < 8 || area.height < 2 {
        return (None, None, None);
    }
    if app.git.status.is_none() {
        let (hit, bar) = render_list(f, area, app);
        return (hit, bar, None);
    }
    // The branch line stays above the split; the rest divides between the list and the pane.
    let (list_h, heights) = split(area.height - 1, &app.scm_sections());
    let top = Rect {
        height: list_h + 1,
        ..area
    };
    let (hit, bar) = render_list(f, top, app);
    let pane = (heights[0] > 0).then(|| {
        let section = Rect {
            y: area.y + top.height,
            height: heights[0],
            ..area
        };
        super::side::render_history(f, section, app, true)
    });
    (hit, bar, pane)
}

fn render_list(f: &mut Frame, area: Rect, app: &mut App) -> (Option<ScmHit>, Option<ScrollBarHit>) {
    if area.width < 8 || area.height < 2 {
        return (None, None);
    }
    let look = scrollbar::look(app, ScrollTarget::Side(SidePanel::SourceControl));
    let theme = &app.theme;
    let base = theme.get("sideBar");
    let dim = base.patch(theme.get("sideBar.dim"));
    let header = base.patch(theme.get("sideBar.header"));
    let out = f.buffer_mut();
    let width = area.width as usize;

    let Some(status) = app.git.status.as_ref() else {
        let text = if app.git.running() { READING } else { NO_REPO };
        wrap(out, area, text, dim);
        return (None, None);
    };
    out.set_stringn(area.x, area.y, format!(" ⎇ {}", status.label()), width, header);
    let list = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };
    if status.entries.is_empty() {
        wrap(out, list, NO_CHANGES, dim);
        let hit = ScmHit {
            list,
            ..ScmHit::default()
        };
        return (Some(hit), None);
    }
    let mut list = list;
    let bar = scrollbar::take_column(&mut list);

    let focused = app.ui.focus == Focus::SidePanel && app.prompt.is_none() && app.palette.is_none();
    let selected_style = if focused {
        theme.get("list.active")
    } else {
        base.patch(theme.get("list.inactive"))
    };
    let view = &mut app.scm;
    let rows = view.rows(status);
    view.fit(&rows, list.height as usize);
    let top = view.scroll(&rows);
    let selected = view.selected_row(&rows);
    let scroll = view.scrollable(&rows).scroll();
    let bar = bar.map(|track| scrollbar::render(out, track, scroll, look, base, theme));
    let view = &app.scm;
    let mut hit = ScmHit {
        list,
        ..ScmHit::default()
    };
    for row in scm_rows(view, &rows, selected, top, list.height as usize) {
        let y = list.y + (row.index - top) as u16;
        // The picked files are drawn as selected, with their buttons (which act on all of them).
        let style = if row.selected { base.patch(selected_style) } else { base };
        if row.selected {
            out.set_style(Rect { y, height: 1, ..list }, style);
        }
        let action = style.patch(theme.get("scm.action"));
        // The right edge: a header's count badge, a file's letter; the button left of it.
        let (right, label) = match &row.kind {
            ScmRowKind::Header {
                title,
                count,
                collapsed,
            } => {
                let badge = format!(" {count} ");
                let bx = list.x + list.width.saturating_sub(badge.width() as u16 + 1);
                out.set_stringn(bx, y, &badge, badge.width(), style.patch(theme.get("scm.count")));
                let marker = if *collapsed { "▸" } else { "▾" };
                let text = format!(" {marker} {title}");
                (bx, (text, style.patch(theme.get("sideBar.header")), None))
            }
            ScmRowKind::File {
                name,
                dir,
                letter,
                theme_key,
                deleted,
            } => {
                let colour = style.patch(theme.get(theme_key));
                let lx = list.x + list.width.saturating_sub(2);
                out.set_stringn(lx, y, letter.to_string(), 1, colour);
                let name_style = if *deleted {
                    colour.patch(theme.get("scm.deleted"))
                } else {
                    colour
                };
                (lx, (format!("    {name}"), name_style, Some(dir.clone())))
            }
        };
        let mut room = right.saturating_sub(list.x + 1) as usize;
        if let Some(unstage) = row.button
            && right >= list.x + 3
        {
            let r = Rect {
                x: right - 2,
                y,
                width: 1,
                height: 1,
            };
            out.set_stringn(r.x, y, if unstage { "−" } else { "+" }, 1, action);
            hit.buttons.push((r, row.key.clone(), unstage));
            room = room.saturating_sub(2);
            if row.discard && right >= list.x + 5 {
                let r = Rect { x: right - 4, ..r };
                out.set_stringn(r.x, y, "↶", 1, action);
                hit.discards.push((r, row.key.clone()));
                room = room.saturating_sub(2);
            }
        }
        let (text, text_style, dir) = label;
        let (end, _) = out.set_stringn(list.x, y, &text, room, text_style);
        if let Some(dir) = dir.filter(|d| !d.is_empty()) {
            let used = (end - list.x) as usize;
            if used + 2 < room {
                let dir_style = style.patch(theme.get("sideBar.dim"));
                out.set_stringn(end + 1, y, &dir, room - used - 1, dir_style);
            }
        }
        hit.rows.push(row.key);
    }
    (Some(hit), bar)
}

/// `text` word-wrapped from the second column of `area`'s rows.
fn wrap(out: &mut Buffer, area: Rect, text: &str, style: Style) {
    let width = area.width.saturating_sub(2) as usize;
    let mut line = String::new();
    let mut y = area.y;
    let bottom = area.y + area.height;
    for word in text.split(' ') {
        if !line.is_empty() && line.width() + 1 + word.width() > width {
            if y < bottom {
                out.set_stringn(area.x + 1, y, &line, width, style);
            }
            y += 1;
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if y < bottom && !line.is_empty() {
        out.set_stringn(area.x + 1, y, &line, width, style);
    }
}
