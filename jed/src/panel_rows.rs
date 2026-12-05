//! The bottom panel as neutral rows for both frontends (the TUI paints them in `ui::panel` /
//! `ui::task`, jed-gui natively): `panel_view` replicates `ui::panel`'s tab strip and Problems /
//! Locations lists, and a task tab's frame (`ui::task`), on a `canvas::Canvas` read back as
//! `editor_rows::Run`s, so the whole panel paints identically from the same model. A task tab's
//! terminal is gui-j1's `TermRows` (a separate canvas, drawn over the frame's fill); the tab
//! strip's labels and badges, the list's file / problem rows, a Locations row's preview, the task
//! tab's info line and every scroll bar are runs of `rows`.
//!
//! `PanelView` also carries the hit data (each tab's rect, the task tabs' `×`, the shown list's
//! `ListHit`, the scroll bar) and the task tab's `TermRows`, all in the panel's own cells
//! (`area`'s top left is 0, 0); the frontends resolve the pointer over them to the
//! `MouseTarget`s `App::mouse_on` handles. This module holds no app state and draws nothing.

use std::path::Path;

use jtui::scrollbar_draw::{Look, take_column};
use jtui::style::Style;
use ratatui::layout::Rect;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::buffer::pos::{self, DisplayCol};
use crate::canvas::Canvas;
use crate::diagnostics::Severity;
use crate::editor_rows::Run;
use crate::grouped::{self, ListState};
use crate::layout::{self, BarHit, CellRect, ListHit, PanelTab, ScrollBarHit, ScrollTarget};
use crate::locations::Locations;
use crate::problems::{self, FileProblems, Problem};
use crate::scrollbar::{Scroll, Scrollable};
use crate::search_rows::{self, PieceKind};
use crate::search_view;
use crate::tasks::{RunId, Status, Tasks};
use crate::term_rows::{TermRows, term_rows};
use crate::theme::Theme;
use crate::workspace_search::LineMatch;

/// Cells a problem row is indented by.
const INDENT: u16 = 3;

/// A task tab's state mark and its theme key: `●` running, `✓` exit 0, `✗ 2` a failing exit
/// code, `✗ killed`, `✗` another signal or a failed start.
pub fn task_mark(status: &Status) -> (String, &'static str) {
    match status {
        Status::Starting | Status::Running => ("●".into(), "task.running"),
        Status::Exited(e) if e.success() => ("✓".into(), "task.succeeded"),
        Status::Exited(e) if e.killed => ("✗ killed".into(), "task.failed"),
        Status::Exited(e) if e.signal.is_none() => (format!("✗ {}", e.code), "task.failed"),
        Status::Exited(_) | Status::Failed(_) => ("✗".into(), "task.failed"),
    }
}

/// What the panel drew, for both painting and hit-testing: the rows of `area` (row 0 empty, the
/// border; row 1 the tab strip; then the list or a task tab's frame), the tab rects, the task
/// tabs' `×`, the shown list, a task tab's terminal (drawn over the frame's fill) and info line,
/// and the shown tab's scroll bar. All rects in the panel's own cells.
#[derive(Debug, Clone)]
pub struct PanelView {
    pub area: CellRect,
    /// The area's background (`panel`).
    pub base: Style,
    /// One entry per row of the area; runs in increasing column order (`Run::col` from the
    /// area's left), blank cells of the base style left out. A task tab's rows are the frame
    /// (below-tabs fill and scroll bar), not the terminal.
    pub rows: Vec<Vec<Run>>,
    /// Each tab's rect and which tab.
    pub tabs: Vec<(CellRect, PanelTab)>,
    /// Task tabs' close buttons (`×`).
    pub closes: Vec<(CellRect, RunId)>,
    /// The shown list (Problems or Locations), when a list tab is shown.
    pub list: Option<ListHit>,
    /// A task tab's terminal grid, when one is shown.
    pub term: Option<TermRows>,
    /// A task tab's info line (the scrolled-back note, else its command and cwd) and the rect it
    /// was drawn in.
    pub info: Option<(String, CellRect)>,
    /// The shown tab's scroll bar (the list's last column, or the task's).
    pub scrollbar: Option<(ScrollTarget, BarHit)>,
    /// The list's rows while a pixel wheel has it partly scrolled (`frac` above 0): they are
    /// not in `rows`, the frontend paints them `frac` of a row up inside `area`.
    pub list_shift: Option<ShiftedList>,
}

/// A list's rows scrolled up by a fraction of a row (`PanelView::list_shift`).
#[derive(Debug, Clone)]
pub struct ShiftedList {
    /// The rows' place (the list, not its scroll bar's column).
    pub area: CellRect,
    pub base: Style,
    /// One entry per row of `area` and one more below it, as `PanelView::rows`.
    pub rows: Vec<Vec<Run>>,
    pub frac: f32,
}

/// Everything `panel_view` needs from the app, borrowed.
pub struct PanelInput<'a> {
    /// The tab shown.
    pub tab: PanelTab,
    pub theme: &'a Theme,
    /// The panel has the keyboard (the list's selection shows in its active colour).
    pub focused: bool,
    /// As `focused`, plus no cheat sheet open (the terminal's cursor shows only then).
    pub term_focused: bool,
    /// The Problems list's files (and their problems).
    pub files: &'a [FileProblems<'a>],
    /// The Locations list, when there is one.
    pub locations: Option<&'a mut Locations>,
    /// The Problems list's scroll and selection.
    pub problems: &'a mut ListState,
    /// The task runs (the tab strip's tabs and a task tab's run, fitted to the area).
    pub tasks: &'a mut Tasks,
    /// The term search over the shown task run (its bar takes the terminal's cursor).
    pub term_search: Option<&'a crate::tasks::search::TermSearch>,
    /// The workspace root (a file's row shows its path relative to it).
    pub root: &'a Path,
    /// The tab width (a problem's `[Ln x, Col y]`).
    pub tab_width: usize,
    /// The scroll bar being dragged and the one under the pointer (`scrollbar::look`).
    pub dragged: Option<ScrollTarget>,
    pub hover: Option<ScrollTarget>,
    /// How far the shown list is scrolled up past its first row, as a fraction of a row
    /// (`App::list_frac`; 0 in the terminal UI).
    pub frac: f32,
}

/// How `target`'s scroll bar thumb looks.
fn look(dragged: Option<ScrollTarget>, hover: Option<ScrollTarget>, target: ScrollTarget) -> Look {
    if dragged == Some(target) {
        Look::Active
    } else if hover == Some(target) {
        Look::Hover
    } else {
        Look::Normal
    }
}

/// Lays the panel out in `area` (its top row is the border): see the module doc.
pub fn panel_view(input: PanelInput<'_>, area: Rect) -> PanelView {
    let PanelInput {
        tab,
        theme,
        focused,
        term_focused,
        files,
        locations,
        problems,
        tasks,
        term_search,
        root,
        tab_width,
        dragged,
        hover,
        frac,
    } = input;
    let base = theme.neutral("panel");
    let dim = base.patch(theme.neutral("panel.dim"));
    let total = problems::total(files);

    let mut out = Canvas::new(area);
    out.set_style(area, base);
    let mut view = PanelView {
        area: area.into(),
        base,
        rows: Vec::new(),
        tabs: Vec::new(),
        closes: Vec::new(),
        list: None,
        term: None,
        info: None,
        scrollbar: None,
        list_shift: None,
    };
    if area.height < 2 {
        view.rows = out.runs(base);
        return view;
    }

    // The tab strip: " PROBLEMS  12 ", then the task tabs: "build ● ×".
    let tabs_y = area.y + 1;
    let mut x = area.x + 1;
    let end = area.x + area.width;
    let title_style = |t: PanelTab| {
        let key = if t == tab {
            "panelTitle.active"
        } else {
            "panelTitle.inactive"
        };
        base.patch(theme.neutral(key))
    };
    for tab in PanelTab::ALL {
        let badge_count = match tab {
            PanelTab::Problems => total,
            PanelTab::Locations => match &locations {
                Some(l) => l.total(),
                None => continue,
            },
            PanelTab::Task(_) => continue,
        };
        let start = x;
        x = out
            .set_stringn(x, tabs_y, tab.title(), end.saturating_sub(x) as usize, title_style(tab))
            .0;
        if badge_count > 0 && x + 1 < end {
            let badge = format!(" {badge_count} ");
            x = out
                .set_stringn(
                    x + 1,
                    tabs_y,
                    &badge,
                    end.saturating_sub(x + 1) as usize,
                    base.patch(theme.neutral("panel.badge")),
                )
                .0;
        }
        view.tabs.push((
            CellRect {
                x: start,
                y: tabs_y,
                width: x - start,
                height: 1,
            },
            tab,
        ));
        x += 2;
    }
    for run in tasks.runs() {
        if x >= end {
            break;
        }
        let tab = PanelTab::Task(run.id);
        let start = x;
        x = out
            .set_stringn(x, tabs_y, &run.name, end.saturating_sub(x) as usize, title_style(tab))
            .0;
        let (mark, key) = task_mark(&run.status());
        if x + 1 < end {
            x = out
                .set_stringn(
                    x + 1,
                    tabs_y,
                    &mark,
                    end.saturating_sub(x + 1) as usize,
                    base.patch(theme.neutral(key)),
                )
                .0;
        }
        view.tabs.push((
            CellRect {
                x: start,
                y: tabs_y,
                width: x - start,
                height: 1,
            },
            tab,
        ));
        if x + 1 < end {
            out.set_stringn(x + 1, tabs_y, "×", 1, dim);
            view.closes.push((CellRect::new(x + 1, tabs_y, 1, 1), run.id));
            x += 2;
        }
        x += 2;
    }
    if tab == PanelTab::Locations
        && let Some(l) = locations.as_ref()
        && x + 2 < end
    {
        out.set_stringn(x + 1, tabs_y, &l.title, (end - x - 2) as usize, dim);
    }

    let list = Rect {
        x: area.x,
        y: area.y + 2,
        width: area.width,
        height: area.height.saturating_sub(2),
    };
    if list.height == 0 {
        view.rows = out.runs(base);
        return view;
    }
    match tab {
        PanelTab::Task(id) => {
            let content = layout::task_area(area);
            if content.width == 0 || content.height == 0 {
                view.rows = out.runs(base);
                return view;
            }
            tasks.fit(content.height, content.width);
            let Some(run) = tasks.get(id) else {
                view.rows = out.runs(base);
                return view;
            };
            // The frame's fill below the tabs, over the whole width (the terminal's background
            // shows through the padding column and the scroll bar's track).
            let below = Rect {
                y: content.y,
                height: content.height,
                ..area
            };
            out.set_style(below, base.patch(theme.neutral("terminal.background")));
            let search = term_search.filter(|s| s.run == id);
            let term = term_rows(run, theme, term_focused, search, content);
            let back = term.back;
            let bar = scrollbar_canvas(
                &mut out,
                layout::task_bar(area),
                run.scrollable().scroll(),
                look(dragged, hover, ScrollTarget::Panel(PanelTab::Task(id))),
                base.patch(theme.neutral("terminal.background")),
                theme,
            );
            let note = if back > 0 {
                format!("{back} lines back (Shift+PageDown, Ctrl+End)")
            } else {
                let command = run.command.replace(['\n', '\r', '\t'], " ");
                match run.cwd.strip_prefix(root) {
                    Ok(rel) if rel.as_os_str().is_empty() => command,
                    Ok(rel) => format!("{command}  (in {})", rel.display()),
                    Err(_) => format!("{command}  (in {})", run.cwd.display()),
                }
            };
            let info = Rect {
                x,
                y: tabs_y,
                width: end.saturating_sub(x),
                height: 1,
            };
            if info.width > 4 {
                let w = (note.width() as u16).min(info.width - 4);
                let nx = info.x + info.width - w - 1;
                out.set_stringn(nx, info.y, &note, w as usize, base.patch(theme.neutral("panel.dim")));
                view.info = Some((note, CellRect::new(nx, info.y, w, 1)));
            }
            view.term = Some(term);
            view.scrollbar = Some((ScrollTarget::Panel(PanelTab::Task(id)), bar.into()));
            view.rows = out.runs(base);
            return view;
        }
        PanelTab::Locations => {
            let (list, bar) = locations_list(
                &mut out,
                list,
                locations,
                focused,
                look(dragged, hover, ScrollTarget::Panel(PanelTab::Locations)),
                base,
                theme,
                root,
                frac,
            );
            view.list = Some(list.0);
            view.list_shift = list.1;
            view.scrollbar = bar.map(|b| (ScrollTarget::Panel(PanelTab::Locations), b.into()));
            view.rows = out.runs(base);
            return view;
        }
        PanelTab::Problems => {}
    }
    if files.is_empty() {
        out.set_stringn(
            list.x + 2,
            list.y,
            "No problems have been detected in the workspace.",
            list.width.saturating_sub(3) as usize,
            dim,
        );
        view.list = Some(ListHit {
            list: list.into(),
            rows: Vec::new(),
        });
        view.rows = out.runs(base);
        return view;
    }

    let mut list = list;
    let bar = take_column(&mut list);
    problems.fit(files, list.height as usize);
    let top = problems.scroll(files);
    let selected_row = problems.selected_row(files);
    let scroll = problems.scrollable(files).scroll();
    if let Some(track) = bar {
        let bar = scrollbar_canvas(
            &mut out,
            track,
            scroll,
            look(dragged, hover, ScrollTarget::Panel(PanelTab::Problems)),
            base,
            theme,
        );
        view.scrollbar = Some((ScrollTarget::Panel(PanelTab::Problems), bar.into()));
    }
    let selection = if focused {
        theme.neutral("list.active")
    } else {
        theme.neutral("list.inactive")
    };
    let plain = Styles {
        base,
        dim,
        name: base.patch(theme.neutral("panel.fileName")),
        badge: base.patch(theme.neutral("panel.badge")),
        icons: Severity::ALL.map(|s| base.patch(theme.neutral(s.icon_key()))),
    };
    let bg = Style {
        bg: selection.bg,
        ..Style::new()
    };
    let on_selection = Styles {
        base: base.patch(selection),
        dim: dim.patch(bg),
        name: plain.name.patch(bg),
        badge: plain.badge,
        icons: plain.icons.map(|s| s.patch(bg)),
    };

    let mut lc = (frac > 0.0).then(|| shifted_canvas(list, base));
    let rows_out: &mut Canvas = lc.as_mut().unwrap_or(&mut out);
    let shown = grouped::rows(files, top, list.height as usize + usize::from(frac > 0.0));
    // The problems on screen, fetched once per file (a closed file with several servers merges
    // its sets per fetch).
    let mut fetched: Option<(usize, usize, Vec<Problem>)> = None;
    for (r, &(i, offset)) in shown.iter().enumerate() {
        let y = list.y + r as u16;
        let s = if selected_row == Some(top + r) {
            rows_out.set_style(Rect { y, height: 1, ..list }, on_selection.base);
            &on_selection
        } else {
            &plain
        };
        let file = &files[i];
        if offset == 0 {
            draw_file(rows_out, list.x, y, list.width, file.path, file.count(), root, s);
            continue;
        }
        let k = offset - 1;
        let stale = fetched
            .as_ref()
            .is_none_or(|(fi, from, v)| *fi != i || k < *from || k >= from + v.len());
        if stale {
            let n = shown[r..].iter().take_while(|(j, _)| *j == i).count();
            fetched = Some((i, k, file.problems(k, n)));
        }
        let Some((_, from, v)) = &fetched else { continue };
        if let Some(p) = v.get(k - from) {
            let (line, col) = p.place.line_col(file.rope(), tab_width);
            draw_problem(
                rows_out,
                list.x + INDENT,
                y,
                list.width.saturating_sub(INDENT + 1),
                p,
                (line, col),
                s,
            );
        }
    }
    let rows = shown
        .iter()
        .map(|&(i, offset)| (files[i].path.to_path_buf(), offset))
        .collect();
    view.list = Some(ListHit {
        list: list.into(),
        rows,
    });
    view.list_shift = lc.map(|c| shifted_list(&c, list, base, frac));
    view.rows = out.runs(base);
    view
}

/// The Locations list in `list`: file rows as the Problems list's, then each place's line; its
/// scroll bar in the last column.
#[allow(clippy::too_many_arguments)]
fn locations_list(
    out: &mut Canvas,
    list: Rect,
    locations: Option<&mut Locations>,
    focused: bool,
    look: Look,
    base: Style,
    theme: &Theme,
    root: &Path,
    frac: f32,
) -> ((ListHit, Option<ShiftedList>), Option<ScrollBarHit>) {
    let dim = base.patch(theme.neutral("panel.dim"));
    let Some(l) = locations else {
        out.set_stringn(
            list.x + 2,
            list.y,
            "No locations.",
            list.width.saturating_sub(3) as usize,
            dim,
        );
        return (
            (
                ListHit {
                    list: list.into(),
                    rows: Vec::new(),
                },
                None,
            ),
            None,
        );
    };
    let mut list = list;
    let bar = take_column(&mut list);
    let Locations { files, list: view, .. } = l;
    view.fit(files, list.height as usize);
    let top = view.scroll(files);
    let selected_row = view.selected_row(files);
    let scroll = view.scrollable(files).scroll();
    let bar = bar.map(|track| scrollbar_canvas(out, track, scroll, look, base, theme));
    let selection = if focused {
        theme.neutral("list.active")
    } else {
        theme.neutral("list.inactive")
    };
    let bg = Style {
        bg: selection.bg,
        ..Style::new()
    };
    let plain = Styles {
        base,
        dim,
        name: base.patch(theme.neutral("panel.fileName")),
        badge: base.patch(theme.neutral("panel.badge")),
        icons: [base; 4],
    };
    let on_selection = Styles {
        base: base.patch(selection),
        dim: dim.patch(bg),
        name: plain.name.patch(bg),
        badge: plain.badge,
        icons: [base; 4],
    };
    let matched = theme.neutral("search.match");
    // Partly scrolled: the rows (and one more) go on a canvas of their own.
    let mut lc = (frac > 0.0).then(|| shifted_canvas(list, base));
    let out: &mut Canvas = lc.as_mut().unwrap_or(out);
    let shown = grouped::rows(files, top, list.height as usize + usize::from(frac > 0.0));
    for (r, &(i, offset)) in shown.iter().enumerate() {
        let y = list.y + r as u16;
        let s = if selected_row == Some(top + r) {
            out.set_style(Rect { y, height: 1, ..list }, on_selection.base);
            &on_selection
        } else {
            &plain
        };
        let file = &files[i];
        if offset == 0 {
            draw_file(out, list.x, y, list.width, &file.path, file.items.len(), root, s);
            continue;
        }
        let item = &file.items[offset - 1];
        let (x, width) = (list.x + INDENT, list.width.saturating_sub(INDENT + 1));
        match &item.preview {
            Some(m) => draw_line(out, x, y, width, m, (s.base, s.dim, s.base.patch(matched))),
            None => {
                let at = format!("Ln {}, Col {}", item.start.line + 1, item.start.character + 1);
                out.set_stringn(x, y, &at, width as usize, s.dim);
            }
        }
    }
    let rows = shown
        .iter()
        .map(|&(i, offset)| (files[i].path.clone(), offset))
        .collect();
    let shifted = lc.map(|c| shifted_list(&c, list, base, frac));
    (
        (
            ListHit {
                list: list.into(),
                rows,
            },
            shifted,
        ),
        bar,
    )
}

/// A canvas for a partly scrolled `list`'s rows: its area and one row more, in `base`.
fn shifted_canvas(list: Rect, base: Style) -> Canvas {
    let area = Rect {
        height: list.height + 1,
        ..list
    };
    let mut c = Canvas::new(area);
    c.set_style(area, base);
    c
}

fn shifted_list(c: &Canvas, list: Rect, base: Style, frac: f32) -> ShiftedList {
    ShiftedList {
        area: list.into(),
        base,
        rows: c.runs(base),
        frac,
    }
}

struct Styles {
    base: Style,
    dim: Style,
    name: Style,
    badge: Style,
    icons: [Style; 4],
}

/// " name  folder        3 ": the path relative to the root (a file outside it: its whole
/// folder), the count right-aligned; the folder gives way first.
#[allow(clippy::too_many_arguments)]
fn draw_file(out: &mut Canvas, x: u16, y: u16, width: u16, path: &Path, count: usize, root: &Path, s: &Styles) {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let name = rel
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let dir = rel.parent().map_or_else(String::new, |d| d.display().to_string());
    let count = format!(" {count} ");
    let count_w = count.width() as u16;
    let room = width.saturating_sub(count_w + 2) as usize;
    let (nx, _) = out.set_stringn(x + 1, y, &name, room, s.name);
    let used = (nx - x - 1) as usize;
    if !dir.is_empty() && used + 2 < room {
        out.set_stringn(nx + 1, y, &dir, room - used - 1, s.dim);
    }
    if width > count_w + 1 {
        out.set_stringn(x + width - count_w - 1, y, &count, count_w as usize, s.badge);
    }
}

/// "⊗ message  source(code) [Ln 3, Col 5]": the message's first line, cut to leave room for the
/// dimmed tail when there's enough; else just the message.
fn draw_problem(out: &mut Canvas, x: u16, y: u16, width: u16, p: &Problem, (line, col): (usize, usize), s: &Styles) {
    let width = width as usize;
    if width < 3 {
        return;
    }
    let d = p.diag;
    out.set_stringn(x, y, d.severity.icon(), 1, s.icons[d.severity as usize]);
    let first = d.message.lines().next().unwrap_or("").trim_end();
    let message: String = first.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let message = message.as_str();
    let mut tail = String::new();
    if let Some(source) = problems::source_label(d) {
        tail.push_str(&source);
        tail.push(' ');
    }
    tail.push_str(&format!("[Ln {line}, Col {col}]"));
    let room = width - 2;
    let tail_w = tail.width();
    let (msg_room, show_tail) = if message.width() + 2 + tail_w <= room {
        (message.width(), true)
    } else if room >= tail_w + 2 + 12 {
        (room - tail_w - 2, true)
    } else {
        (room, false)
    };
    let mx = x + 2;
    let (end, _) = out.set_stringn(mx, y, message, msg_room, s.base);
    if message.width() > msg_room && msg_room > 0 {
        // Cut: an ellipsis in its last cell.
        out.set_stringn(mx + msg_room as u16 - 1, y, "…", 1, s.dim);
    }
    if show_tail {
        let tx = end.max(mx + msg_room.min(message.width()) as u16) + 2;
        out.set_stringn(tx, y, &tail, tail_w, s.dim);
    }
}

/// One matching line in `width` cells, its matches highlighted; "…" where text is cut (the
/// Locations list's previews). A copy of `ui::search::draw_line` on the canvas.
fn draw_line(out: &mut Canvas, x: u16, y: u16, width: u16, m: &LineMatch, (base, dim, matched): (Style, Style, Style)) {
    let width = width as usize;
    if width < 2 {
        return;
    }
    let p = search_view::preview(m, width);
    let mut col = 0;
    if p.cut {
        out.set_stringn(x, y, "…", 1, dim);
        col = 1;
    }
    let pieces: Vec<(&str, Style)> = search_rows::pieces(&p, None)
        .into_iter()
        .map(|(text, kind)| {
            let style = match kind {
                PieceKind::Plain => base,
                PieceKind::Matched => matched,
                _ => base,
            };
            (text, style)
        })
        .collect();
    let graphemes: Vec<(&str, Style)> = pieces
        .iter()
        .flat_map(|&(text, style)| text.graphemes(true).map(move |g| (g, style)))
        .collect();
    for (k, &(g, style)) in graphemes.iter().enumerate() {
        let (shown, w) = pos::display_grapheme(g, DisplayCol(0), 1);
        let last = k + 1 == graphemes.len();
        // Keep a cell for "…" unless this is the last grapheme.
        if col + w > width || (!last && col + w == width) {
            out.set_stringn(x + col as u16, y, "…", 1, dim);
            break;
        }
        out.set_stringn(x + col as u16, y, shown.as_ref(), w, style);
        col += w;
    }
}

/// The thumb's style for `look`.
fn slider(look: Look, base: Style, theme: &Theme) -> Style {
    let key = match look {
        Look::Normal => "scrollbarSlider.background",
        Look::Hover => "scrollbarSlider.hoverBackground",
        Look::Active => "scrollbarSlider.activeBackground",
    };
    base.patch(theme.neutral(key))
}

/// A scroll bar's track on the canvas (`jtui::scrollbar_draw::render` on a canvas): the track on
/// `base`, the thumb in the look's colour, half blocks where it covers half a cell. Returns the
/// track and thumb for the mouse.
fn scrollbar_canvas(
    out: &mut Canvas,
    track: Rect,
    mut scroll: Scroll,
    look: Look,
    base: Style,
    theme: &Theme,
) -> ScrollBarHit {
    out.set_style(track, base);
    scroll.shown |= look == Look::Active;
    let thumb = scroll.vthumb(track.height);
    if let (Some(t), Some(halves)) = (thumb, scroll.vthumb_halves(track.height)) {
        let style = slider(look, base, theme);
        let half = Style {
            fg: style.bg,
            bg: base.bg,
            ..style
        };
        let (first, end) = (halves.start, halves.start + halves.len);
        for c in t.start..t.start + t.len {
            let y = track.y + c;
            let (top, bottom) = (2 * c >= first && 2 * c < end, 2 * c + 1 >= first && 2 * c + 1 < end);
            match (top, bottom) {
                (true, true) => out.set_style(Rect::new(track.x, y, 1, 1), style),
                (true, false) => {
                    out.set_stringn(track.x, y, "▀", 1, half);
                }
                _ => {
                    out.set_stringn(track.x, y, "▄", 1, half);
                }
            }
        }
    }
    ScrollBarHit { track, thumb }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The canvas's cells painted back to a ratatui buffer, as `ui::panel` paints the model.
    fn paint_back(canvas: &Canvas, base: Style, truecolor: bool, area: Rect) -> ratatui::buffer::Buffer {
        let mut buf = ratatui::buffer::Buffer::empty(area);
        buf.set_style(area, base.to_ratatui(truecolor));
        for (y, row) in canvas.runs(base).iter().enumerate() {
            for run in row {
                let room = area.right().saturating_sub(run.col as u16) as usize;
                buf.set_stringn(
                    run.col as u16,
                    y as u16,
                    &run.text,
                    room,
                    run.style.to_ratatui(truecolor),
                );
            }
        }
        buf
    }

    #[test]
    fn the_scroll_bar_matches_jtui_render() {
        let theme = Theme::dark_plus(true);
        let base = theme.neutral("panel");
        let scroll = Scroll::text(100, 8, 10);
        let track = Rect::new(0, 0, 1, 8);

        // The canvas copy, and jtui's original, drawn on the same track.
        let mut canvas = Canvas::new(track);
        scrollbar_canvas(&mut canvas, track, scroll, Look::Active, base, &theme);
        let mut buf = ratatui::buffer::Buffer::empty(track);
        jtui::scrollbar_draw::render(&mut buf, track, scroll, Look::Active, base.to_ratatui(true), &theme);

        let painted = paint_back(&canvas, base, true, track);
        for y in 0..track.height {
            let a = &buf[(track.x, track.y + y)];
            let b = &painted[(track.x, track.y + y)];
            assert_eq!(
                (a.symbol(), a.fg, a.bg, a.modifier, a.underline_color),
                (b.symbol(), b.fg, b.bg, b.modifier, b.underline_color),
                "scroll bar cell {y}"
            );
        }
    }

    #[test]
    fn task_marks_name_the_state_and_its_key() {
        use crate::tasks::Exit;
        assert_eq!(task_mark(&Status::Starting), ("●".into(), "task.running"));
        assert_eq!(task_mark(&Status::Running), ("●".into(), "task.running"));
        assert_eq!(
            task_mark(&Status::Exited(Exit {
                code: 0,
                killed: false,
                signal: None
            })),
            ("✓".into(), "task.succeeded")
        );
        assert_eq!(
            task_mark(&Status::Exited(Exit {
                code: 2,
                killed: false,
                signal: None
            })),
            ("✗ 2".into(), "task.failed")
        );
        assert_eq!(
            task_mark(&Status::Exited(Exit {
                code: 2,
                killed: true,
                signal: None
            })),
            ("✗ killed".into(), "task.failed")
        );
    }
}
