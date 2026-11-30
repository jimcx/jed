//! The find / replace widget as data, with no drawing: where it sits over a group's editor area
//! (top right, one row for the find input, one more for the replace input, one for an invalid
//! query's message), its toggles with their state, the match count and the error. `ui::find`
//! paints it in cells, jed-gui in pixels; `pad` is how many rows the editor under it gives up.
//! Over a hex tab: a fourth toggle, `0x`, whole word and regex disabled, no replace row.

use ratatui::layout::Rect;

use crate::app::App;
use crate::explorer_rows::FieldText;
use crate::find::Field;
use crate::search_rows::field_text;

/// Widest the widget gets.
const MAX_WIDTH: u16 = 64;
/// Room for the count ("12345 of 12345").
const COUNT_WIDTH: u16 = 14;
/// On a hex tab ("99999 of 100000+").
const HEX_COUNT_WIDTH: u16 = 17;
const TOGGLES: [&str; 4] = ["Aa", "ab", ".*", "0x"];

/// One option toggle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindToggle {
    pub rect: Rect,
    pub label: &'static str,
    /// The theme key patched over the widget's base: `find.option` / `.active` / `.disabled`.
    pub key: &'static str,
}

/// The widget laid out in window cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindView {
    pub rect: Rect,
    pub query: Rect,
    pub replace: Option<Rect>,
    pub toggles: Vec<FindToggle>,
    /// The count ("3 of 41") and the cell it starts at (in the title row), `COUNT_WIDTH` cells.
    pub count: String,
    pub count_at: (u16, u16),
    pub count_width: u16,
    /// An invalid query's message and the row it's on.
    pub error: Option<(String, u16)>,
    /// The input with the caret.
    pub field: Field,
    /// The inputs' texts (the replace input's when shown).
    pub query_text: FieldText,
    pub replace_text: Option<FieldText>,
}

/// Rows the widget takes over `area` while the editor is scrolled all the way to the top (else 0): the
/// editor pads its top by this much so line 1 stays visible; scrolled down, the widget floats over text.
pub fn pad(app: &App, area: Rect) -> u16 {
    let hex = app.active_hex();
    let has_tab = app.group().active_tab().is_some();
    if (hex.is_none() && !has_tab) || !app.find.visible || area.width < 24 || area.height < 3 {
        return 0;
    }
    let at_top = match hex {
        Some(h) => h.top == 0,
        None => app
            .group()
            .active_tab()
            .is_some_and(|t| t.view.top_line() == 0 && t.view.top_row() == 0),
    };
    if !at_top {
        return 0;
    }
    let error = match hex {
        Some(_) => app.find.hex.error().is_some(),
        None => app.find.error().is_some(),
    };
    1 + u16::from(app.find.replace_visible && hex.is_none()) + u16::from(error)
}

/// A diff tab's "3 of 41": the caret's selection on its line, as a match would be.
fn diff_count(find: &crate::find::FindWidget, d: &crate::diff_view::DiffTab) -> String {
    let Some(doc) = d.doc.as_ref().filter(|_| find.diff.is_current(d.id, d.doc_key())) else {
        return String::new();
    };
    let (lo, hi) = d.caret.ordered();
    let selected = crate::find::DiffMatch {
        right: d.caret.right,
        line: lo.0,
        range: lo.1..if hi.0 == lo.0 { hi.1 } else { usize::MAX },
    };
    find.diff.count_label(doc, d.inline, d.cursor, &selected)
}

/// The widget over `area` (the active group's editor) if it's open.
pub fn find_view(app: &App, area: Rect) -> Option<FindView> {
    let find = &app.find;
    let hex = app.active_hex();
    let sel = app.group().active_tab().map(|t| *t.view.selections.primary());
    let diff_tab = app.group().active_diff();
    let diff = diff_tab.is_some();
    if (hex.is_none() && sel.is_none() && !diff) || !find.visible || area.width < 24 || area.height < 3 {
        return None;
    }
    let error = match hex {
        Some(_) => find.hex.error().map(|e| e.to_string()),
        None if diff => find.diff.error().map(|e| e.to_string()),
        None => find.error().map(|e| e.to_string()),
    };
    // A hex tab has no replace.
    let replace_visible = find.replace_visible && hex.is_none() && !diff;

    let rows = 1 + u16::from(replace_visible) + u16::from(error.is_some());
    let width = area.width.min(MAX_WIDTH);
    let rect = Rect {
        x: area.x + area.width - width,
        y: area.y,
        width,
        height: rows,
    };

    // " [field] Aa ab .* count ", with 0x after .* on a hex tab.
    let shown = if hex.is_some() { 4 } else { 3 };
    let count_width = if hex.is_some() { HEX_COUNT_WIDTH } else { COUNT_WIDTH };
    let toggles_w = 3 * shown as u16;
    let field_w = width.saturating_sub(1 + toggles_w + 1 + count_width + 1).max(4);
    let field_x = rect.x + 1;
    let query = Rect {
        x: field_x,
        y: rect.y,
        width: field_w,
        height: 1,
    };
    let options = app.find_options;
    let on = [options.case_sensitive, options.whole_word, options.regex, options.hex];
    let toggles = TOGGLES
        .iter()
        .enumerate()
        .take(shown)
        .map(|(i, label)| FindToggle {
            rect: Rect {
                x: field_x + field_w + 1 + 3 * i as u16,
                y: rect.y,
                width: 2,
                height: 1,
            },
            label,
            // Whole word and regex don't apply to bytes.
            key: if hex.is_some() && (i == 1 || i == 2) {
                "find.option.disabled"
            } else if on[i] {
                "find.option.active"
            } else {
                "find.option"
            },
        })
        .collect();
    let count = match (hex, sel) {
        (Some(h), _) => find.hex.count_label(h.selection()),
        (None, _) if let Some(d) = diff_tab => diff_count(find, d),
        (None, Some(sel)) => find.count_label((sel.start(), sel.end())),
        (None, None) => String::new(),
    };
    Some(FindView {
        rect,
        query,
        replace: replace_visible.then_some(Rect { y: rect.y + 1, ..query }),
        toggles,
        count,
        count_at: (field_x + field_w + toggles_w + 1, rect.y),
        count_width,
        error: error.map(|e| (e, rect.y + rows - 1)),
        field: find.field,
        query_text: field_text(&find.query),
        replace_text: replace_visible.then(|| field_text(&find.replace)),
    })
}

impl FindView {
    /// The input at window cell (`x`, `y`), if it is over one.
    pub fn field_at(&self, x: u16, y: u16) -> Option<Field> {
        let p = ratatui::layout::Position { x, y };
        if self.query.contains(p) {
            Some(Field::Find)
        } else if self.replace.is_some_and(|r| r.contains(p)) {
            Some(Field::Replace)
        } else {
            None
        }
    }
}
