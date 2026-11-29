//! Side panel: explorer tree, the Search view (`ui::search`), the Source Control view
//! (`ui::scm`) or the Tools view (`ui::tools`). The Explorer's body is split vertically: the
//! tree above, then the draggable divider and header of the "Git History" section, and its
//! commit rows (`ui::side`'s `render_history`) — each with its own scroll bar.

use ratatui::Frame;
use ratatui::buffer::Buffer as Cells;
use ratatui::layout::Rect;
use ratatui::style::Style;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::scrollbar;
use crate::app::{App, Focus};
use crate::git::log::Commit;
use crate::history;
use crate::layout::{HistoryHit, ReviewHit, ScmHit, ScrollBarHit, ScrollTarget, SearchHit, SidePanel, ToolsHit};
use crate::scrollbar::{Scroll, Scrollable};
use crate::side_sections::split;
use crate::theme::Theme;

/// The summary keeps at least this many cells before the author is dropped from the suffix.
const MIN_SUMMARY: usize = 8;

/// What the side panel drew, for hit-testing.
#[derive(Default)]
pub struct SideHits {
    /// The area holding explorer rows.
    pub explorer_rows: Rect,
    pub search: Option<SearchHit>,
    pub scm: Option<ScmHit>,
    pub tools: Option<ToolsHit>,
    pub review: Option<ReviewHit>,
    /// The Explorer's "Git History" section, when shown.
    pub history: Option<HistoryHit>,
    /// The "File History" section above it, when shown.
    pub file_history: Option<HistoryHit>,
    /// Horizontal rules across the panel's body (a section's divider row, left blank here): `mod.rs` hands
    /// them to the border layer (`borders`), which draws them and joins their ends to the panel's edge.
    /// A new section pushes its divider here.
    pub rules: Vec<Rect>,
    /// The shown list's scroll bar (its last column).
    pub scrollbar: Option<(ScrollTarget, ScrollBarHit)>,
    /// The file history list's scroll bar (its last column).
    pub file_history_scrollbar: Option<ScrollBarHit>,
    /// The git history list's scroll bar (its last column).
    pub history_scrollbar: Option<ScrollBarHit>,
}

/// Draws the panel.
pub fn render(f: &mut Frame, area: Rect, app: &mut App) -> SideHits {
    let theme = &app.theme;
    let base = theme.get("sideBar");
    let out = f.buffer_mut();
    out.set_style(area, base);

    // The last column is the border (drawn by `borders`; dragging it resizes the panel).
    let inner_w = area.width.saturating_sub(1);
    let title = base.patch(theme.get("sideBar.title"));
    out.set_stringn(
        area.x,
        area.y,
        format!("  {}", app.ui.side_panel.title()),
        inner_w as usize,
        title,
    );

    let body = Rect {
        x: area.x,
        y: area.y + 2,
        width: inner_w,
        height: area.height.saturating_sub(2),
    };
    let view = Rect {
        y: area.y + 1,
        height: area.height.saturating_sub(1),
        ..body
    };
    match app.ui.side_panel {
        SidePanel::Search => {
            let (search, bar) = super::search::render(f, view, app);
            return SideHits {
                search,
                scrollbar: bar.map(|b| (ScrollTarget::Side(SidePanel::Search), b)),
                ..SideHits::default()
            };
        }
        SidePanel::SourceControl => {
            let (scm, bar, history) = super::scm::render(f, view, app);
            let (history, history_scrollbar) = history.unwrap_or_default();
            // The `↻` at the title's right end (one blank cell before the border): always there,
            // with or without a repository, so a refresh can find one made since.
            let mut scm = scm.unwrap_or_default();
            if inner_w >= 8 {
                scm.refresh = Rect {
                    x: area.x + inner_w - 2,
                    y: area.y,
                    width: 1,
                    height: 1,
                };
                let style = base.patch(app.theme.get("scm.action"));
                f.buffer_mut().set_string(scm.refresh.x, scm.refresh.y, "↻", style);
            }
            return SideHits {
                scm: Some(scm),
                rules: history.iter().map(|h| h.divider).collect(),
                history,
                history_scrollbar,
                scrollbar: bar.map(|b| (ScrollTarget::Side(SidePanel::SourceControl), b)),
                ..SideHits::default()
            };
        }
        SidePanel::Review => {
            let (review, bar) = super::review::render(f, view, app);
            let rules = review.iter().flat_map(|h| h.dividers.iter().map(|d| d.0)).collect();
            return SideHits {
                review,
                rules,
                scrollbar: bar.map(|b| (ScrollTarget::Side(SidePanel::Review), b)),
                ..SideHits::default()
            };
        }
        SidePanel::Tools => {
            let (tools, bar) = super::tools::render(f, view, app);
            return SideHits {
                tools,
                scrollbar: bar.map(|b| (ScrollTarget::Side(SidePanel::Tools), b)),
                ..SideHits::default()
            };
        }
        SidePanel::Explorer => {}
    }

    let header = base.patch(theme.get("sideBar.header"));
    let name = app.workspace.name().to_uppercase();
    out.set_stringn(area.x, area.y + 1, format!(" ▾ {name}"), inner_w as usize, header);

    // The body splits into the tree and the "Git History" section (which hides when there's no
    // room for both).
    let (tree_h, heights) = split(body.height, &app.side_sections());
    let mut tree = Rect { height: tree_h, ..body };
    let mut y = body.y + tree_h;
    let mut sections = [None, None];
    for (slot, h) in sections.iter_mut().zip(&heights) {
        if *h > 0 {
            *slot = Some(Rect { y, height: *h, ..body });
            y += h;
        }
    }
    let [file_section, section] = sections;
    // The rows keep their last column for the scroll bar.
    let bar = scrollbar::take_column(&mut tree);
    let look = scrollbar::look(app, ScrollTarget::Side(SidePanel::Explorer));
    let drop_target = app.explorer_drop_target();
    let rename = app.inline_rename.clone();
    let explorer = &mut app.explorer;
    explorer.set_height(tree.height.max(1) as usize);
    let count = explorer.row_count();
    explorer.scroll = explorer.scroll.min(count.saturating_sub(explorer.height));
    let scroll = Scroll::rows(count, explorer.height, explorer.scroll);
    let bar = bar.map(|track| scrollbar::render(out, track, scroll, look, base, theme));
    let rows = explorer.visible(explorer.scroll, tree.height as usize);
    let focused = app.ui.focus == Focus::SidePanel && app.prompt.is_none() && app.palette.is_none();
    let selected_style = if focused {
        theme.get("list.active")
    } else {
        base.patch(theme.get("list.inactive"))
    };

    let mut rename_cursor = None;
    for (i, row) in rows.iter().enumerate() {
        let y = tree.y + i as u16;
        let e = row.entry;
        let is_selected = explorer.selected.as_ref() == Some(&e.path);
        let dropping = drop_target.as_ref() == Some(&e.path);
        let style = if dropping {
            base.patch(theme.get("list.dropBackground"))
        } else if is_selected {
            base.patch(selected_style)
        } else {
            base
        };
        if is_selected || dropping {
            out.set_style(
                Rect {
                    x: tree.x,
                    y,
                    width: tree.width,
                    height: 1,
                },
                style,
            );
        }
        let marker = match (e.is_dir, e.expanded) {
            (true, true) => "▾ ",
            (true, false) => "▸ ",
            (false, _) => "  ",
        };
        // Git colouring (VS Code): the name in its status's colour, a changed file's letter at
        // the right edge.
        let decoration = app.git.status.as_ref().and_then(|s| s.decoration(&e.path));
        let style = match decoration {
            Some(d) => style.patch(theme.get(d.theme_key())),
            None if e.ignored => style.patch(theme.get("explorer.ignored")),
            None => style,
        };
        let mut room = tree.width as usize;
        if let Some(d) = decoration
            && !e.is_dir
            && tree.width > 6
        {
            room -= 3;
            out.set_stringn(tree.x + tree.width - 2, y, d.letter().to_string(), 1, style);
        }
        let prefix = format!("{}{marker}", "  ".repeat(row.depth + 1));
        let text = format!("{prefix}{}", e.name);
        out.set_stringn(tree.x, y, text, room, style);
        if let Some(r) = rename.as_ref().filter(|r| r.from == e.path) {
            let x = tree.x + prefix.width() as u16;
            let width = (tree.x + tree.width).saturating_sub(x) as usize;
            let input = base.patch(theme.get("dialog.input"));
            out.set_style(
                Rect {
                    x,
                    y,
                    width: width as u16,
                    height: 1,
                },
                input,
            );
            out.set_stringn(x, y, " ".repeat(width), width, input);
            // Scroll so the cursor stays inside the field.
            let before = r.field.text[..r.field.cursor].width();
            let skip_cols = (before + 1).saturating_sub(width);
            let mut cols = 0;
            let shown: String = r
                .field
                .text
                .chars()
                .filter(|c| {
                    let w = c.width().unwrap_or(0);
                    cols += w;
                    cols > skip_cols
                })
                .collect();
            out.set_stringn(x, y, shown, width, input);
            if let Some(sel) = r.field.selection() {
                let a = r.field.text[..sel.start].width().saturating_sub(skip_cols);
                let b = r.field.text[..sel.end].width().saturating_sub(skip_cols).min(width);
                if b > a {
                    let rect = Rect {
                        x: x + a as u16,
                        y,
                        width: (b - a) as u16,
                        height: 1,
                    };
                    out.set_style(rect, input.patch(theme.get("editor.selection")));
                }
            }
            if focused {
                rename_cursor = Some(ratatui::layout::Position {
                    x: x + (before - skip_cols) as u16,
                    y,
                });
            }
        }
    }
    if let Some(p) = rename_cursor {
        f.set_cursor_position(p);
    }
    let (history, history_scrollbar) = match section {
        Some(section) => render_history(f, section, app, false),
        None => (None, None),
    };
    let (file_history, file_history_scrollbar) = match file_section {
        Some(section) => {
            let (hit, bar) = render_file_history(f, section, app);
            (Some(hit), bar)
        }
        None => (None, None),
    };
    let rules = file_history.iter().chain(&history).map(|h| h.divider).collect();
    SideHits {
        rules,
        explorer_rows: tree,
        scrollbar: bar.map(|b| (ScrollTarget::Side(SidePanel::Explorer), b)),
        history,
        file_history,
        file_history_scrollbar,
        history_scrollbar,
        ..SideHits::default()
    }
}

/// The "File History" section: the divider row (left blank: a border), the collapsible header,
/// then the entry rows — ` <ago>  <size>  <UTC time>`, as the picker shows them — or "Reading
/// history…", an error, or "No history".
fn render_file_history(f: &mut Frame, section: Rect, app: &mut App) -> (HistoryHit, Option<ScrollBarHit>) {
    let theme = &app.theme;
    let base = theme.get("sideBar");
    let out = f.buffer_mut();
    let divider = Rect { height: 1, ..section };
    let header = Rect {
        y: section.y + 1,
        height: 1,
        ..section
    };
    let marker = if app.file_history_view.collapsed() {
        "▸"
    } else {
        "▾"
    };
    out.set_stringn(
        header.x,
        header.y,
        format!(" {marker} FILE HISTORY"),
        header.width as usize,
        base.patch(theme.get("sideBar.header")),
    );
    let mut hit = HistoryHit {
        divider,
        header,
        ..HistoryHit::default()
    };
    if app.file_history_view.collapsed() || section.height <= 2 {
        return (hit, None);
    }
    let mut list = Rect {
        y: section.y + 2,
        height: section.height - 2,
        ..section
    };
    let bar = scrollbar::take_column(&mut list);
    if list.height == 0 || list.width == 0 {
        return (hit, None);
    }
    let look = scrollbar::look(app, ScrollTarget::FileHistory);
    let view = &mut app.file_history_view;
    view.set_height(list.height as usize);
    view.clamp();
    let top = view.scroll();
    let len = view.entries.len();
    let scroll = view.scrollable().scroll();
    let bar = bar.map(|track| scrollbar::render(out, track, scroll, look, base, theme));
    let selected = view.selected_row();
    let focused = app.ui.focus == Focus::SidePanel && view.focused() && app.prompt.is_none() && app.palette.is_none();
    let selected_style = if focused {
        theme.get("list.active")
    } else {
        base.patch(theme.get("list.inactive"))
    };
    if len == 0 {
        let dim = base.patch(theme.get("sideBar.dim"));
        let text = if view.loading {
            "Reading history…".to_string()
        } else if let Some(error) = &view.error {
            error.clone()
        } else {
            "No history".to_string()
        };
        out.set_stringn(list.x + 1, list.y, &text, list.width.saturating_sub(1) as usize, dim);
    } else {
        let now = history::now_ms();
        let end = (top + list.height as usize).min(len);
        for (i, e) in view.entries.iter().enumerate().take(end).skip(top) {
            let y = list.y + (i - top) as u16;
            let style = if selected == Some(i) {
                base.patch(selected_style)
            } else {
                base
            };
            if selected == Some(i) {
                out.set_style(Rect { y, height: 1, ..list }, style);
            }
            let mut x = list.x;
            let end = list.x + list.width;
            for (text, style) in [
                (format!(" {}", history::ago(e.time, now)), style),
                ("  ".to_string(), style),
                (history::size_label(e.size), style.patch(theme.get("fileHistory.size"))),
                ("  ".to_string(), style),
                (history::utc_label(e.time), style.patch(theme.get("fileHistory.date"))),
            ] {
                if x >= end {
                    break;
                }
                x = out.set_stringn(x, y, &text, (end - x) as usize, style).0;
            }
        }
    }
    hit.list = list;
    hit.top = top;
    (hit, bar)
}

/// The "Git History" section: the divider row (left blank: a border), the collapsible header,
/// then the commit rows — summary, author, relative date and short id as space allows — or
/// "Reading history…", an error, or "No history".
pub(super) fn render_history(
    f: &mut Frame,
    section: Rect,
    app: &mut App,
    branch: bool,
) -> (Option<HistoryHit>, Option<ScrollBarHit>) {
    // The Source Control view's pane (`branch`) or the Explorer's section: the same rows.
    macro_rules! hist {
        () => {
            if branch {
                &mut app.branch_history
            } else {
                &mut app.git_history
            }
        };
    }
    let title = if branch { "COMMITS" } else { "GIT HISTORY" };
    let theme = &app.theme;
    let base = theme.get("sideBar");
    let out = f.buffer_mut();
    let divider = Rect {
        y: section.y,
        height: 1,
        ..section
    };
    let header = Rect {
        y: section.y + 1,
        height: 1,
        ..section
    };
    let marker = if hist!().collapsed() { "▸" } else { "▾" };
    out.set_stringn(
        header.x,
        header.y,
        format!(" {marker} {title}"),
        header.width as usize,
        base.patch(theme.get("sideBar.header")),
    );
    let mut hit = HistoryHit {
        divider,
        header,
        ..HistoryHit::default()
    };
    if hist!().collapsed() || section.height <= 2 {
        return (Some(hit), None);
    }

    let mut list = Rect {
        y: section.y + 2,
        height: section.height - 2,
        ..section
    };
    let bar = scrollbar::take_column(&mut list);
    if list.height == 0 || list.width == 0 {
        return (Some(hit), None);
    }
    let look = scrollbar::look(app, ScrollTarget::History);
    let history = hist!();
    history.set_height(list.height as usize);
    history.clamp();
    let top = history.scroll();
    let len = history.rows().len();
    let scroll = history.scrollable().scroll();
    let bar = bar.map(|track| scrollbar::render(out, track, scroll, look, base, theme));
    let selected = history.selected_row();
    let focused =
        app.ui.focus == Focus::SidePanel && history.focused() && app.prompt.is_none() && app.palette.is_none();
    let selected_style = if focused {
        theme.get("list.active")
    } else {
        base.patch(theme.get("list.inactive"))
    };

    if len == 0 {
        let dim = base.patch(theme.get("sideBar.dim"));
        let text = if history.loading {
            "Reading history…".to_string()
        } else if let Some(error) = &history.error {
            error.clone()
        } else {
            "No history".to_string()
        };
        out.set_stringn(list.x + 1, list.y, &text, list.width.saturating_sub(1) as usize, dim);
    } else {
        let now = history::now_ms();
        for i in top..(top + list.height as usize).min(history.row_count()) {
            let y = list.y + (i - top) as u16;
            if i == len {
                // The walk goes on: its row under the commits.
                let dim = base.patch(theme.get("sideBar.dim"));
                out.set_stringn(
                    list.x + 1,
                    y,
                    "Reading history…",
                    list.width.saturating_sub(1) as usize,
                    dim,
                );
                continue;
            }
            let style = if selected == Some(i) {
                base.patch(selected_style)
            } else {
                base
            };
            if selected == Some(i) {
                out.set_style(Rect { y, height: 1, ..list }, style);
            }
            if let Some(commit) = history.commits.get(i) {
                draw_commit(out, list, y, commit, style, theme, now);
            }
        }
    }
    hit.list = list;
    hit.top = top;
    (Some(hit), bar)
}

/// One commit row: ` summary` on the left, then (as space allows) `author, ago  short` at the
/// right — the author dropped first, then the date, then the whole suffix; the summary is cut
/// with "…" before any of that.
fn draw_commit(out: &mut Cells, list: Rect, y: u16, commit: &Commit, style: Style, theme: &Theme, now: u64) {
    let width = list.width as usize;
    if width == 0 {
        return;
    }
    let ago = history::ago((commit.time.max(0) as u64).saturating_mul(1000), now);
    let author = commit.author.as_str();
    let short = commit.short.as_str();
    let full = format!("{author}, {ago}  {short}");
    let no_author = format!("{ago}  {short}");
    let hash_only = short.to_string();
    let fits = |s: &str| width >= s.width() + MIN_SUMMARY + 2;
    let (suffix, kind) = if fits(&full) {
        (full, 0)
    } else if fits(&no_author) {
        (no_author, 1)
    } else if width >= hash_only.width() + 4 {
        (hash_only, 2)
    } else {
        (String::new(), 3)
    };
    let room = width.saturating_sub(suffix.width());
    let summary = format!(" {}", cut(&commit.summary, room.saturating_sub(1)));
    out.set_stringn(list.x, y, &summary, room, style);
    if kind == 3 {
        return;
    }
    let mut x = list.x + list.width - suffix.width() as u16;
    let mut put = |text: &str, style: Style, x: &mut u16| {
        let (end, _) = out.set_stringn(*x, y, text, text.width(), style);
        *x = end;
    };
    match kind {
        0 => {
            put(author, style.patch(theme.get("gitHistory.author")), &mut x);
            put(", ", style, &mut x);
            put(&ago, style.patch(theme.get("gitHistory.date")), &mut x);
            put("  ", style, &mut x);
            put(short, style.patch(theme.get("gitHistory.hash")), &mut x);
        }
        1 => {
            put(&ago, style.patch(theme.get("gitHistory.date")), &mut x);
            put("  ", style, &mut x);
            put(short, style.patch(theme.get("gitHistory.hash")), &mut x);
        }
        _ => put(short, style.patch(theme.get("gitHistory.hash")), &mut x),
    }
}

/// `text` cut to `width` cells, with "…" when it doesn't fit.
fn cut(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    if width == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = c.width().unwrap_or(0);
        if used + w > width - 1 {
            break;
        }
        out.push(c);
        used += w;
    }
    out.push('…');
    out
}
