//! The rows of the editor's popups as data, with no drawing: the hover, the completion list, the
//! code action list, the signature help and the quick diff peek, cut into styled runs. The TUI's `*_view` builders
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
use crate::signature;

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

/// The peek's `-` rows from the index and `+` rows from the buffer (none for a deletion),
/// stopped at `PEEK_MAX_ROWS` + 1 so a huge hunk costs no more than a drawn one.
fn peek_rows(peek: &crate::app::Peek, rope: &Rope) -> (Vec<PeekRow>, bool) {
    use crate::buffer::pos;
    let mark = &peek.mark;
    let mut rows = Vec::new();
    for l in mark.removed.iter() {
        if rows.len() > PEEK_MAX_ROWS {
            break;
        }
        rows.push(PeekRow {
            added: false,
            text: printable(l),
        });
    }
    if rows.len() <= PEEK_MAX_ROWS && mark.removed_count > mark.removed.len() {
        rows.push(PeekRow {
            added: false,
            text: format!("… {} more", mark.removed_count - mark.removed.len()),
        });
    }
    if mark.kind != crate::git::HunkKind::Deleted {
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
    let more = rows.len() > PEEK_MAX_ROWS;
    rows.truncate(PEEK_MAX_ROWS);
    (rows, more)
}

/// The peek's title: the changed line counts.
fn peek_title(peek: &crate::app::Peek, added: usize) -> String {
    match (peek.mark.removed_count, added) {
        (0, n) => format!(" {n} line{} added", plural(n)),
        (n, 0) => format!(" {n} line{} deleted", plural(n)),
        (r, a) => format!(" {r} line{} changed to {a}", plural(r)),
    }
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

    let (mut rows, cut) = peek_rows(peek, rope);
    let added = if peek.mark.kind == crate::git::HunkKind::Deleted {
        0
    } else {
        peek.lines.len()
    };
    let title = peek_title(peek, added);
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
    let more = cut || rows.len() > shown;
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
fn runs<S: AsRef<str>>(parts: impl IntoIterator<Item = (S, Option<&'static str>)>) -> Vec<PopupRun> {
    let mut out: Vec<PopupRun> = Vec::new();
    for (text, key) in parts {
        let text = text.as_ref();
        match out.last_mut() {
            Some(last) if last.key == key => last.text.push_str(text),
            _ => out.push(PopupRun {
                text: text.to_string(),
                key,
            }),
        }
    }
    out
}

/// One hover line's parts from `range` as slices of its text, one per theme key, stopped at
/// `max` cells (the view's wrap width); `None` for the whole line (the GUI wraps to pixels).
fn hover_parts(
    line: &hover::Line,
    range: std::ops::Range<usize>,
    max: Option<usize>,
) -> Vec<(&str, Option<&'static str>)> {
    let mut used = 0;
    let mut spans = line.code.iter().peekable();
    let mut parts: Vec<(&str, Option<&'static str>)> = Vec::new();
    // The part being gathered: its start and key.
    let mut open: Option<(usize, Option<&'static str>)> = None;
    let mut end = range.start;
    for (off, g) in line.text[range.clone()].grapheme_indices(true) {
        let at = range.start + off;
        let w = g.width();
        if max.is_some_and(|max| used + w > max) {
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
        match open {
            Some((_, k)) if k == key => {}
            Some((start, k)) => {
                parts.push((&line.text[start..at], k));
                open = Some((at, key));
            }
            None => open = Some((at, key)),
        }
        end = at + g.len();
    }
    if let Some((start, k)) = open {
        parts.push((&line.text[start..end], k));
    }
    parts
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
        rows.push(HoverRow::Text(runs(hover_parts(line, row.range.clone(), Some(width)))));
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

/// A part of a line: its byte range and theme key.
type Seg = (std::ops::Range<usize>, Option<&'static str>);

const SIGNATURE_ACTIVE: &str = "editorHoverWidget.highlightForeground";
const SIGNATURE_COUNT: &str = "editorHoverWidget.source";

/// The shown signature as one line of text, with the key of each part: "1/3 " first when there
/// are several overloads (dimmed), the label with its active parameter in the highlight key.
fn signature_text(help: &signature::Help) -> (hover::Line, Vec<Seg>) {
    let label = &help.current().label;
    let prefix = if help.signatures.len() > 1 {
        format!("{}/{} ", help.active + 1, help.signatures.len())
    } else {
        String::new()
    };
    let n = prefix.len();
    let mut segs = Vec::new();
    if n > 0 {
        segs.push((0..n, Some(SIGNATURE_COUNT)));
    }
    match help.active_range() {
        Some(a) => {
            segs.push((n..n + a.start, None));
            segs.push((n + a.start..n + a.end, Some(SIGNATURE_ACTIVE)));
            segs.push((n + a.end..n + label.len(), None));
        }
        None => segs.push((n..n + label.len(), None)),
    }
    (hover::Line::text(format!("{prefix}{label}")), segs)
}

/// The runs of `text[range]` split at the parts `segs` name.
fn signature_runs(text: &str, range: std::ops::Range<usize>, segs: &[Seg]) -> Vec<PopupRun> {
    runs(segs.iter().filter_map(|(r, key)| {
        let (a, b) = (r.start.max(range.start), r.end.min(range.end));
        (a < b).then(|| (&text[a..b], *key))
    }))
}

/// The signature help for the anchor cell in the editor `area`: the signature (wrapped, the
/// active parameter highlighted) and below a rule its documentation, above the anchor when it
/// fits. `None` without room.
pub fn signature_view(help: &signature::Help, anchor: (u16, u16), area: Rect) -> Option<HoverView> {
    let (line, segs) = signature_text(help);
    let doc = help.doc_lines();
    let width = hover::width(&doc)
        .max(hover::width(std::slice::from_ref(&line)))
        .min(hover::MAX_WIDTH)
        .min(area.width.saturating_sub(4) as usize);
    if width == 0 {
        return None;
    }
    let mut rows: Vec<HoverRow> = hover::wrap(std::slice::from_ref(&line), width)
        .iter()
        .map(|r| HoverRow::Text(signature_runs(&line.text, r.range.clone(), &segs)))
        .collect();
    if !doc.is_empty() {
        rows.push(HoverRow::Rule);
        for row in hover::wrap(&doc, width) {
            let l = &doc[row.line];
            rows.push(if l.kind == Kind::Rule {
                HoverRow::Rule
            } else {
                HoverRow::Text(runs(hover_parts(l, row.range, Some(width))))
            });
        }
    }
    let all = rows.len();
    let height = all.min(hover::MAX_HEIGHT) as u16 + 2;
    let rect = place(area, anchor, width as u16 + 4, height, Side::Above)?;
    let inner = Rect::new(rect.x + 1, rect.y + 1, rect.width - 2, rect.height - 2);
    rows.truncate(inner.height as usize);
    Some(HoverView {
        rect,
        inner,
        chrome: HOVER,
        more_below: rows.len() < all,
        rows,
        link: None,
        more_above: false,
    })
}

/// The signature help's content for jed-gui: the label line, a rule and the documentation's
/// lines, in at most `hover::MAX_HEIGHT` wrapped rows (`rows_of` as for `hover_content`).
pub fn signature_content(help: &signature::Help, mut rows_of: impl FnMut(&str, bool) -> usize) -> HoverContent {
    let (label, segs) = signature_text(help);
    let mut lines = vec![HoverLine {
        rule: false,
        link: false,
        runs: signature_runs(&label.text, 0..label.text.len(), &segs),
    }];
    let mut total = rows_of(&label.text, false).max(1);
    let doc = help.doc_lines();
    if !doc.is_empty() {
        lines.push(HoverLine {
            rule: true,
            link: false,
            runs: Vec::new(),
        });
        total += 1;
    }
    for l in &doc {
        total += if l.kind == Kind::Rule {
            1
        } else {
            rows_of(&l.text, l.kind == Kind::Heading).max(1)
        };
        lines.push(HoverLine {
            rule: l.kind == Kind::Rule,
            link: false,
            runs: if l.kind == Kind::Rule {
                Vec::new()
            } else {
                runs(hover_parts(l, 0..l.text.len(), None))
            },
        });
    }
    let shown = total.min(hover::MAX_HEIGHT);
    HoverContent {
        chrome: HOVER,
        lines,
        skip: 0,
        rows: shown,
        more_above: false,
        more_below: shown < total,
    }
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
    let mut rows = Vec::new();
    for r in 0..shown {
        let Some(&index) = popup.shown.get(popup.top + r) else {
            break;
        };
        let room = (inner.width as usize).saturating_sub(2);
        let (row, _) = completion_row(
            popup,
            filter,
            rope,
            head,
            index,
            popup.top + r == popup.selected,
            Some(room),
        );
        rows.push(row);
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

/// A completion label's runs with the scored characters marked, clipped to `room` cells when
/// given (the view's), whole for the GUI (it wraps to pixels). Returns the runs and the cells
/// used (without the mark column).
fn completion_parts(label: &str, hits: &[u32], room: Option<usize>) -> (Vec<(String, Option<&'static str>)>, usize) {
    let label = clean(label);
    let mut x = 0;
    let mut chars = 0u32;
    let mut matched = hits.iter().peekable();
    let mut parts = Vec::new();
    for g in label.graphemes(true) {
        let w = g.width();
        if let Some(room) = room {
            // One cell is kept for the "…" when the label has to be cut.
            let reserve = usize::from(label.width() > room);
            if x + w + reserve > room {
                parts.push(("…".to_string(), None));
                x += 1;
                break;
            }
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
    (parts, x)
}

/// One completion item as a row; `room` is the view's label budget (the GUI's is `None`, its
/// box wrapping the text itself). Also returns the cells the label used.
fn completion_row(
    popup: &completion::Popup,
    filter: &mut Filter,
    rope: &Rope,
    head: ByteIdx,
    index: usize,
    selected: bool,
    room: Option<usize>,
) -> (ListRow, usize) {
    let item = &popup.items[index];
    let (icon, key) = completion::icon(item.kind);
    let query = popup.item_query(rope, head, item).unwrap_or_default();
    let mut hits = Vec::new();
    filter.score(&query, &item.label, Some(&mut hits));
    let (parts, used) = completion_parts(&item.label, &hits, room);
    let detail = item.detail.as_deref().filter(|_| selected).and_then(|d| {
        let d = clean(d);
        match room {
            Some(room) => {
                let room = room.saturating_sub(used + 2);
                (room >= 4).then(|| PopupRun {
                    text: cut(&d, room),
                    key: Some("editorSuggestWidget.detail"),
                })
            }
            None => Some(PopupRun {
                text: d,
                key: Some("editorSuggestWidget.detail"),
            }),
        }
    });
    let row = ListRow {
        selected,
        mark: Some(PopupRun {
            text: icon.to_string(),
            key: Some(key),
        }),
        runs: runs(parts),
        detail,
    };
    (row, used)
}

/// A row's text after the mark: the title, and a disabled action's reason.
fn action_label(a: &Action) -> String {
    match &a.disabled {
        Some(reason) => format!("{}  ({})", clean(&a.title), clean(reason)),
        None => clean(&a.title),
    }
}

/// One code action as a row; `room` is the view's text budget (the GUI's is `None`, its box
/// wrapping the text itself).
fn action_row(action: &Action, selected: bool, room: Option<usize>) -> ListRow {
    let key = action
        .disabled
        .is_some()
        .then_some("editorActionList.disabledForeground");
    let text = action_label(action);
    ListRow {
        selected,
        mark: action.preferred.then(|| PopupRun {
            text: "★".to_string(),
            key: Some("editorActionList.preferred"),
        }),
        runs: vec![PopupRun {
            text: match room {
                Some(room) => cut(&text, room),
                None => text,
            },
            key,
        }],
        detail: None,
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
        let room = (inner.width as usize).saturating_sub(2);
        rows.push(action_row(action, index == popup.selected, Some(room)));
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

/// The hover's content in the rows it shows: the frontend wraps each line to the width it gives
/// the box, and `hover_content` scrolls by those wrapped rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverContent {
    pub chrome: Chrome,
    /// The lines with a row in the shown rows, in order (the first may begin above them).
    pub lines: Vec<HoverLine>,
    /// The first line's wrapped rows scrolled off above the shown rows.
    pub skip: usize,
    /// How many wrapped rows are shown (at most `hover::MAX_HEIGHT`).
    pub rows: usize,
    pub more_above: bool,
    pub more_below: bool,
}

/// The hover's content in the rows shown, fitting the popup's scroll to the wrapped rows:
/// `rows_of(text, heading)` is how many rows the frontend wraps a line's text into (a rule is
/// one row). Runs are built only for the lines shown.
pub fn hover_content(popup: &mut hover::Popup, mut rows_of: impl FnMut(&str, bool) -> usize) -> HoverContent {
    let counts: Vec<usize> = popup
        .lines
        .iter()
        .map(|l| match l.kind {
            Kind::Rule => 1,
            kind => rows_of(&l.text, kind == Kind::Heading).max(1),
        })
        .collect();
    let total: usize = counts.iter().sum();
    let shown = total.min(hover::MAX_HEIGHT);
    popup.fit(total, shown);
    let (top, end) = (popup.top, popup.top + shown);
    let mut lines = Vec::new();
    let mut skip = 0;
    let mut row = 0;
    for (line, n) in popup.lines.iter().zip(&counts) {
        if row >= end {
            break;
        }
        if row + n > top {
            if lines.is_empty() {
                skip = top - row;
            }
            lines.push(HoverLine {
                rule: line.kind == Kind::Rule,
                link: line.kind == Kind::Link,
                runs: if line.kind == Kind::Rule {
                    Vec::new()
                } else {
                    runs(hover_parts(line, 0..line.text.len(), None))
                },
            });
        }
        row += n;
    }
    HoverContent {
        chrome: HOVER,
        lines,
        skip,
        rows: shown,
        more_above: top > 0,
        more_below: end < total,
    }
}

/// A list popup's content (completion, code actions): its rows, the first shown and whether
/// rows are cut above / below.
#[derive(Debug, Clone, PartialEq)]
pub struct ListContent {
    pub chrome: Chrome,
    /// The fraction of a row the first is scrolled up (a pixel wheel, `App::list_frac`); `rows`
    /// has one more while it is above 0.
    pub frac: f32,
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
    frac: f32,
) -> Option<ListContent> {
    if popup.shown.is_empty() {
        return None;
    }
    let count = popup.shown.len().min(completion::MAX_ROWS);
    popup.fit(count);
    // Partly scrolled: one more row below, the offset counting only while the list scrolls.
    let frac = if frac > 0.0 && popup.shown.len() > count {
        frac
    } else {
        0.0
    };
    let mut rows = Vec::new();
    for r in 0..count + usize::from(frac > 0.0) {
        let Some(&index) = popup.shown.get(popup.top + r) else {
            break;
        };
        let (row, _) = completion_row(popup, filter, rope, head, index, popup.top + r == popup.selected, None);
        rows.push(row);
    }
    Some(ListContent {
        chrome: SUGGEST,
        frac,
        rows,
        top: popup.top,
        more_above: popup.top > 0,
        more_below: popup.top + count + usize::from(frac > 0.0) < popup.shown.len(),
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
        rows.push(action_row(action, index == popup.selected, None));
    }
    Some(ListContent {
        chrome: ACTIONS,
        frac: 0.0,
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
    let added = if peek.mark.kind == crate::git::HunkKind::Deleted {
        0
    } else {
        peek.lines.len()
    };
    let title = peek_title(peek, added);
    let (rows, more) = peek_rows(peek, rope);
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
