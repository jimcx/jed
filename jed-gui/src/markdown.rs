//! A Markdown preview typeset natively (gui-i4): `jed::gui::markdown::Blocks` laid out with gpui
//! text. Body text is proportional, in the window's UI font; headings scale with `font_size`
//! (H1 2.0x, H2 1.5x, H3 1.25x, H4 1.0x, H5 and H6 0.875x); code, inline code and tables' cells are
//! in the editor's monospace font where the model says so. The layout is a flat list of paint
//! operations (`Op`: quads and shaped text boxes) in document pixels, built once per (document,
//! width, font) and cached by the `Root`; painting only touches what is in view. Selected text is
//! a range of byte offsets into `Blocks::plain_text`: every selectable `TextBox` knows where its
//! text starts in it, so a pointer maps to an offset through the box under it (`offset_at`) and
//! a range maps back to quads (`selection_quads`). Colours are the theme's `markdown.*` keys.

use gpui::{
    App, Bounds, ContentMask, Font, Hsla, Pixels, Point, SharedString, StrikethroughStyle, TextAlign, TextRun,
    UnderlineStyle, Window, WindowTextSystem, fill, point, px, size,
};
use jed::gui::Theme;
use jed::gui::jtui::style::Mods;
use jed::gui::markdown::{Align, Block, Blocks, Inline, Span, SpanStyle, code_text};

use crate::editor::hsla;

/// Heading sizes relative to the body, H1..H6.
pub const HEADING_SCALE: [f32; 6] = [2.0, 1.5, 1.25, 1.0, 0.875, 0.875];

/// What a text box is, for tests and painting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxKind {
    Heading(u8),
    Body,
    Code,
    /// Raw HTML or front matter.
    Raw,
    /// A table cell (row 0 is the header).
    Cell {
        table: usize,
        row: usize,
        col: usize,
    },
    /// A list bullet, number or checkbox.
    Marker,
    /// A code block's language name.
    Label,
}

/// One shaped piece of text at a place in the document.
#[cfg_attr(not(test), allow(dead_code))]
pub struct TextBox {
    pub kind: BoxKind,
    /// Top left in document pixels.
    pub origin: Point<Pixels>,
    pub font_size: Pixels,
    pub line_height: Pixels,
    /// The box's base font (its family says proportional or monospace).
    pub font: Font,
    pub text: SharedString,
    /// The shaped lines (a `\n` makes another), each with its text offset and y in the box.
    lines: Vec<(gpui::WrappedLine, usize, Pixels)>,
    pub height: Pixels,
    /// Where the text starts in `Blocks::plain_text` (`None`: not selectable).
    pub start: Option<usize>,
    /// The table it is in (it scrolls sideways with it).
    pub table: Option<usize>,
}

enum Op {
    Quad {
        bounds: Bounds<Pixels>,
        color: Hsla,
        table: Option<usize>,
    },
    Text(usize),
}

/// A table's viewport and the width of its grid.
#[derive(Debug, Clone, Copy)]
pub struct TableGeom {
    pub viewport: Bounds<Pixels>,
    pub content_width: Pixels,
}

/// The document typeset for one width.
#[cfg_attr(not(test), allow(dead_code))]
pub struct MdLayout {
    key: Key,
    pub height: Pixels,
    pub boxes: Vec<TextBox>,
    ops: Vec<Op>,
    pub tables: Vec<TableGeom>,
    /// Each top-level block's first source line and top in document pixels.
    pub tops: Vec<(usize, Pixels)>,
}

/// What a layout depends on.
#[derive(Clone, PartialEq)]
pub struct Key {
    pub tab: u64,
    pub revision: u64,
    pub width: i32,
    pub font_size: u32,
    pub fonts: (SharedString, SharedString),
    /// Every style the layout reads: the `markdown.*` keys and the syntax tokens' (code blocks).
    pub styles: Vec<Option<jed::gui::jtui::style::Style>>,
}

/// The fonts a layout uses.
#[derive(Clone)]
pub struct Fonts {
    pub body: Font,
    pub mono: Font,
}

/// The colours of the selection and the page.
#[derive(Clone, Copy)]
pub struct PageColors {
    pub bg: Hsla,
    pub selection: Hsla,
}

/// The theme keys the layout reads (a span's key is one of these or a syntax token's).
const MARKDOWN_KEYS: [&str; 15] = [
    "markdown.bullet",
    "markdown.code",
    "markdown.codeblock",
    "markdown.h1",
    "markdown.h2",
    "markdown.h3",
    "markdown.h4",
    "markdown.h5",
    "markdown.h6",
    "markdown.link",
    "markdown.muted",
    "markdown.quote",
    "markdown.rule",
    "markdown.text",
    "markdown.url",
];

#[cfg(test)]
thread_local! {
    /// How many layouts this thread made (tests of the cache).
    pub static LAYOUTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn key(tab: u64, revision: u64, width: Pixels, font_size: f32, fonts: &Fonts, theme: &Theme) -> Key {
    Key {
        tab,
        revision,
        width: f32::from(width).round() as i32,
        font_size: font_size.to_bits(),
        fonts: (fonts.body.family.clone(), fonts.mono.family.clone()),
        styles: MARKDOWN_KEYS
            .iter()
            .map(|k| theme.style(k))
            .chain(theme.token_neutral().iter().map(|s| Some(*s)))
            .collect(),
    }
}

struct Builder<'a> {
    sys: &'a WindowTextSystem,
    theme: &'a Theme,
    fonts: &'a Fonts,
    size: Pixels,
    text_fg: Hsla,
    boxes: Vec<TextBox>,
    ops: Vec<Op>,
    tables: Vec<TableGeom>,
    offset: usize,
    last_heading: bool,
}

/// Lays `blocks` out `width` wide.
pub fn layout(
    blocks: &Blocks,
    theme: &Theme,
    sys: &WindowTextSystem,
    fonts: &Fonts,
    font_size: f32,
    width: Pixels,
    key: Key,
) -> MdLayout {
    #[cfg(test)]
    LAYOUTS.with(|n| n.set(n.get() + 1));
    let width = width.max(px(40.));
    let text_fg = theme.neutral("markdown.text").fg.map_or_else(Hsla::default, hsla);
    let mut b = Builder {
        sys,
        theme,
        fonts,
        size: px(font_size),
        text_fg,
        boxes: Vec::new(),
        ops: Vec::new(),
        tables: Vec::new(),
        offset: 0,
        last_heading: false,
    };
    let margin = b.size;
    let mut y = margin;
    let mut tops = Vec::new();
    b.blocks(&blocks.blocks, margin, width - margin * 2., &mut y, Some(&mut tops), 0);
    MdLayout {
        key,
        height: y + margin,
        boxes: b.boxes,
        ops: b.ops,
        tables: b.tables,
        tops,
    }
}

fn run(len: usize, font: &Font, color: Hsla, bg: Option<Hsla>, underline: bool, strike: bool) -> TextRun {
    TextRun {
        len,
        font: font.clone(),
        color,
        background_color: bg,
        underline: underline.then(|| UnderlineStyle {
            thickness: px(1.),
            color: Some(color),
            wavy: false,
        }),
        strikethrough: strike.then(|| StrikethroughStyle {
            thickness: px(1.),
            color: Some(color),
        }),
    }
}

impl Builder<'_> {
    fn gap(&self) -> Pixels {
        self.size * 0.8
    }

    fn color_of(&self, key: &str) -> Hsla {
        self.theme.neutral(key).fg.map_or(self.text_fg, hsla)
    }

    fn line_height(size: Pixels) -> Pixels {
        (size * 1.45).ceil()
    }

    /// Text and runs for `inlines`; `bold` makes all of it bold (headings, a table's header).
    fn inline_runs(&self, inlines: &[Inline], bold: bool) -> (String, Vec<TextRun>) {
        let mut text = String::new();
        let mut runs = Vec::new();
        for i in inlines {
            if i.text.is_empty() {
                continue;
            }
            let st = self.theme.neutral(i.style.key);
            let code = i.style.key == "markdown.code";
            let mut font = if code {
                self.fonts.mono.clone()
            } else {
                self.fonts.body.clone()
            };
            if bold || i.style.bold || st.mods.contains(Mods::BOLD) {
                font = font.bold();
            }
            if i.style.italic || st.mods.contains(Mods::ITALIC) {
                font = font.italic();
            }
            let color = st.fg.map_or(self.text_fg, hsla);
            let bg = if code { st.bg.map(hsla) } else { None };
            let underline = i.is_link() || i.style.key == "markdown.link" || st.mods.contains(Mods::UNDERLINED);
            let strike = i.style.strike || st.mods.contains(Mods::CROSSED_OUT);
            text.push_str(&i.text);
            runs.push(run(i.text.len(), &font, color, bg, underline, strike));
        }
        (text, runs)
    }

    /// Shapes `text` and places it at (`x`, `y`) as a box; returns its height.
    #[allow(clippy::too_many_arguments)]
    fn text_box(
        &mut self,
        kind: BoxKind,
        text: String,
        runs: Vec<TextRun>,
        font: &Font,
        font_size: Pixels,
        at: Point<Pixels>,
        wrap: Option<Pixels>,
        selectable: bool,
        table: Option<usize>,
    ) -> Pixels {
        let line_height = Self::line_height(font_size);
        let start = selectable.then(|| {
            let s = self.offset;
            self.offset += text.len() + 1;
            s
        });
        let mut lines = Vec::new();
        let mut y = px(0.);
        if !text.is_empty()
            && let Ok(shaped) = self
                .sys
                .shape_text(SharedString::from(text.clone()), font_size, &runs, wrap, None)
        {
            let mut off = 0;
            for l in shaped {
                let h = l.size(line_height).height;
                let len = l.len();
                lines.push((l, off, y));
                off += len + 1;
                y += h;
            }
        }
        if lines.is_empty() {
            y = line_height;
        }
        let height = y;
        self.ops.push(Op::Text(self.boxes.len()));
        self.boxes.push(TextBox {
            kind,
            origin: at,
            font_size,
            line_height,
            font: font.clone(),
            text: text.into(),
            lines,
            height,
            start,
            table,
        });
        height
    }

    fn quad(&mut self, bounds: Bounds<Pixels>, color: Hsla, table: Option<usize>) {
        self.ops.push(Op::Quad { bounds, color, table });
    }

    fn blocks(
        &mut self,
        blocks: &[Block],
        x: Pixels,
        width: Pixels,
        y: &mut Pixels,
        mut tops: Option<&mut Vec<(usize, Pixels)>>,
        depth: usize,
    ) {
        for (i, b) in blocks.iter().enumerate() {
            if i > 0 {
                *y += if self.last_heading {
                    self.gap() * 0.5
                } else {
                    self.gap()
                };
            }
            if let Some(t) = &mut tops {
                t.push((b.line(), *y));
            }
            self.last_heading = false;
            self.block(b, x, width, y, depth);
        }
    }

    fn block(&mut self, b: &Block, x: Pixels, width: Pixels, y: &mut Pixels, depth: usize) {
        match b {
            Block::Heading { level, inlines, .. } => {
                let n = usize::from((*level).clamp(1, 6));
                if n <= 2 && *y > self.size * 2. {
                    *y += self.gap() * 0.6;
                }
                let sz = self.size * HEADING_SCALE[n - 1];
                let (text, runs) = self.inline_runs(inlines, n <= 5);
                let body = self.fonts.body.clone().bold();
                let h = self.text_box(
                    BoxKind::Heading(n as u8),
                    text,
                    runs,
                    &body,
                    sz,
                    point(x, *y),
                    Some(width),
                    true,
                    None,
                );
                *y += h;
                if n <= 2 {
                    *y += self.size * 0.3;
                    let c = self.color_of("markdown.rule");
                    self.quad(Bounds::new(point(x, *y), size(width, px(1.))), c, None);
                    *y += px(1.);
                }
                self.last_heading = true;
            }
            Block::Paragraph { inlines, .. } => {
                let (text, runs) = self.inline_runs(inlines, false);
                let font = self.fonts.body.clone();
                let sz = self.size;
                *y += self.text_box(
                    BoxKind::Body,
                    text,
                    runs,
                    &font,
                    sz,
                    point(x, *y),
                    Some(width),
                    true,
                    None,
                );
            }
            Block::Quote { blocks, .. } => {
                let top = *y;
                let indent = self.size * 1.2;
                self.blocks(blocks, x + indent, width - indent, y, None, depth + 1);
                let c = self.color_of("markdown.quote");
                self.quad(
                    Bounds::new(point(x, top), size(px(3.), (*y - top).max(px(1.)))),
                    c,
                    None,
                );
            }
            Block::List { start, items, .. } => {
                let indent = self.size * 1.7;
                let mut number = *start;
                for (n, item) in items.iter().enumerate() {
                    if n > 0 {
                        *y += self.size * 0.3;
                    }
                    let marker = match (item.task, &mut number) {
                        (Some(true), _) => "\u{2611}".to_string(),
                        (Some(false), _) => "\u{2610}".to_string(),
                        (None, Some(k)) => {
                            let m = format!("{k}.");
                            *k += 1;
                            m
                        }
                        (None, None) => ["\u{2022}", "\u{25E6}", "\u{25AA}"][depth % 3].to_string(),
                    };
                    let color = self.color_of("markdown.bullet");
                    let font = self.fonts.body.clone();
                    let sz = self.size;
                    let runs = vec![run(marker.len(), &font, color, None, false, false)];
                    // Right-aligned against the text: measured from a first shaping.
                    let mw = self
                        .sys
                        .shape_line(SharedString::from(marker.clone()), sz, &runs, None)
                        .width;
                    let top = *y;
                    self.text_box(
                        BoxKind::Marker,
                        marker,
                        runs,
                        &font,
                        sz,
                        point(x + indent - mw - self.size * 0.4, top),
                        None,
                        false,
                        None,
                    );
                    let mut inner = top;
                    self.blocks(&item.blocks, x + indent, width - indent, &mut inner, None, depth + 1);
                    *y = inner.max(top + Self::line_height(sz));
                }
            }
            Block::Code { lang, lines, .. } => self.code(lang, lines, x, width, y),
            Block::Table {
                aligns, header, rows, ..
            } => self.table(aligns, header, rows, x, width, y),
            Block::Rule { .. } => {
                *y += self.size * 0.4;
                let c = self.color_of("markdown.rule");
                self.quad(Bounds::new(point(x, *y), size(width, px(1.))), c, None);
                *y += self.size * 0.4;
            }
            Block::Html { text, .. } | Block::FrontMatter { text, .. } => {
                let front = matches!(b, Block::FrontMatter { .. });
                let pad = self.size * 0.6;
                let color = self.color_of("markdown.muted");
                let mono = self.fonts.mono.clone();
                let sz = self.size * 0.9;
                let bg_index = self.ops.len();
                let runs = vec![run(text.len(), &mono, color, None, false, false)];
                let h = self.text_box(
                    BoxKind::Raw,
                    text.clone(),
                    runs,
                    &mono,
                    sz,
                    point(x + pad, *y + pad),
                    Some(width - pad * 2.),
                    true,
                    None,
                );
                if front && let Some(bg) = self.theme.neutral("markdown.codeblock").bg {
                    self.ops.insert(
                        bg_index,
                        Op::Quad {
                            bounds: Bounds::new(point(x, *y), size(width, h + pad * 2.)),
                            color: hsla(bg),
                            table: None,
                        },
                    );
                    // The box index of `Op::Text` entries is unaffected: they index `boxes`.
                }
                *y += h + pad * 2.;
            }
        }
    }

    fn span_run(&self, s: &Span, font: &Font) -> TextRun {
        let SpanStyle { key, bold, italic, .. } = s.style;
        let st = self.theme.neutral(key);
        let mut f = font.clone();
        if bold || st.mods.contains(Mods::BOLD) {
            f = f.bold();
        }
        if italic || st.mods.contains(Mods::ITALIC) {
            f = f.italic();
        }
        let color = st.fg.map_or(self.text_fg, hsla);
        run(s.text.len(), &f, color, None, false, s.style.strike)
    }

    fn code(&mut self, lang: &str, lines: &[Vec<Span>], x: Pixels, width: Pixels, y: &mut Pixels) {
        let pad = self.size * 0.7;
        let top = *y;
        let sz = self.size * 0.9;
        let mono = self.fonts.mono.clone();
        let block = self.theme.neutral("markdown.codeblock");
        let bg_index = self.ops.len();
        let mut inner = top + pad;
        if !lang.is_empty() {
            let color = self.color_of("markdown.muted");
            let lsz = self.size * 0.75;
            let runs = vec![run(lang.len(), &mono, color, None, false, false)];
            inner += self.text_box(
                BoxKind::Label,
                lang.to_string(),
                runs,
                &mono,
                lsz,
                point(x + pad, inner),
                None,
                false,
                None,
            );
        }
        let text = code_text(lines);
        let mut runs = Vec::new();
        for (i, l) in lines.iter().enumerate() {
            for s in l {
                runs.push(self.span_run(s, &mono));
            }
            if i + 1 < lines.len() {
                let base = Span {
                    text: "\n".into(),
                    style: SpanStyle::key("markdown.codeblock"),
                };
                runs.push(self.span_run(&base, &mono));
            }
        }
        let h = self.text_box(
            BoxKind::Code,
            text,
            runs,
            &mono,
            sz,
            point(x + pad, inner),
            Some(width - pad * 2.),
            true,
            None,
        );
        inner += h + pad;
        if let Some(bg) = block.bg {
            self.ops.insert(
                bg_index,
                Op::Quad {
                    bounds: Bounds::new(point(x, top), size(width, inner - top)),
                    color: hsla(bg),
                    table: None,
                },
            );
        }
        *y = inner;
    }

    /// Shapes a cell's text (bold for the header) with `wrap`, for measuring.
    fn cell_width(&self, cell: &[Inline], bold: bool) -> Pixels {
        let (text, runs) = self.inline_runs(cell, bold);
        if text.is_empty() {
            return px(0.);
        }
        self.sys
            .shape_text(SharedString::from(text), self.size, &runs, None, None)
            .map(|ls| ls.iter().map(|l| l.width()).fold(px(0.), Pixels::max))
            .unwrap_or_default()
    }

    fn table(
        &mut self,
        aligns: &[Align],
        header: &[Vec<Inline>],
        rows: &[Vec<Vec<Inline>>],
        x: Pixels,
        width: Pixels,
        y: &mut Pixels,
    ) {
        let cols = aligns
            .len()
            .max(header.len())
            .max(rows.iter().map(Vec::len).max().unwrap_or(0));
        if cols == 0 {
            return;
        }
        let (pad_x, pad_y) = (self.size * 0.6, self.size * 0.3);
        // Natural widths.
        let mut natural = vec![px(0.); cols];
        let mut minimum = vec![px(0.); cols];
        let mut each = |row: &[Vec<Inline>], bold: bool| {
            for (c, cell) in row.iter().enumerate().take(cols) {
                let w = self.cell_width(cell, bold) + pad_x * 2.;
                natural[c] = natural[c].max(w);
            }
        };
        each(header, true);
        for r in rows {
            each(r, false);
        }
        for c in 0..cols {
            minimum[c] = natural[c].min(self.size * 6.);
        }
        let total: Pixels = natural.iter().fold(px(0.), |a, &b| a + b);
        let widths: Vec<Pixels> = if total <= width {
            natural.clone()
        } else {
            let k = f32::from(width) / f32::from(total);
            (0..cols).map(|c| (natural[c] * k).max(minimum[c])).collect()
        };
        let content: Pixels = widths.iter().fold(px(0.), |a, &b| a + b);
        let tid = self.tables.len();
        let top = *y;
        let mut col_x = Vec::with_capacity(cols + 1);
        let mut acc = x;
        for w in &widths {
            col_x.push(acc);
            acc += *w;
        }
        col_x.push(acc);
        // Cells row by row: boxes now, backgrounds and rules after (the row heights are known).
        let head_bg = self.theme.neutral("markdown.codeblock").bg.map(hsla);
        let bg_index = self.ops.len();
        let mut row_tops = vec![top];
        let mut cur = top;
        let mut line = |this: &mut Self, row: &[Vec<Inline>], r: usize, bold: bool| {
            let mut h = this.size;
            for (c, cell) in row.iter().enumerate().take(cols) {
                let inner = (widths[c] - pad_x * 2.).max(px(10.));
                let (text, runs) = this.inline_runs(cell, bold);
                let font = this.fonts.body.clone();
                let sz = this.size;
                let at = point(col_x[c] + pad_x, cur + pad_y);
                let idx = this.boxes.len();
                let bh = this.text_box(
                    BoxKind::Cell {
                        table: tid,
                        row: r,
                        col: c,
                    },
                    text,
                    runs,
                    &font,
                    sz,
                    at,
                    Some(inner + px(1.)),
                    true,
                    Some(tid),
                );
                // Alignment: shift a narrower cell text within the column.
                let used = this.boxes[idx]
                    .lines
                    .iter()
                    .map(|(l, ..)| l.width())
                    .fold(px(0.), Pixels::max);
                let free = (inner - used).max(px(0.));
                let shift = match aligns.get(c).copied().unwrap_or(Align::None) {
                    Align::Right => free,
                    Align::Center => free / 2.,
                    _ => px(0.),
                };
                this.boxes[idx].origin.x += shift;
                h = h.max(bh);
            }
            // Cells missing from a short row still take their offsets (none: empty).
            let row_h = Self::line_height(this.size).max(h) + pad_y * 2.;
            cur += row_h;
            row_tops.push(cur);
        };
        line(self, header, 0, true);
        for (i, r) in rows.iter().enumerate() {
            line(self, r, i + 1, false);
        }
        let bottom = cur;
        let rule = self.color_of("markdown.rule");
        let mut quads = Vec::new();
        if let Some(bg) = head_bg {
            quads.push(Op::Quad {
                bounds: Bounds::new(point(x, top), size(content, row_tops[1] - top)),
                color: bg,
                table: Some(tid),
            });
        }
        for t in &row_tops {
            quads.push(Op::Quad {
                bounds: Bounds::new(point(x, *t), size(content, px(1.))),
                color: rule,
                table: Some(tid),
            });
        }
        for cx in &col_x {
            quads.push(Op::Quad {
                bounds: Bounds::new(point(*cx, top), size(px(1.), bottom - top)),
                color: rule,
                table: Some(tid),
            });
        }
        for (i, q) in quads.into_iter().enumerate() {
            self.ops.insert(bg_index + i, q);
        }
        self.tables.push(TableGeom {
            viewport: Bounds::new(point(x, top), size(width, bottom - top + px(1.))),
            content_width: content + px(1.),
        });
        *y = bottom + px(1.);
    }
}

impl TextBox {
    /// The right edge of its widest line, in document pixels.
    #[cfg(test)]
    pub fn right_edge(&self) -> Pixels {
        self.origin.x + self.lines.iter().map(|(l, ..)| l.width()).fold(px(0.), Pixels::max)
    }
}

impl MdLayout {
    pub fn key(&self) -> &Key {
        &self.key
    }

    /// The largest sideways scroll: how far the widest table overflows its viewport.
    pub fn max_scroll_x(&self) -> Pixels {
        self.tables
            .iter()
            .map(|t| (t.content_width - t.viewport.size.width).max(px(0.)))
            .fold(px(0.), Pixels::max)
    }

    /// The largest vertical scroll for a viewport `height` high.
    pub fn max_scroll_y(&self, height: Pixels) -> Pixels {
        (self.height - height).max(px(0.))
    }

    /// The document y of the top-level block that holds source line `line`.
    pub fn y_of_line(&self, line: usize) -> Pixels {
        let i = self.tops.partition_point(|(l, _)| *l <= line).saturating_sub(1);
        if i == 0 {
            px(0.)
        } else {
            self.tops.get(i).map_or(px(0.), |t| t.1 - px(4.).min(t.1))
        }
    }

    /// The table scroll applying to table `t` at sideways scroll `sx`.
    fn shift(&self, table: Option<usize>, sx: Pixels) -> Pixels {
        match table.and_then(|t| self.tables.get(t)) {
            Some(g) => sx.min((g.content_width - g.viewport.size.width).max(px(0.))),
            None => px(0.),
        }
    }

    /// The box and line text offset under document point `p` (`sx`: the sideways scroll).
    /// `strict`: only a point on text; else the nearest text (for a drag).
    pub fn offset_at(&self, p: Point<Pixels>, sx: Pixels, strict: bool) -> Option<usize> {
        let mut best: Option<(f32, &TextBox)> = None;
        for b in self.boxes.iter().filter(|b| b.start.is_some()) {
            let ox = b.origin.x - self.shift(b.table, sx);
            let (x0, x1) = (
                ox,
                ox + b.lines.iter().map(|(l, ..)| l.width()).fold(px(0.), Pixels::max),
            );
            let (y0, y1) = (b.origin.y, b.origin.y + b.height);
            let dy = if p.y < y0 {
                f32::from(y0 - p.y)
            } else if p.y > y1 {
                f32::from(p.y - y1)
            } else {
                0.
            };
            let dx = if p.x < x0 {
                f32::from(x0 - p.x)
            } else if p.x > x1 {
                f32::from(p.x - x1)
            } else {
                0.
            };
            if strict && (dy > 0. || dx > 0.) {
                continue;
            }
            // Vertical distance first; a box in the row beats one beside it by horizontal.
            let d = dy * 1000. + dx;
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, b));
            }
        }
        let (_, b) = best?;
        let ox = b.origin.x - self.shift(b.table, sx);
        let local = point(
            p.x - ox,
            (p.y - b.origin.y).clamp(px(0.), (b.height - px(1.)).max(px(0.))),
        );
        let start = b.start?;
        let (line, off, ly) = b
            .lines
            .iter()
            .rev()
            .find(|(_, _, ly)| local.y >= *ly)
            .or_else(|| b.lines.first())
            .map(|(l, o, y)| (l, *o, *y))?;
        let at = line
            .closest_index_for_position(point(local.x, local.y - ly), b.line_height)
            .unwrap_or_else(|e| e);
        let within = b.text.floor_char_boundary((off + at).min(b.text.len()));
        Some(start + within)
    }

    /// The quads covering the selected range `sel` (offsets into the plain text), in document
    /// pixels, with the table each belongs to.
    #[cfg(test)]
    pub fn selection_quads(&self, sel: (usize, usize)) -> Vec<(Bounds<Pixels>, Option<usize>)> {
        let mut out = Vec::new();
        for b in &self.boxes {
            box_quads(b, sel, &mut out);
        }
        out
    }

    /// Paints the document with its top left at `origin`, scrolled by (`sx`, `sy`), clipped to
    /// `view` (window pixels).
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        view: Bounds<Pixels>,
        sx: Pixels,
        sy: Pixels,
        selection: Option<(usize, usize)>,
        colors: PageColors,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.paint_quad(fill(view, colors.bg));
        let origin = view.origin - point(px(0.), sy);
        let visible = |top: Pixels, h: Pixels| top + h >= sy && top <= sy + view.size.height;
        window.with_content_mask(Some(ContentMask { bounds: view }), |window| {
            // Table viewports clip their cells' sideways scroll.
            let table_mask = |t: usize| {
                self.tables
                    .get(t)
                    .map(|g| Bounds::new(origin + g.viewport.origin, g.viewport.size))
            };
            let place = |r: Bounds<Pixels>, t: Option<usize>| {
                Bounds::new(
                    point(origin.x + r.origin.x - self.shift(t, sx), origin.y + r.origin.y),
                    r.size,
                )
            };
            for op in &self.ops {
                match op {
                    Op::Quad { bounds, color, table } => {
                        if visible(bounds.origin.y, bounds.size.height) {
                            paint_in(table.and_then(table_mask), window, |w| {
                                w.paint_quad(fill(place(*bounds, *table), *color))
                            });
                        }
                    }
                    Op::Text(i) => {
                        let b = &self.boxes[*i];
                        if !visible(b.origin.y, b.height) {
                            continue;
                        }
                        let mask = b.table.and_then(table_mask);
                        if let Some(sel) = selection {
                            let mut quads = Vec::new();
                            box_quads(b, sel, &mut quads);
                            for (q, t) in quads {
                                paint_in(mask, window, |w| w.paint_quad(fill(place(q, t), colors.selection)));
                            }
                        }
                        let shift = self.shift(b.table, sx);
                        for (line, _, ly) in &b.lines {
                            let at = point(origin.x + b.origin.x - shift, origin.y + b.origin.y + *ly);
                            paint_in(mask, window, |w| {
                                let _ = line.paint_background(at, b.line_height, TextAlign::Left, None, w, cx);
                                let _ = line.paint(at, b.line_height, TextAlign::Left, None, w, cx);
                            });
                        }
                    }
                }
            }
        });
    }
}

/// The quads of box `b` covered by `sel`, appended to `out`.
fn box_quads(b: &TextBox, sel: (usize, usize), out: &mut Vec<(Bounds<Pixels>, Option<usize>)>) {
    let Some(start) = b.start else { return };
    let (s, e) = (sel.0.min(sel.1), sel.0.max(sel.1));
    let end = start + b.text.len();
    if e <= start || s > end {
        return;
    }
    let (a, z) = (s.max(start) - start, e.min(end) - start);
    for (line, off, ly) in &b.lines {
        let (la, lz) = (a.max(*off), z.min(off + line.len()));
        if la > lz {
            continue;
        }
        let (Some(pa), Some(pz)) = (
            line.position_for_index(la - off, b.line_height),
            line.position_for_index(lz - off, b.line_height),
        ) else {
            continue;
        };
        let row_a = (f32::from(pa.y) / f32::from(b.line_height)).round() as usize;
        let row_z = (f32::from(pz.y) / f32::from(b.line_height)).round() as usize;
        for row in row_a..=row_z {
            let x0 = if row == row_a { pa.x } else { px(0.) };
            let x1 = if row == row_z { pz.x } else { line.width() };
            // A selected line break shows as a short stub.
            let x1 = if x1 <= x0 { x0 + px(4.) } else { x1 };
            out.push((
                Bounds::new(
                    point(b.origin.x + x0, b.origin.y + *ly + b.line_height * row as f32),
                    size(x1 - x0, b.line_height),
                ),
                b.table,
            ));
        }
    }
}

fn paint_in(mask: Option<Bounds<Pixels>>, window: &mut Window, f: impl FnOnce(&mut Window)) {
    match mask {
        Some(bounds) => window.with_content_mask(Some(ContentMask { bounds }), f),
        None => f(window),
    }
}

/// The text of the document as the layout's boxes hold it, in selection order.
#[cfg(test)]
pub fn plain_of(l: &MdLayout) -> String {
    let mut out = String::new();
    for b in l.boxes.iter().filter(|b| b.start.is_some()) {
        out.push_str(&b.text);
        out.push('\n');
    }
    out
}
