//! The rows of the editor's popups as data, with no drawing: the hover, the completion list, the
//! code action list and the quick diff peek, cut into styled runs. The TUI's `*_view` builders
//! place them (`popup_place`) around the anchor cell in a group's editor area and clip them to
//! cells; `ui::hover` / `ui::completion` / `ui::code_action` paint them. The `*_content` builders
//! give the same rows unwrapped with their model anchor for jed-gui (`App::fill_popups`,
//! `app/gui_popups.rs`), which sizes and places the pixel boxes itself. A run's `key` is a theme
//! key patched over the row's style (`None`: the row's own).

use ratatui::layout::Rect;
use ropey::Rope;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::buffer::pos::ByteIdx;
use crate::code_action::{self, Action};
use crate::completion::{self, Filter};
use crate::hover::{self, Kind};
use crate::popup_place::{Side, place};

/// Some text in one style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopupRun {
    pub text: String,
    pub key: Option<&'static str>,
}

/// A popup's theme keys: the box's fill and text, its border, and a selected row's background.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chrome {
    pub background: &'static str,
    pub foreground: &'static str,
    pub border: &'static str,
    pub selected: Option<&'static str>,
}

/// The hover's chrome (also the tab tooltip's).
pub const HOVER: Chrome = Chrome {
    background: "editorHoverWidget.background",
    foreground: "editorHoverWidget.foreground",
    border: "editorHoverWidget.border",
    selected: None,
};
const SUGGEST: Chrome = Chrome {
    background: "editorSuggestWidget.background",
    foreground: "editorSuggestWidget.foreground",
    border: "editorSuggestWidget.border",
    selected: Some("editorSuggestWidget.selectedBackground"),
};
const ACTIONS: Chrome = Chrome {
    background: "editorActionList.background",
    foreground: "editorActionList.foreground",
    border: "editorActionList.border",
    selected: Some("editorActionList.focusBackground"),
};

/// One row of the hover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoverRow {
    /// A line across the box, joined to its side borders.
    Rule,
    /// Text from the second column inside the border.
    Text(Vec<PopupRun>),
}

/// The hover popup: its box and the rows shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverView {
    /// The box with its border, and the inside.
    pub rect: Rect,
    pub inner: Rect,
    pub chrome: Chrome,
    pub rows: Vec<HoverRow>,
    /// Which of `rows` is the "Quick Fix…" link.
    pub link: Option<usize>,
    /// More rows above / below the ones shown ("…" in the border).
    pub more_above: bool,
    pub more_below: bool,
}

/// One line of the gutter peek: a removed (`-`) or an added (`+`) line of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeekRow {
    pub added: bool,
    /// The line, tabs as spaces, control characters blanked (a preview, not the editor's text).
    pub text: String,
}

/// The gutter's quick diff peek: its box, title row with the two buttons, and the rows shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeekView {
    pub rect: Rect,
    pub inner: Rect,
    pub chrome: Chrome,
    /// What changed ("2 lines changed to 3").
    pub title: String,
    /// The ` Stage Change ` and ` × ` buttons (cells in the title row).
    pub stage: Rect,
    pub close: Rect,
    /// The rows below the title, as many as fit.
    pub rows: Vec<PeekRow>,
    /// Rows were cut ("…" in the bottom border).
    pub more: bool,
}

pub const PEEK_STAGE: &str = " Stage Change ";
pub const PEEK_CLOSE: &str = " × ";
const PEEK_MAX_WIDTH: u16 = 100;
const PEEK_MAX_ROWS: usize = 12;

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// Tabs as four spaces, other control characters as spaces.
fn printable(text: &str) -> String {
    text.chars()
        .flat_map(|c| match c {
            '\t' => "    ".chars().collect::<Vec<_>>(),
            c if c.is_control() => vec![' '],
            c => vec![c],
        })
        .collect()
}

/// The peek of `peek` for the view of its buffer: below the change's last line, above its first
/// when there is no room below, in `area` (its group's editor) as wide as `text` (up to 100
/// cells); `None` when the change isn't on screen.
pub fn peek_view(
    peek: &crate::app::Peek,
    rope: &Rope,
    view: &mut crate::view::View,
    (text, area): (Rect, Rect),
    tab_width: usize,
) -> Option<PeekView> {
    use crate::buffer::pos;
    let last = peek.lines.end.saturating_sub(1).min(pos::line_count(rope) - 1);
    let (_, y) = crate::popup_place::cell_of(rope, view, text, pos::line_start(rope, last), tab_width)?;

    // `-` lines from the index, `+` lines from the buffer (not for a deletion).
    let mark = &peek.mark;
    let mut rows: Vec<PeekRow> = mark
        .removed
        .iter()
        .map(|l| PeekRow {
            added: false,
            text: printable(l),
        })
        .collect();
    if mark.removed_count > mark.removed.len() {
        rows.push(PeekRow {
            added: false,
            text: format!("… {} more", mark.removed_count - mark.removed.len()),
        });
    }
    let deleted = mark.kind == crate::git::HunkKind::Deleted;
    if !deleted {
        for line in peek.lines.clone() {
            if line >= pos::line_count(rope) || rows.len() > PEEK_MAX_ROWS {
                break;
            }
            rows.push(PeekRow {
                added: true,
                text: printable(&pos::line_text(rope, line).to_string()),
            });
        }
    }
    let added = if deleted { 0 } else { peek.lines.len() };
    let title = match (mark.removed_count, added) {
        (0, n) => format!(" {n} line{} added", plural(n)),
        (n, 0) => format!(" {n} line{} deleted", plural(n)),
        (r, a) => format!(" {r} line{} changed to {a}", plural(r)),
    };

    let width = text.width.min(PEEK_MAX_WIDTH);
    let height = (rows.len().min(PEEK_MAX_ROWS) + 3) as u16;
    // Below the change's last line if it fits, else above its first (on screen or not).
    let below = (area.y + area.height).saturating_sub(y + 1);
    let rect = if below >= height {
        place(area, (text.x, y), width, height, Side::Below)?
    } else {
        let top = view.top_line();
        let first = peek.lines.start.max(top) - top;
        let y_first = text.y + (first as u16).min(y - text.y);
        place(area, (text.x, y_first), width, height, Side::Above)?
    };
    let inner = Rect::new(rect.x + 1, rect.y + 1, rect.width - 2, rect.height - 2);
    let close_w = (PEEK_CLOSE.width() as u16).min(inner.width);
    let close = Rect::new(inner.x + inner.width - close_w, inner.y, close_w, 1);
    let stage_x = close.x.saturating_sub(PEEK_STAGE.width() as u16 + 1).max(inner.x);
    let stage_w = (PEEK_STAGE.width() as u16).min(close.x.saturating_sub(inner.x));
    let stage = Rect::new(stage_x, inner.y, stage_w, 1);
    let shown = usize::from(inner.height).saturating_sub(1);
    let more = rows.len() > shown;
    rows.truncate(shown);
    Some(PeekView {
        rect,
        inner,
        chrome: HOVER,
        title,
        stage,
        close,
        rows,
        more,
    })
}

/// One row of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRow {
    pub selected: bool,
    /// In the first column (a kind's icon, the preferred mark).
    pub mark: Option<PopupRun>,
    /// From the third column.
    pub runs: Vec<PopupRun>,
    /// Right-aligned, ending at the inside's right edge.
    pub detail: Option<PopupRun>,
}

/// A list popup (completion, code actions): its box and the rows shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListView {
    pub rect: Rect,
    pub inner: Rect,
    pub chrome: Chrome,
    pub rows: Vec<ListRow>,
    /// The index in the whole list of `rows[0]`.
    pub top: usize,
    pub more_above: bool,
    pub more_below: bool,
}

/// The runs of `parts` (text, key) with neighbours of one key joined.
fn runs(parts: impl IntoIterator<Item = (String, Option<&'static str>)>) -> Vec<PopupRun> {
    let mut out: Vec<PopupRun> = Vec::new();
    for (text, key) in parts {
        match out.last_mut() {
            Some(last) if last.key == key => last.text.push_str(&text),
            _ => out.push(PopupRun { text, key }),
        }
    }
    out
}

/// The hover for the anchor cell in the editor `area`; fits `popup` to it (`top`, `link_row`
/// in screen rows). `None` without room.
pub fn hover_view(popup: &mut hover::Popup, anchor: (u16, u16), area: Rect) -> Option<HoverView> {
    // Border and a column of padding on each side.
    let width = hover::width(&popup.lines)
        .min(hover::MAX_WIDTH)
        .min(area.width.saturating_sub(4) as usize);
    if width == 0 {
        return None;
    }
    let all = hover::wrap(&popup.lines, width);
    let height = all.len().min(hover::MAX_HEIGHT) as u16 + 2;
    let rect = place(area, anchor, width as u16 + 4, height, Side::Above)?;
    let inner = Rect::new(rect.x + 1, rect.y + 1, rect.width - 2, rect.height - 2);
    let shown = inner.height as usize;
    popup.fit(all.len(), shown);
    popup.link_row = None;
    let mut link = None;
    let mut rows = Vec::new();
    for (r, row) in all.iter().skip(popup.top).take(shown).enumerate() {
        let line = &popup.lines[row.line];
        if line.kind == Kind::Rule {
            rows.push(HoverRow::Rule);
            continue;
        }
        if line.kind == Kind::Link {
            popup.link_row = Some(inner.y + r as u16);
            link = Some(r);
        }
        let mut used = 0;
        let mut spans = line.code.iter().peekable();
        let mut parts = Vec::new();
        for (off, g) in line.text[row.range.clone()].grapheme_indices(true) {
            let at = row.range.start + off;
            let w = g.width();
            if used + w > width {
                break;
            }
            while spans.peek().is_some_and(|s| s.end <= at) {
                spans.next();
            }
            let key = match line.kind {
                Kind::Code => Some("textPreformat.foreground"),
                Kind::Diagnostic(severity) if at == 0 => Some(severity.icon_key()),
                Kind::Source => Some("editorHoverWidget.source"),
                Kind::Link => Some("textLink.foreground"),
                _ if spans.peek().is_some_and(|s| s.start <= at) => Some("textPreformat.foreground"),
                Kind::Heading => Some("editorHoverWidget.heading"),
                _ => None,
            };
            used += w;
            parts.push((g.to_string(), key));
        }
        rows.push(HoverRow::Text(runs(parts)));
    }
    Some(HoverView {
        rect,
        inner,
        chrome: HOVER,
        rows,
        link,
        more_above: popup.top > 0,
        more_below: popup.top + shown < all.len(),
    })
}

/// One line, control chars as spaces.
fn clean(s: &str) -> String {
    let line = s.lines().next().unwrap_or("");
    line.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// `d` cut to `room` cells with a trailing "…" when it doesn't fit.
fn cut(d: &str, room: usize) -> String {
    if d.width() <= room {
        return d.to_string();
    }
    let mut t = String::new();
    let mut w = 0;
    for g in d.graphemes(true) {
        if w + g.width() + 1 > room {
            break;
        }
        w += g.width();
        t.push_str(g);
    }
    t.push('…');
    t
}

/// The completion list below (above, without room) its word's anchor cell in the editor
/// `area`; fits `popup` to it. `None` without room or items.
pub fn completion_view(
    popup: &mut completion::Popup,
    filter: &mut Filter,
    rope: &Rope,
    head: ByteIdx,
    (ax, ay): (u16, u16),
    area: Rect,
) -> Option<ListView> {
    if popup.shown.is_empty() {
        return None;
    }
    let label_w = popup
        .shown
        .iter()
        .map(|&i| popup.items[i].label.width())
        .max()
        .unwrap_or(0);
    let detail_w = popup
        .shown
        .iter()
        .filter_map(|&i| popup.items[i].detail.as_deref())
        .map(|d| clean(d).width())
        .max()
        .unwrap_or(0)
        .min(30);
    let mut content = 2 + label_w.min(completion::MAX_WIDTH);
    if detail_w > 0 {
        content += 2 + detail_w;
    }
    let content = content
        .min(completion::MAX_WIDTH)
        .min(area.width.saturating_sub(2) as usize);
    if content < 4 {
        return None;
    }
    let count = popup.shown.len().min(completion::MAX_ROWS) as u16;
    // The labels start under the word: border and icon column to its left.
    let x = ax.saturating_sub(3).max(area.x);
    let rect = place(area, (x, ay), content as u16 + 2, count + 2, Side::Below)?;
    let inner = Rect::new(rect.x + 1, rect.y + 1, rect.width - 2, rect.height - 2);
    let shown = inner.height as usize;
    popup.fit(shown);
    let mut hits = Vec::new();
    let mut rows = Vec::new();
    for r in 0..shown {
        let Some(&index) = popup.shown.get(popup.top + r) else {
            break;
        };
        let item = &popup.items[index];
        let selected = popup.top + r == popup.selected;
        let (icon, key) = completion::icon(item.kind);
        let query = popup.item_query(rope, head, item).unwrap_or_default();
        filter.score(&query, &item.label, Some(&mut hits));
        let end = inner.width as usize;
        let mut x = 2;
        let mut chars = 0u32;
        let mut matched = hits.iter().peekable();
        let label = clean(&item.label);
        let label_fits = label.width() <= end.saturating_sub(x);
        let mut parts = Vec::new();
        for g in label.graphemes(true) {
            let w = g.width();
            let room = if label_fits { end } else { end.saturating_sub(1) };
            if x + w > room {
                parts.push(("…".to_string(), None));
                x += 1;
                break;
            }
            while matched.peek().is_some_and(|&&h| h < chars) {
                matched.next();
            }
            let key = matched
                .peek()
                .is_some_and(|&&h| h == chars)
                .then_some("editorSuggestWidget.highlightForeground");
            if w > 0 {
                parts.push((g.to_string(), key));
            }
            x += w;
            chars += g.chars().count() as u32;
        }
        let mut detail = None;
        if selected && let Some(d) = item.detail.as_deref() {
            let d = clean(d);
            let room = end.saturating_sub(x + 2);
            if room >= 4 {
                detail = Some(PopupRun {
                    text: cut(&d, room),
                    key: Some("editorSuggestWidget.detail"),
                });
            }
        }
        rows.push(ListRow {
            selected,
            mark: Some(PopupRun {
                text: icon.to_string(),
                key: Some(key),
            }),
            runs: runs(parts),
            detail,
        });
    }
    Some(ListView {
        rect,
        inner,
        chrome: SUGGEST,
        rows,
        top: popup.top,
        more_above: popup.top > 0,
        more_below: popup.top + shown < popup.shown.len(),
    })
}

/// A row's text after the mark: the title, and a disabled action's reason.
fn action_label(a: &Action) -> String {
    match &a.disabled {
        Some(reason) => format!("{}  ({})", clean(&a.title), clean(reason)),
        None => clean(&a.title),
    }
}

/// The code action list below (above, without room) the anchor cell in the editor `area`; fits
/// `popup` to it. `None` without room.
pub fn code_actions_view(popup: &mut code_action::Popup, (ax, ay): (u16, u16), area: Rect) -> Option<ListView> {
    let labels: Vec<String> = popup.actions.iter().map(action_label).collect();
    let widest = labels.iter().map(|l| l.width()).max().unwrap_or(0);
    let content = (2 + widest)
        .min(code_action::MAX_WIDTH)
        .min(area.width.saturating_sub(2) as usize);
    if content < 4 {
        return None;
    }
    let count = popup.actions.len().min(code_action::MAX_ROWS) as u16;
    let rect = place(
        area,
        (ax.saturating_sub(1).max(area.x), ay),
        content as u16 + 2,
        count + 2,
        Side::Below,
    )?;
    let inner = Rect::new(rect.x + 1, rect.y + 1, rect.width - 2, rect.height - 2);
    let shown = inner.height as usize;
    popup.fit(shown);
    let mut rows = Vec::new();
    for r in 0..shown {
        let index = popup.top + r;
        let Some(action) = popup.actions.get(index) else {
            break;
        };
        let key = action
            .disabled
            .is_some()
            .then_some("editorActionList.disabledForeground");
        let end = inner.width as usize;
        let text = &labels[index];
        let fits = text.width() <= end.saturating_sub(2);
        let mut x = 2;
        let mut shown_text = String::new();
        for g in text.graphemes(true) {
            let w = g.width();
            let room = if fits { end } else { end.saturating_sub(1) };
            if x + w > room {
                shown_text.push('…');
                break;
            }
            shown_text.push_str(g);
            x += w;
        }
        rows.push(ListRow {
            selected: index == popup.selected,
            mark: action.preferred.then(|| PopupRun {
                text: "★".to_string(),
                key: Some("editorActionList.preferred"),
            }),
            runs: vec![PopupRun { text: shown_text, key }],
            detail: None,
        });
    }
    Some(ListView {
        rect,
        inner,
        chrome: ACTIONS,
        rows,
        top: popup.top,
        more_above: popup.top > 0,
        more_below: popup.top + shown < popup.actions.len(),
    })
}

/// One logical hover line (unwrapped): a rule, or runs of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverLine {
    pub rule: bool,
    /// The "Quick Fix…" link line.
    pub link: bool,
    pub runs: Vec<PopupRun>,
}

/// The hover's content, unwrapped: the frontend wraps it to the width it gives the box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverContent {
    pub chrome: Chrome,
    pub lines: Vec<HoverLine>,
    /// The link line's index.
    pub link: Option<usize>,
    /// The first line shown (the wheel scrolls a long one).
    pub top: usize,
    pub more_above: bool,
    pub more_below: bool,
}

/// The hover's lines as unwrapped runs, the theme keys already chosen; fits the popup's scroll
/// to the lines (one line a row, the GUI wraps at its pixel width).
pub fn hover_content(popup: &mut hover::Popup) -> HoverContent {
    let mut lines = Vec::new();
    let mut link = None;
    for (i, line) in popup.lines.iter().enumerate() {
        if line.kind == Kind::Rule {
            lines.push(HoverLine {
                rule: true,
                link: false,
                runs: Vec::new(),
            });
            continue;
        }
        let is_link = line.kind == Kind::Link;
        if is_link {
            link = Some(i);
        }
        let mut spans = line.code.iter().peekable();
        let mut parts = Vec::new();
        for (at, g) in line.text.grapheme_indices(true) {
            while spans.peek().is_some_and(|s| s.end <= at) {
                spans.next();
            }
            let key = match line.kind {
                Kind::Code => Some("textPreformat.foreground"),
                Kind::Diagnostic(severity) if at == 0 => Some(severity.icon_key()),
                Kind::Source => Some("editorHoverWidget.source"),
                Kind::Link => Some("textLink.foreground"),
                _ if spans.peek().is_some_and(|s| s.start <= at) => Some("textPreformat.foreground"),
                Kind::Heading => Some("editorHoverWidget.heading"),
                _ => None,
            };
            parts.push((g.to_string(), key));
        }
        lines.push(HoverLine {
            rule: false,
            link: is_link,
            runs: runs(parts),
        });
    }
    let shown = lines.len().min(hover::MAX_HEIGHT);
    popup.fit(lines.len(), shown);
    HoverContent {
        chrome: HOVER,
        lines,
        link,
        top: popup.top,
        more_above: popup.top > 0,
        more_below: popup.top + shown < popup.rows,
    }
}

/// A list popup's content (completion, code actions): its rows, the first shown and whether
/// rows are cut above / below.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListContent {
    pub chrome: Chrome,
    pub rows: Vec<ListRow>,
    pub top: usize,
    pub more_above: bool,
    pub more_below: bool,
}

/// The completion list's content, fitted to the rows it shows at most.
pub fn completion_content(
    popup: &mut completion::Popup,
    filter: &mut Filter,
    rope: &Rope,
    head: ByteIdx,
) -> Option<ListContent> {
    if popup.shown.is_empty() {
        return None;
    }
    let count = popup.shown.len().min(completion::MAX_ROWS);
    popup.fit(count);
    let mut hits = Vec::new();
    let mut rows = Vec::new();
    for r in 0..count {
        let Some(&index) = popup.shown.get(popup.top + r) else {
            break;
        };
        let item = &popup.items[index];
        let selected = popup.top + r == popup.selected;
        let (icon, key) = completion::icon(item.kind);
        let query = popup.item_query(rope, head, item).unwrap_or_default();
        filter.score(&query, &item.label, Some(&mut hits));
        let mut chars = 0u32;
        let mut matched = hits.iter().peekable();
        let mut parts = Vec::new();
        for g in clean(&item.label).graphemes(true) {
            while matched.peek().is_some_and(|&&h| h < chars) {
                matched.next();
            }
            let key = matched
                .peek()
                .is_some_and(|&&h| h == chars)
                .then_some("editorSuggestWidget.highlightForeground");
            if g.width() > 0 {
                parts.push((g.to_string(), key));
            }
            chars += g.chars().count() as u32;
        }
        let detail = item.detail.as_deref().filter(|_| selected).map(|d| PopupRun {
            text: clean(d),
            key: Some("editorSuggestWidget.detail"),
        });
        rows.push(ListRow {
            selected,
            mark: Some(PopupRun {
                text: icon.to_string(),
                key: Some(key),
            }),
            runs: runs(parts),
            detail,
        });
    }
    Some(ListContent {
        chrome: SUGGEST,
        rows,
        top: popup.top,
        more_above: popup.top > 0,
        more_below: popup.top + count < popup.shown.len(),
    })
}

/// The code action list's content, fitted to the rows it shows at most.
pub fn code_actions_content(popup: &mut code_action::Popup) -> Option<ListContent> {
    // An empty list would still take a border and a row as a cell box, so the TUI draws none.
    if popup.actions.is_empty() {
        return None;
    }
    let count = popup.actions.len().min(code_action::MAX_ROWS);
    popup.fit(count);
    let mut rows = Vec::new();
    for r in 0..count {
        let index = popup.top + r;
        let Some(action) = popup.actions.get(index) else {
            break;
        };
        let key = action
            .disabled
            .is_some()
            .then_some("editorActionList.disabledForeground");
        rows.push(ListRow {
            selected: index == popup.selected,
            mark: action.preferred.then(|| PopupRun {
                text: "★".to_string(),
                key: Some("editorActionList.preferred"),
            }),
            runs: vec![PopupRun {
                text: action_label(action),
                key,
            }],
            detail: None,
        });
    }
    Some(ListContent {
        chrome: ACTIONS,
        rows,
        top: popup.top,
        more_above: popup.top > 0,
        more_below: popup.top + count < popup.actions.len(),
    })
}

/// The gutter peek's content: its title and its removed / added rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeekContent {
    pub chrome: Chrome,
    pub title: String,
    pub rows: Vec<PeekRow>,
    /// Rows were cut (there are more than `PEEK_MAX_ROWS`).
    pub more: bool,
}

/// The peek's content for its buffer's text, with no placement.
pub fn peek_content(peek: &crate::app::Peek, rope: &Rope) -> PeekContent {
    use crate::buffer::pos;
    let mark = &peek.mark;
    let mut rows: Vec<PeekRow> = mark
        .removed
        .iter()
        .map(|l| PeekRow {
            added: false,
            text: printable(l),
        })
        .collect();
    if mark.removed_count > mark.removed.len() {
        rows.push(PeekRow {
            added: false,
            text: format!("… {} more", mark.removed_count - mark.removed.len()),
        });
    }
    let deleted = mark.kind == crate::git::HunkKind::Deleted;
    if !deleted {
        for line in peek.lines.clone() {
            if line >= pos::line_count(rope) {
                break;
            }
            rows.push(PeekRow {
                added: true,
                text: printable(&pos::line_text(rope, line).to_string()),
            });
        }
    }
    let added = if deleted { 0 } else { peek.lines.len() };
    let title = match (mark.removed_count, added) {
        (0, n) => format!(" {n} line{} added", plural(n)),
        (n, 0) => format!(" {n} line{} deleted", plural(n)),
        (r, a) => format!(" {r} line{} changed to {a}", plural(r)),
    };
    let more = rows.len() > PEEK_MAX_ROWS;
    rows.truncate(PEEK_MAX_ROWS);
    PeekContent {
        chrome: HOVER,
        title,
        rows,
        more,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hover::Line;

    fn popup(lines: Vec<Line>) -> hover::Popup {
        hover::Popup {
            group: crate::layout::GroupId::default(),
            buffer: Default::default(),
            revision: 0,
            scroll: (0, 0, 0),
            anchor: ByteIdx(0),
            range: (ByteIdx(0), ByteIdx(0)),
            lines,
            fixes_at: 0,
            diagnostics: None,
            link_row: None,
            mouse: false,
            top: 0,
            rows: 0,
            shown: 0,
        }
    }

    fn line(kind: Kind, text: &str, code: Vec<std::ops::Range<usize>>) -> Line {
        Line {
            text: text.into(),
            kind,
            code,
        }
    }

    /// Rules, code spans and the link row become rows and runs; the box goes above the anchor and
    /// a popup too tall for the room is cut and marks the rows below.
    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn hover_rows_are_runs_keyed_by_theme() {
        let mut p = popup(vec![
            line(Kind::Text, "see x here", vec![4..5]),
            line(Kind::Rule, "", vec![]),
            line(Kind::Link, "Quick Fix…", vec![]),
        ]);
        let v = hover_view(&mut p, (10, 10), Rect::new(0, 0, 80, 20)).unwrap();
        assert_eq!(v.rect.y + v.rect.height, 10, "above the anchor's row");
        let code = Some("textPreformat.foreground");
        let HoverRow::Text(first) = &v.rows[0] else {
            panic!("text")
        };
        assert_eq!(
            first.iter().map(|r| (r.text.as_str(), r.key)).collect::<Vec<_>>(),
            [("see ", None), ("x", code), (" here", None)]
        );
        assert_eq!(v.rows[1], HoverRow::Rule);
        assert_eq!((v.link, p.link_row), (Some(2), Some(v.inner.y + 2)));

        let many = (0..40).map(|i| line(Kind::Text, &format!("row {i}"), vec![])).collect();
        let mut p = popup(many);
        let v = hover_view(&mut p, (10, 10), Rect::new(0, 0, 80, 40)).unwrap();
        assert_eq!(
            (v.rows.len(), v.more_above, v.more_below),
            (hover::MAX_HEIGHT, false, true)
        );
        p.scroll_by(5);
        let v = hover_view(&mut p, (10, 10), Rect::new(0, 0, 80, 40)).unwrap();
        assert!(v.more_above && matches!(&v.rows[0], HoverRow::Text(r) if r[0].text == "row 5"));
    }
}
