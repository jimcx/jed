//! The Markdown preview's width-independent block model: what `pulldown-cmark` says a document
//! is, as a tree of blocks (headings with their level, paragraphs, quotes, nested ordered /
//! bullet / task lists, fenced and indented code with highlight spans, tables with alignment,
//! rules, HTML and front matter) whose text is runs of `Inline`s (bold / italic / strikethrough,
//! inline code, links). `parse` runs once per source revision; a frontend lays the blocks out in
//! its own units (`markdown::render` into cells for the terminal, jed-gui's typeset layout into
//! pixels). No app state and nothing drawn. Each block records its first source line, which is
//! how a preview follows the source's scroll.
//!
//! `Blocks::plain_text` is the rendered document's text (what a frontend's selection copies): the
//! text of every *leaf* (heading, paragraph, code block, HTML, front matter, table cell) in
//! document order, each followed by a newline. A frontend numbers its selection by byte offsets
//! into that text, so it must visit leaves in the order of `Blocks::visit_leaves`.
//!
//! Parsing and highlighting are blocking work (`syntax::highlight_text`): render big documents
//! off the UI thread.

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::markdown::{HIGHLIGHT_LIMIT, Span, SpanStyle, language_of};

/// A column's alignment in a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    None,
    Left,
    Center,
    Right,
}

/// A run of text with one style: the theme key (`markdown.*`) and bold / italic / strikethrough
/// flags, and the link target when it is part of a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inline {
    pub text: String,
    pub style: SpanStyle,
    pub url: Option<String>,
    /// An image's alt text (with its `[` `]`): `url` is the image's source.
    pub image: bool,
}

impl Inline {
    pub fn is_link(&self) -> bool {
        self.url.is_some()
    }
}

/// A list item: a task checkbox (`Some(done)`) and its blocks (a tight item's text is a
/// paragraph).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Item {
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Heading {
        level: u8,
        inlines: Vec<Inline>,
        line: usize,
    },
    Paragraph {
        inlines: Vec<Inline>,
        line: usize,
        /// Text of a tight list item (no paragraph of its own in the source: no blank line
        /// before it in a loose list).
        tight: bool,
    },
    Quote {
        blocks: Vec<Block>,
        line: usize,
    },
    List {
        /// The first number of an ordered list, `None` for bullets.
        start: Option<u64>,
        items: Vec<Item>,
        line: usize,
    },
    Code {
        /// The fence's first word (empty: none, or an indented block).
        lang: String,
        /// The source lines as highlighted spans (`SpanStyle::block` set).
        lines: Vec<Vec<Span>>,
        line: usize,
    },
    Table {
        aligns: Vec<Align>,
        header: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
        line: usize,
    },
    Rule {
        line: usize,
    },
    Html {
        text: String,
        line: usize,
    },
    FrontMatter {
        text: String,
        line: usize,
    },
}

impl Block {
    /// The block's first source line (0-based).
    pub fn line(&self) -> usize {
        match self {
            Block::Heading { line, .. }
            | Block::Paragraph { line, .. }
            | Block::Quote { line, .. }
            | Block::List { line, .. }
            | Block::Code { line, .. }
            | Block::Table { line, .. }
            | Block::Rule { line }
            | Block::Html { line, .. }
            | Block::FrontMatter { line, .. } => *line,
        }
    }
}

/// The inlines' text.
pub fn inline_text(inlines: &[Inline]) -> String {
    inlines.iter().map(|i| i.text.as_str()).collect()
}

/// A code block's text: its lines joined by `\n`.
pub fn code_text(lines: &[Vec<Span>]) -> String {
    let mut out = String::new();
    for (i, l) in lines.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.extend(l.iter().map(|s| s.text.as_str()));
    }
    out
}

/// A parsed document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Blocks {
    pub blocks: Vec<Block>,
}

impl Blocks {
    /// Calls `f` with each leaf's text in document order (see the module doc).
    pub fn visit_leaves(&self, f: &mut impl FnMut(&str)) {
        visit(&self.blocks, f);
    }

    /// The rendered text: every leaf followed by `\n`.
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        self.visit_leaves(&mut |t| {
            out.push_str(t);
            out.push('\n');
        });
        out
    }

    /// The top-level block that contains source line `line`: the last one starting at or before it.
    pub fn block_at_line(&self, line: usize) -> usize {
        self.blocks.partition_point(|b| b.line() <= line).saturating_sub(1)
    }
}

fn visit(blocks: &[Block], f: &mut impl FnMut(&str)) {
    for b in blocks {
        match b {
            Block::Heading { inlines, .. } | Block::Paragraph { inlines, .. } => f(&inline_text(inlines)),
            Block::Quote { blocks, .. } => visit(blocks, f),
            Block::List { items, .. } => items.iter().for_each(|i| visit(&i.blocks, f)),
            Block::Code { lines, .. } => f(&code_text(lines)),
            Block::Table { header, rows, .. } => {
                for cell in header.iter().chain(rows.iter().flatten()) {
                    f(&inline_text(cell));
                }
            }
            Block::Rule { .. } => {}
            Block::Html { text, .. } | Block::FrontMatter { text, .. } => f(text),
        }
    }
}

fn level(l: HeadingLevel) -> u8 {
    match l {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

pub(crate) fn heading_key(n: u8) -> &'static str {
    [
        "markdown.h1",
        "markdown.h2",
        "markdown.h3",
        "markdown.h4",
        "markdown.h5",
        "markdown.h6",
    ][usize::from(n.clamp(1, 6) - 1)]
}

/// An open container: its blocks so far.
enum Ctx {
    Quote {
        line: usize,
        blocks: Vec<Block>,
    },
    List {
        start: Option<u64>,
        line: usize,
        items: Vec<Item>,
    },
    Item {
        item: Item,
    },
}

#[derive(Default)]
struct TableB {
    aligns: Vec<Align>,
    line: usize,
    rows: Vec<Vec<Vec<Inline>>>,
    row: Vec<Vec<Inline>>,
}

struct Parse {
    root: Vec<Block>,
    stack: Vec<Ctx>,
    run: Vec<Inline>,
    run_line: usize,
    bold: u32,
    italic: u32,
    strike: u32,
    heading: Option<u8>,
    links: Vec<String>,
    images: Vec<String>,
    code: Option<(String, String, usize)>,
    html: Option<(String, usize)>,
    meta: Option<(String, usize)>,
    table: Option<TableB>,
}

#[cfg(test)]
thread_local! {
    /// How many times this thread parsed (a test that a width change doesn't parse again).
    pub static PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Parses `text` into blocks. Blocking (highlights code).
pub fn parse(text: &str) -> Blocks {
    #[cfg(test)]
    PARSES.with(|p| p.set(p.get() + 1));
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut starts = vec![0usize];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    let line_of = |off: usize| starts.partition_point(|&s| s <= off).saturating_sub(1);
    let mut p = Parse {
        root: Vec::new(),
        stack: Vec::new(),
        run: Vec::new(),
        run_line: 0,
        bold: 0,
        italic: 0,
        strike: 0,
        heading: None,
        links: Vec::new(),
        images: Vec::new(),
        code: None,
        html: None,
        meta: None,
        table: None,
    };
    for (ev, range) in Parser::new_ext(text, opts).into_offset_iter() {
        p.event(ev, line_of(range.start));
    }
    p.flush_loose();
    while !p.stack.is_empty() {
        p.close();
    }
    Blocks { blocks: p.root }
}

impl Parse {
    fn blocks(&mut self) -> &mut Vec<Block> {
        match self.stack.last_mut() {
            Some(Ctx::Quote { blocks, .. }) => blocks,
            Some(Ctx::Item { item }) => &mut item.blocks,
            // Blocks directly in a list can't happen; keep the root as a fallback.
            _ => &mut self.root,
        }
    }

    fn push(&mut self, b: Block) {
        self.blocks().push(b);
    }

    /// Inline text outside a paragraph (a tight item's text) becomes a paragraph.
    fn flush_loose(&mut self) {
        if self.table.is_none() && self.heading.is_none() && !self.run.is_empty() {
            let inlines = std::mem::take(&mut self.run);
            let line = self.run_line;
            self.push(Block::Paragraph {
                inlines,
                line,
                tight: true,
            });
        }
    }

    fn cur(&self) -> SpanStyle {
        let key = if !self.links.is_empty() || !self.images.is_empty() {
            "markdown.link"
        } else if let Some(n) = self.heading {
            heading_key(n)
        } else {
            "markdown.text"
        };
        SpanStyle {
            key,
            bold: self.bold > 0,
            italic: self.italic > 0,
            strike: self.strike > 0,
            block: false,
        }
    }

    /// Adds text with every whitespace character a plain space (only a hard break is `\n`).
    fn text(&mut self, t: &str, style: SpanStyle, line: usize) {
        if t.chars().any(|c| c.is_whitespace() && c != ' ') {
            let t: String = t.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).collect();
            return self.raw_text(&t, style, line);
        }
        self.raw_text(t, style, line);
    }

    fn raw_text(&mut self, t: &str, style: SpanStyle, line: usize) {
        if self.run.is_empty() {
            self.run_line = line;
        }
        let image = !self.images.is_empty();
        let url = self.images.last().or(self.links.last()).cloned();
        // Neighbouring runs of one style merge (a soft break's space joins its text).
        if let Some(last) = self.run.last_mut()
            && last.style == style
            && last.url == url
            && last.image == image
        {
            last.text.push_str(t);
            return;
        }
        self.run.push(Inline {
            text: t.to_string(),
            style,
            url,
            image,
        });
    }

    /// Closes the innermost container into its parent.
    fn close(&mut self) {
        match self.stack.pop() {
            Some(Ctx::Quote { line, blocks }) => self.push(Block::Quote { blocks, line }),
            Some(Ctx::List { start, line, items }) => self.push(Block::List { start, items, line }),
            Some(Ctx::Item { item }) => {
                if let Some(Ctx::List { items, .. }) = self.stack.last_mut() {
                    items.push(item);
                }
            }
            None => {}
        }
    }

    fn event(&mut self, ev: Event, line: usize) {
        match ev {
            Event::Start(tag) => self.start(tag, line),
            Event::End(tag) => self.end(tag),
            Event::Text(t) => {
                if let Some((_, body, _)) = &mut self.code {
                    body.push_str(&t);
                } else if let Some((h, _)) = &mut self.html {
                    h.push_str(&t);
                } else if let Some((m, _)) = &mut self.meta {
                    m.push_str(&t);
                } else {
                    let st = self.cur();
                    self.text(&t, st, line);
                }
            }
            Event::Code(t) => {
                let st = SpanStyle {
                    key: "markdown.code",
                    ..self.cur()
                };
                self.text(&t, st, line);
            }
            Event::Html(t) => {
                if let Some((h, _)) = &mut self.html {
                    h.push_str(&t);
                }
            }
            Event::InlineHtml(t) => {
                let st = SpanStyle {
                    key: "markdown.muted",
                    ..self.cur()
                };
                self.text(&t, st, line);
            }
            Event::SoftBreak => {
                let st = self.cur();
                self.text(" ", st, line);
            }
            Event::HardBreak => {
                let st = self.cur();
                self.raw_text("\n", st, line);
            }
            Event::Rule => {
                self.flush_loose();
                self.push(Block::Rule { line });
            }
            Event::TaskListMarker(done) => {
                if let Some(Ctx::Item { item }) = self.stack.last_mut() {
                    item.task = Some(done);
                }
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag, line: usize) {
        match tag {
            Tag::Paragraph => {
                self.flush_loose();
                self.run_line = line;
            }
            Tag::Heading { level: l, .. } => {
                self.flush_loose();
                self.heading = Some(level(l));
                self.run_line = line;
            }
            Tag::BlockQuote(_) => {
                self.flush_loose();
                self.stack.push(Ctx::Quote {
                    line,
                    blocks: Vec::new(),
                });
            }
            Tag::CodeBlock(kind) => {
                self.flush_loose();
                let lang = match kind {
                    CodeBlockKind::Fenced(l) => l.split_whitespace().next().unwrap_or("").to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((lang, String::new(), line));
            }
            Tag::HtmlBlock => {
                self.flush_loose();
                self.html = Some((String::new(), line));
            }
            Tag::MetadataBlock(_) => self.meta = Some((String::new(), line)),
            Tag::List(start) => {
                self.flush_loose();
                self.stack.push(Ctx::List {
                    start,
                    line,
                    items: Vec::new(),
                });
            }
            Tag::Item => {
                self.flush_loose();
                self.stack.push(Ctx::Item { item: Item::default() });
            }
            Tag::Table(aligns) => {
                self.flush_loose();
                self.table = Some(TableB {
                    aligns: aligns
                        .iter()
                        .map(|a| match a {
                            Alignment::None => Align::None,
                            Alignment::Left => Align::Left,
                            Alignment::Center => Align::Center,
                            Alignment::Right => Align::Right,
                        })
                        .collect(),
                    line,
                    ..Default::default()
                });
            }
            Tag::Emphasis => self.italic += 1,
            Tag::Strong => self.bold += 1,
            Tag::Strikethrough => self.strike += 1,
            Tag::Link { dest_url, .. } => self.links.push(dest_url.to_string()),
            Tag::Image { dest_url, .. } => {
                self.images.push(dest_url.to_string());
                self.raw_text("[", SpanStyle::key("markdown.link"), line);
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => {
                if !self.run.is_empty() {
                    let (inlines, line) = (std::mem::take(&mut self.run), self.run_line);
                    self.push(Block::Paragraph {
                        inlines,
                        line,
                        tight: false,
                    });
                }
            }
            TagEnd::Heading(l) => {
                let (inlines, line) = (std::mem::take(&mut self.run), self.run_line);
                self.heading = None;
                self.push(Block::Heading {
                    level: level(l),
                    inlines,
                    line,
                });
            }
            TagEnd::BlockQuote(_) | TagEnd::List(_) => {
                self.flush_loose();
                self.close();
            }
            TagEnd::Item => {
                self.flush_loose();
                self.close();
            }
            TagEnd::CodeBlock => {
                if let Some((lang, body, line)) = self.code.take() {
                    let lines = highlight_lines(&lang, &body);
                    self.push(Block::Code { lang, lines, line });
                }
            }
            TagEnd::HtmlBlock => {
                if let Some((h, line)) = self.html.take() {
                    let text = h.trim_end_matches('\n').to_string();
                    self.push(Block::Html { text, line });
                }
            }
            TagEnd::MetadataBlock(_) => {
                if let Some((m, line)) = self.meta.take() {
                    let text = m.trim_end_matches('\n').to_string();
                    self.push(Block::FrontMatter { text, line });
                }
            }
            TagEnd::TableCell => {
                let run = std::mem::take(&mut self.run);
                if let Some(t) = &mut self.table {
                    t.row.push(run);
                }
            }
            TagEnd::TableHead | TagEnd::TableRow => {
                if let Some(t) = &mut self.table {
                    let row = std::mem::take(&mut t.row);
                    t.rows.push(row);
                }
            }
            TagEnd::Table => {
                if let Some(mut t) = self.table.take()
                    && !t.rows.is_empty()
                {
                    let header = t.rows.remove(0);
                    self.push(Block::Table {
                        aligns: t.aligns,
                        header,
                        rows: t.rows,
                        line: t.line,
                    });
                }
            }
            TagEnd::Emphasis => self.italic = self.italic.saturating_sub(1),
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Strikethrough => self.strike = self.strike.saturating_sub(1),
            TagEnd::Link => {
                self.links.pop();
            }
            TagEnd::Image => {
                self.raw_text("]", SpanStyle::key("markdown.link"), 0);
                self.images.pop();
            }
            _ => {}
        }
    }
}

/// A code block's lines as highlighted spans (plain for an unknown language or a big block).
fn highlight_lines(lang: &str, body: &str) -> Vec<Vec<Span>> {
    let plain = SpanStyle {
        block: true,
        ..SpanStyle::key("markdown.codeblock")
    };
    let body = body.trim_end_matches('\n').replace('\r', "");
    let spans = language_of(lang)
        .filter(|_| body.len() <= HIGHLIGHT_LIMIT)
        .map(|l| crate::syntax::highlight_text(l, &body))
        .unwrap_or_default();
    let mut next = 0;
    let mut off = 0;
    let mut out = Vec::new();
    for src in body.split('\n') {
        let mut line: Vec<Span> = Vec::new();
        for (i, c) in src.char_indices() {
            let at = off + i;
            while next < spans.len() && spans[next].end.0 <= at {
                next += 1;
            }
            let st = match spans.get(next) {
                Some(sp) if sp.start.0 <= at => SpanStyle {
                    block: true,
                    ..SpanStyle::key(crate::syntax::KEYS[sp.highlight.index()])
                },
                _ => plain,
            };
            let mut buf = [0u8; 4];
            let s: &str = if c == '\t' { "    " } else { c.encode_utf8(&mut buf) };
            match line.last_mut() {
                Some(last) if last.style == st => last.text.push_str(s),
                _ => line.push(Span {
                    text: s.to_string(),
                    style: st,
                }),
            }
        }
        off += src.len() + 1;
        out.push(line);
    }
    out
}
