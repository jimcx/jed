//! The palette, the cheat sheet and the Keyboard Shortcuts view as content, with no drawing or
//! placement: the visible rows with their runs and columns, the fields and the scroll.
//! `ui::palette`, `ui::cheatsheet` and `ui::keys` paint them in cells with this module's geometry
//! helpers (their output is unchanged); jed-gui sizes and places its own pixel boxes from
//! `App::palette_view` and the others in `app/gui_overlays.rs`.

use ratatui::layout::Rect;
use unicode_width::UnicodeWidthStr;

use crate::cheatsheet::{COLUMN_GAP, Column, Line};
use crate::explorer_rows::FieldText;
use crate::keys::KeysView;
use crate::palette::{Mode, Palette};
use crate::search_rows::field_text;

/// Palette list rows shown at once.
pub const PALETTE_ROWS: u16 = 14;

/// The cheat sheet's and the Keyboard Shortcuts view's titles (each frontend frames them its
/// own way), the latter's search prompt and its fixed texts.
pub const CHEAT_TITLE: &str = "Keyboard Cheat Sheet";
pub const KEYS_TITLE: &str = "Keyboard Shortcuts";
pub const KEYS_PROMPT: &str = "Search keybindings: ";
pub const KEYS_EMPTY: &str = "No matching keybindings";
const KEYS_RECORD_HINT: &str = "Press key combination…";
const KEYS_PLACEHOLDER: &str = "type to filter by name or key";

/// The Keyboard Shortcuts view's search text after the prompt: the record hint, the placeholder
/// or the query, and whether it is a hint (drawn dim) rather than the query.
pub fn keys_search(query: &str, record: bool) -> (&str, bool) {
    if record {
        (KEYS_RECORD_HINT, true)
    } else if query.is_empty() {
        (KEYS_PLACEHOLDER, true)
    } else {
        (query, false)
    }
}

/// A run of a label: the chars at the palette's match hits are `hit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelRun {
    pub text: String,
    pub hit: bool,
}

/// `text` as runs, the chars at `hits` (sorted char indices) marked.
pub fn runs(text: &str, hits: &[usize]) -> Vec<LabelRun> {
    let mut out = Vec::new();
    let mut run = String::new();
    let mut run_hit = false;
    let mut next = hits.iter().peekable();
    for (i, c) in text.chars().enumerate() {
        let is_hit = next.peek() == Some(&&i);
        if is_hit {
            next.next();
        }
        if is_hit != run_hit && !run.is_empty() {
            out.push(LabelRun {
                text: std::mem::take(&mut run),
                hit: run_hit,
            });
        }
        run_hit = is_hit;
        run.push(c);
    }
    if !run.is_empty() {
        out.push(LabelRun {
            text: run,
            hit: run_hit,
        });
    }
    out
}

/// The input's placeholder while it is empty.
pub fn palette_placeholder(p: &Palette) -> &'static str {
    if !p.field.text.is_empty() {
        return "";
    }
    match p.mode() {
        Mode::Files => "Search files by name (> for commands, : for a line)",
        Mode::LogLevel => "Log level or filter",
        Mode::History => "Pick an entry (type to filter by time or size)",
        Mode::Tasks => "Select the task to run",
        Mode::Environment => "Select the environment for tasks",
        Mode::Recent => "Select a workspace to open (type to filter)",
        Mode::Logs => "Select a log to open",
        _ => "",
    }
}

/// The palette's box at the top centre of `area` (borders, the input, the hint row, then up to
/// `PALETTE_ROWS` list rows) and the list rows it has room for.
pub fn palette_rect(area: Rect, hint: bool, rows: usize) -> (Rect, u16) {
    let width = (area.width * 3 / 5).clamp(60.min(area.width), area.width);
    let hint_rows = u16::from(hint);
    let room = area.height.saturating_sub(3 + hint_rows + 1);
    let list_cap = room.min(PALETTE_ROWS);
    let shown = (rows as u16).min(list_cap);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + 1.min(area.height),
        width,
        height: (3 + hint_rows + shown).min(area.height),
    };
    (rect, list_cap)
}

/// One visible list row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteRowView {
    /// Index into the palette's rows (what a press accepts).
    pub index: usize,
    pub label: Vec<LabelRun>,
    pub detail: Vec<LabelRun>,
    pub keys: Option<String>,
    /// A kind icon before the label and its theme key (a symbol's).
    pub icon: Option<(char, &'static str)>,
    pub selected: bool,
}

/// The open palette as content: its input, hint and the visible rows (from its scroll). The
/// frontend sizes and places the box itself.
#[derive(Debug, Clone, PartialEq)]
pub struct PaletteView {
    pub field: FieldText,
    pub placeholder: &'static str,
    pub hint: Option<String>,
    /// The fraction of a row the first one is scrolled up (a pixel wheel, `App::list_frac`); with
    /// it `rows` has one more.
    pub frac: f32,
    pub rows: Vec<PaletteRowView>,
}

/// The palette's content with room for `max_rows` list rows, its list fitted (the scroll clamped,
/// the page size set), with one more row when the first is scrolled up by `frac` of a row.
pub fn palette_view(p: &mut Palette, max_rows: u16, frac: f32) -> PaletteView {
    p.fit(max_rows);
    let rows = p
        .rows
        .iter()
        .enumerate()
        .skip(p.scroll)
        .take(usize::from(max_rows) + usize::from(frac > 0.0))
        .map(|(index, r)| PaletteRowView {
            index,
            label: runs(&r.label, &r.label_hits),
            detail: runs(&r.detail, &r.detail_hits),
            keys: r.keys.clone(),
            icon: r.icon,
            selected: index == p.selected,
        })
        .collect();
    PaletteView {
        field: field_text(&p.field),
        placeholder: palette_placeholder(p),
        hint: p.hint.clone(),
        frac,
        rows,
    }
}

/// The cheat sheet's box centred in `area` for `cols` (borders, a space either side and the
/// scroll bar's column) and the tallest column's rows.
pub fn cheat_rect(area: Rect, cols: &[Column]) -> (Rect, usize) {
    let room = (area.width - 5) as usize;
    let content_w = (cols.iter().map(|c| c.width).sum::<usize>() + cols.len().saturating_sub(1) * COLUMN_GAP).min(room);
    let rows = cols.iter().map(|c| c.lines.len()).max().unwrap_or(0);
    let width = content_w as u16 + 5;
    let height = (rows as u16 + 2).min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    (rect, rows)
}

/// One visible cheat sheet line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheatLine {
    Header(String),
    Row {
        key: String,
        title: String,
        key_width: usize,
    },
    Blank,
}

/// A column's visible lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheatColumn {
    pub lines: Vec<CheatLine>,
}

/// The open cheat sheet as content: its columns' visible lines (from the scroll, as many as the
/// box's inner height allows). The frontend draws the box and its bar.
#[derive(Debug, Clone, PartialEq)]
pub struct CheatView {
    /// `CHEAT_TITLE`, for the frontend's frame.
    pub title: &'static str,
    /// The fraction of a line the first is scrolled up (a pixel wheel); each column has one more.
    pub frac: f32,
    pub columns: Vec<CheatColumn>,
}

/// The visible lines of `cols` for a view `height` rows tall from `top`.
pub fn cheat_columns(cols: &[Column], top: usize, height: usize) -> Vec<CheatColumn> {
    let mut out = Vec::new();
    for col in cols {
        let lines = col
            .lines
            .iter()
            .skip(top)
            .take(height)
            .map(|l| match l {
                Line::Header(t) => CheatLine::Header((*t).to_string()),
                Line::Row { row, key_width } => CheatLine::Row {
                    key: row.key.clone(),
                    title: row.title.clone(),
                    key_width: *key_width,
                },
                Line::Blank => CheatLine::Blank,
            })
            .collect();
        out.push(CheatColumn { lines });
    }
    out
}

/// Where the Keyboard Shortcuts view's columns start, in cells from the rows' left edge, and
/// how wide each is (0: dropped).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeysColumns {
    pub key_w: usize,
    pub title_x: u16,
    pub title_w: usize,
    pub context_x: u16,
    pub context_w: usize,
    pub source_x: u16,
    pub source_w: usize,
}

/// Columns between a row's key and its title.
const KEY_GAP: usize = 2;
/// The title keeps at least this many columns.
const TITLE_MIN: usize = 20;

/// The columns for rows `width` cells wide: sized from every row, so they don't jump as the
/// search narrows the list; the context, then the source, are dropped when the width can't hold
/// them with the title. The key starts at cell 1.
pub fn keys_columns(view: &KeysView, width: u16) -> KeysColumns {
    let source_w = view.all.iter().map(|r| r.source.width()).max().unwrap_or(0);
    let context_w = view.all.iter().map(|r| r.context.width()).max().unwrap_or(0);
    let key_w = view
        .all
        .iter()
        .map(|r| r.key.width())
        .max()
        .unwrap_or(0)
        .min(width as usize / 3);
    let budget = width.saturating_sub(2) as usize;
    let after_key = key_w + KEY_GAP + TITLE_MIN;
    let source_w = if budget >= after_key + 1 + source_w {
        source_w
    } else {
        0
    };
    let source_room = source_w + usize::from(source_w > 0);
    let context_w = if budget >= after_key + 1 + context_w + source_room {
        context_w
    } else {
        0
    };
    let source_gap = if source_w > 0 { 1 + source_w as u16 } else { 0 };
    let context_gap = if context_w > 0 { 1 + context_w as u16 } else { 0 };
    let source_x = width.saturating_sub(source_gap);
    let context_x = source_x.saturating_sub(context_gap);
    let title_x = 1 + key_w as u16 + KEY_GAP as u16;
    KeysColumns {
        key_w,
        title_x,
        title_w: context_x.saturating_sub(title_x + 1) as usize,
        context_x,
        context_w,
        source_x,
        source_w,
    }
}

/// One visible shortcut row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeysRowView {
    /// Index into the view's rows (what a press selects).
    pub index: usize,
    pub key: String,
    pub title: String,
    pub context: String,
    pub source: String,
    pub selected: bool,
}

/// The open Keyboard Shortcuts view as content: the search line's text and the visible rows. The
/// frontend lays out the box, its columns and its bar.
#[derive(Debug, Clone, PartialEq)]
pub struct KeysPane {
    /// `KEYS_TITLE`, `KEYS_PROMPT` and `KEYS_EMPTY`, for the frontend's box.
    pub title: &'static str,
    pub prompt: &'static str,
    pub empty: &'static str,
    pub query: String,
    pub record: bool,
    /// The fraction of a row the first is scrolled up (a pixel wheel); `rows` has one more.
    pub frac: f32,
    pub rows: Vec<KeysRowView>,
}

impl KeysPane {
    /// The text after the prompt and whether it is a hint (`keys_search`).
    pub fn search(&self) -> (&str, bool) {
        keys_search(&self.query, self.record)
    }
}

/// The view's content with room for `max_rows` rows, fitted (the scroll clamped, the page size
/// set).
pub fn keys_pane(view: &mut KeysView, max_rows: usize, frac: f32) -> KeysPane {
    view.fit(max_rows);
    let frac = if frac > 0.0 && view.rows.len() > max_rows {
        frac
    } else {
        0.0
    };
    let rows = view
        .rows
        .iter()
        .enumerate()
        .skip(view.top)
        .take(max_rows + usize::from(frac > 0.0))
        .map(|(index, r)| KeysRowView {
            index,
            key: r.key.clone(),
            title: r.command.title().to_string(),
            context: r.context.clone(),
            source: r.source.clone(),
            selected: index == view.selected,
        })
        .collect();
    KeysPane {
        title: KEYS_TITLE,
        prompt: KEYS_PROMPT,
        empty: KEYS_EMPTY,
        query: view.query.clone(),
        record: view.record,
        frac,
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_split_at_the_hits() {
        let r = runs("abcd", &[1, 2]);
        let run = |t: &str, hit| LabelRun { text: t.into(), hit };
        assert_eq!(r, vec![run("a", false), run("bc", true), run("d", false)]);
        assert!(runs("", &[]).is_empty());
    }

    #[test]
    fn the_palette_rect_sits_at_the_top_centre() {
        let (r, cap) = palette_rect(Rect::new(0, 0, 100, 40), false, 5);
        assert_eq!((r.x, r.y, r.width, r.height, cap), (20, 1, 60, 8, 14));
        let (r, _) = palette_rect(Rect::new(0, 0, 100, 40), true, 50);
        assert_eq!(r.height, 3 + 1 + 14);
    }
}
