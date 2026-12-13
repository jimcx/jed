//! Breadcrumbs' model (no app state, draws nothing): the symbols enclosing a position, and the
//! row they make with the file's path. `app/breadcrumbs.rs` keeps the language server's outlines
//! fresh and drives this, `ui/breadcrumbs.rs` and jed-gui draw the `View`; sticky scroll reads
//! the same chains.
//!
//! - `Scope`: one enclosing symbol (name, kind, whole range, where its name starts) in LSP
//!   positions of the source's encoding. `enclosing` finds the chain in a `documentSymbol` tree
//!   (outermost first; binary search per level, so O(depth · log n)); `level` is the symbols
//!   beside the one at a depth, for the sibling picker.
//! - Without a server: `ts_chain` walks up the parse tree from the position through the nodes a
//!   small per-language table calls scopes (`rules`: Rust, C, C++, Python, Go, JavaScript and
//!   TypeScript; other languages have none), `ts_level` lists the scopes beside one. Their
//!   positions are UTF-8 (`PosEncoding::Utf8`).
//! - `layout` places the crumbs of a row in cells, trimming from the left (`…`), the same for the
//!   TUI and the GUI.

use lsp_types::SymbolKind;
use ropey::Rope;
use tree_sitter::{Node, Tree};
use unicode_width::UnicodeWidthStr;

use crate::buffer::pos::{self, ByteIdx, LspPos, PosEncoding};
use crate::layout::{BreadcrumbsHit, CellRect};
use crate::symbols::{FlatSymbol, Symbol};
use crate::syntax::Language;

/// One symbol enclosing a position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    pub name: String,
    pub kind: SymbolKind,
    /// The whole symbol.
    pub range: (LspPos, LspPos),
    /// Where its name starts (what a pick goes to; sticky scroll's line).
    pub name_at: LspPos,
}

impl Scope {
    fn of(s: &Symbol) -> Scope {
        Scope {
            name: s.name.clone(),
            kind: s.kind,
            range: s.range,
            name_at: s.selection.0,
        }
    }
}

/// The symbols of `symbols` (siblings, in order) whose range holds `at`: the last one starting at
/// or before it, if it ends at or after it.
fn holding(symbols: &[Symbol], at: LspPos) -> Option<&Symbol> {
    let i = symbols.partition_point(|s| s.range.0 <= at).checked_sub(1)?;
    Some(&symbols[i]).filter(|s| at <= s.range.1)
}

/// The chain of symbols holding `at` in a `documentSymbol` tree, outermost first.
pub fn enclosing(symbols: &[Symbol], at: LspPos) -> Vec<Scope> {
    let mut out = Vec::new();
    let mut level = symbols;
    while let Some(s) = holding(level, at) {
        out.push(Scope::of(s));
        level = &s.children;
    }
    out
}

/// The symbols beside the one `depth` levels down the chain at `at` (`depth` 0: the top level),
/// as the sibling picker lists them.
pub fn level(symbols: &[Symbol], at: LspPos, depth: usize) -> Vec<FlatSymbol> {
    let mut level = symbols;
    for _ in 0..depth {
        match holding(level, at) {
            Some(s) => level = &s.children,
            None => return Vec::new(),
        }
    }
    level.iter().map(flat).collect()
}

fn flat(s: &Symbol) -> FlatSymbol {
    FlatSymbol {
        name: s.name.clone(),
        kind: s.kind,
        container: None,
        start: s.selection.0,
    }
}

// ---- the tree-sitter fallback

/// How a scope node's name is read.
#[derive(Clone, Copy)]
enum Name {
    /// The text of the child in this field.
    Field(&'static str),
    /// C / C++: down the `declarator` fields to the name (`*foo(int)` is `foo`).
    Declarator,
    /// Rust: `impl Type` or `impl Trait for Type`.
    Impl,
}

#[derive(Clone, Copy)]
struct Rule {
    node: &'static str,
    kind: SymbolKind,
    name: Name,
    /// A child field the node must have (a C `struct` is a scope with a body, not a use of it).
    body: Option<&'static str>,
}

const fn rule(node: &'static str, kind: SymbolKind, name: Name) -> Rule {
    Rule {
        node,
        kind,
        name,
        body: None,
    }
}

const fn with_body(node: &'static str, kind: SymbolKind, name: Name) -> Rule {
    Rule {
        node,
        kind,
        name,
        body: Some("body"),
    }
}

const NAME: Name = Name::Field("name");

const RUST: &[Rule] = &[
    rule("mod_item", SymbolKind::MODULE, NAME),
    rule("impl_item", SymbolKind::OBJECT, Name::Impl),
    rule("trait_item", SymbolKind::INTERFACE, NAME),
    rule("struct_item", SymbolKind::STRUCT, NAME),
    rule("union_item", SymbolKind::STRUCT, NAME),
    rule("enum_item", SymbolKind::ENUM, NAME),
    rule("function_item", SymbolKind::FUNCTION, NAME),
    rule("function_signature_item", SymbolKind::FUNCTION, NAME),
];

const C: &[Rule] = &[
    rule("function_definition", SymbolKind::FUNCTION, Name::Declarator),
    with_body("struct_specifier", SymbolKind::STRUCT, NAME),
    with_body("union_specifier", SymbolKind::STRUCT, NAME),
    with_body("enum_specifier", SymbolKind::ENUM, NAME),
];

const CPP: &[Rule] = &[
    rule("function_definition", SymbolKind::FUNCTION, Name::Declarator),
    with_body("class_specifier", SymbolKind::CLASS, NAME),
    with_body("struct_specifier", SymbolKind::STRUCT, NAME),
    with_body("union_specifier", SymbolKind::STRUCT, NAME),
    with_body("enum_specifier", SymbolKind::ENUM, NAME),
    rule("namespace_definition", SymbolKind::NAMESPACE, NAME),
];

const PYTHON: &[Rule] = &[
    rule("class_definition", SymbolKind::CLASS, NAME),
    rule("function_definition", SymbolKind::FUNCTION, NAME),
];

const GO: &[Rule] = &[
    rule("function_declaration", SymbolKind::FUNCTION, NAME),
    rule("method_declaration", SymbolKind::METHOD, NAME),
    rule("type_spec", SymbolKind::CLASS, NAME),
];

const JS: &[Rule] = &[
    rule("function_declaration", SymbolKind::FUNCTION, NAME),
    rule("generator_function_declaration", SymbolKind::FUNCTION, NAME),
    rule("class_declaration", SymbolKind::CLASS, NAME),
    rule("method_definition", SymbolKind::METHOD, NAME),
];

const TS: &[Rule] = &[
    rule("function_declaration", SymbolKind::FUNCTION, NAME),
    rule("generator_function_declaration", SymbolKind::FUNCTION, NAME),
    rule("class_declaration", SymbolKind::CLASS, NAME),
    rule("abstract_class_declaration", SymbolKind::CLASS, NAME),
    rule("method_definition", SymbolKind::METHOD, NAME),
    rule("interface_declaration", SymbolKind::INTERFACE, NAME),
    rule("enum_declaration", SymbolKind::ENUM, NAME),
    rule("internal_module", SymbolKind::NAMESPACE, NAME),
];

/// The scope nodes of a language; none for the others.
fn rules(language: Language) -> &'static [Rule] {
    match language {
        Language::Rust => RUST,
        Language::C => C,
        Language::Cpp => CPP,
        Language::Python => PYTHON,
        Language::Go => GO,
        Language::JavaScript | Language::JavaScriptReact => JS,
        Language::TypeScript | Language::TypeScriptReact => TS,
        _ => &[],
    }
}

const TEXT_BYTES: usize = 400;

/// A node's text on one line, cut at 80 chars.
fn text(rope: &Rope, node: Node) -> String {
    let end = node.end_byte().min(rope.len());
    // Enough for 80 chars of one line; a huge node (a long type) isn't copied whole.
    let end = rope.floor_char_boundary((node.start_byte() + TEXT_BYTES).min(end));
    let s = rope.slice(node.start_byte()..end).to_string();
    let one: Vec<&str> = s.split_whitespace().collect();
    one.join(" ").chars().take(80).collect()
}

/// The label of a scope node and the node its name starts at.
fn name_of<'t>(node: Node<'t>, rule: &Rule, rope: &Rope) -> Option<(String, Node<'t>)> {
    match rule.name {
        Name::Field(f) => {
            let n = node.child_by_field_name(f)?;
            Some((text(rope, n), n))
        }
        Name::Declarator => {
            let mut n = node.child_by_field_name("declarator")?;
            while let Some(inner) = n.child_by_field_name("declarator") {
                n = inner;
            }
            Some((text(rope, n), n))
        }
        Name::Impl => {
            let ty = node.child_by_field_name("type")?;
            Some(match node.child_by_field_name("trait") {
                Some(t) => (format!("impl {} for {}", text(rope, t), text(rope, ty)), t),
                None => (format!("impl {}", text(rope, ty)), ty),
            })
        }
    }
}

/// Whether a function node sits directly in a class, impl or trait body (a method).
fn in_class(node: Node) -> bool {
    let Some(p) = node.parent() else { return false };
    matches!(
        p.kind(),
        "class_body" | "field_declaration_list" | "declaration_list" | "block"
    ) && p.parent().is_some_and(|g| {
        matches!(
            g.kind(),
            "class_definition"
                | "class_specifier"
                | "struct_specifier"
                | "impl_item"
                | "trait_item"
                | "class_declaration"
                | "abstract_class_declaration"
        )
    })
}

/// A Go `type_spec`'s kind from its type.
fn go_kind(node: Node) -> SymbolKind {
    match node.child_by_field_name("type").map(|t| t.kind()) {
        Some("struct_type") => SymbolKind::STRUCT,
        Some("interface_type") => SymbolKind::INTERFACE,
        _ => SymbolKind::CLASS,
    }
}

/// The scope `node` is, if it is one.
fn scope_of(node: Node, language: Language, rope: &Rope) -> Option<Scope> {
    let rule = rules(language).iter().find(|r| r.node == node.kind())?;
    if let Some(b) = rule.body
        && node.child_by_field_name(b).is_none()
    {
        return None;
    }
    let (name, at) = name_of(node, rule, rope)?;
    let mut kind = rule.kind;
    if kind == SymbolKind::FUNCTION && in_class(node) {
        kind = SymbolKind::METHOD;
    }
    if node.kind() == "type_spec" {
        kind = go_kind(node);
    }
    let p = |b: usize| pos::lsp_pos(rope, ByteIdx(b.min(rope.len())), PosEncoding::Utf8);
    Some(Scope {
        name,
        kind,
        range: (p(node.start_byte()), p(node.end_byte())),
        name_at: p(at.start_byte()),
    })
}

/// The scopes holding `at` in a parse tree, outermost first, each with its node.
fn nodes_at<'t>(tree: &'t Tree, rope: &Rope, language: Language, at: ByteIdx) -> Vec<(Node<'t>, Scope)> {
    if rules(language).is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut node = tree.root_node().descendant_for_byte_range(at.0, at.0);
    while let Some(n) = node {
        if let Some(s) = scope_of(n, language, rope) {
            out.push((n, s));
        }
        node = n.parent();
    }
    out.reverse();
    out
}

/// The chain of scopes holding `at` in `tree`, outermost first (positions are UTF-8).
pub fn ts_chain(tree: &Tree, rope: &Rope, language: Language, at: ByteIdx) -> Vec<Scope> {
    nodes_at(tree, rope, language, at).into_iter().map(|(_, s)| s).collect()
}

/// The scopes beside the one `depth` levels down the chain at `at`: those directly inside the
/// scope above it (or the file), none inside another.
pub fn ts_level(tree: &Tree, rope: &Rope, language: Language, at: ByteIdx, depth: usize) -> Vec<FlatSymbol> {
    let chain = nodes_at(tree, rope, language, at);
    let parent = match depth {
        0 => tree.root_node(),
        d => match chain.get(d - 1) {
            Some((n, _)) => *n,
            None => return Vec::new(),
        },
    };
    let mut out = Vec::new();
    let mut cursor = parent.walk();
    // Depth first, skipping the inside of every scope found (and the parent's own node).
    let mut stack: Vec<Node> = parent.children(&mut cursor).collect();
    stack.reverse();
    while let Some(n) = stack.pop() {
        if let Some(s) = scope_of(n, language, rope) {
            out.push(FlatSymbol {
                name: s.name,
                kind: s.kind,
                container: None,
                start: s.name_at,
            });
            continue;
        }
        let mut c = n.walk();
        let children: Vec<Node> = n.children(&mut c).collect();
        stack.extend(children.into_iter().rev());
    }
    out
}

// ---- the row

/// One crumb to place: the path's segments (no `depth`) and the symbols (`depth` is the index in
/// the chain).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub text: String,
    pub icon: Option<(char, &'static str)>,
    pub depth: Option<usize>,
}

/// A placed crumb: columns from the row's left, the icon (a cell and a space) before the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub x: u16,
    pub width: u16,
    pub item: Item,
}

/// The row's crumbs placed in `width` cells; separators (`›`) sit between consecutive parts, one
/// space either side.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct View {
    pub width: u16,
    /// Crumbs were dropped from the left: a `…` is at column 1.
    pub trimmed: bool,
    pub parts: Vec<Part>,
}

impl View {
    /// The hit data of this view on `row` (the symbol crumbs, with their depth in the chain).
    pub fn hit(&self, row: CellRect) -> BreadcrumbsHit {
        BreadcrumbsHit {
            row,
            symbols: self
                .parts
                .iter()
                .filter_map(|p| Some((CellRect::new(row.x + p.x, row.y, p.width, 1), p.item.depth?)))
                .collect(),
        }
    }
}

/// Cells before the first crumb.
pub const PAD: u16 = 1;
/// Cells a separator takes (` › `).
pub const SEP: u16 = 3;

fn item_width(i: &Item) -> usize {
    i.text.width() + if i.icon.is_some() { 2 } else { 0 }
}

/// Places `items` in `width` cells starting at `PAD`, dropping crumbs from the left (leaving a
/// `…`) while they don't fit; the last crumb is cut at the edge when it alone is too wide.
pub fn layout(items: Vec<Item>, width: u16) -> View {
    let room = usize::from(width.saturating_sub(PAD));
    let total = |from: usize, items: &[Item]| -> usize {
        let n = items.len() - from;
        let seps = (n.saturating_sub(1)) * usize::from(SEP);
        let ellipsis = if from > 0 { 1 + usize::from(SEP) } else { 0 };
        items[from..].iter().map(item_width).sum::<usize>() + seps + ellipsis
    };
    let mut from = 0;
    while from + 1 < items.len() && total(from, &items) > room {
        from += 1;
    }
    let mut x = PAD + if from > 0 { 1 + SEP } else { 0 };
    let mut parts = Vec::new();
    for item in items.into_iter().skip(from) {
        if x >= width {
            break;
        }
        let w = (item_width(&item) as u16).min(width - x);
        parts.push(Part { x, width: w, item });
        x = x.saturating_add(w).saturating_add(SEP);
    }
    View {
        width,
        trimmed: from > 0,
        parts,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::buffer::Buffer;

    fn at(line: u32, character: u32) -> LspPos {
        LspPos { line, character }
    }

    fn sym(name: &str, kind: SymbolKind, a: (u32, u32), b: (u32, u32), children: Vec<Symbol>) -> Symbol {
        Symbol {
            name: name.into(),
            kind,
            detail: None,
            range: (at(a.0, a.1), at(b.0, b.1)),
            selection: (at(a.0, a.1 + 3), at(a.0, a.1 + 4)),
            children,
        }
    }

    fn tree() -> Vec<Symbol> {
        vec![
            sym(
                "Foo",
                SymbolKind::STRUCT,
                (0, 0),
                (2, 1),
                vec![sym("x", SymbolKind::FIELD, (1, 4), (1, 10), vec![])],
            ),
            sym(
                "impl Foo",
                SymbolKind::OBJECT,
                (4, 0),
                (12, 1),
                vec![
                    sym("a", SymbolKind::METHOD, (5, 4), (7, 5), vec![]),
                    sym("b", SymbolKind::METHOD, (8, 4), (11, 5), vec![]),
                ],
            ),
        ]
    }

    #[test]
    fn enclosing_follows_the_tree_by_range() {
        let t = tree();
        let names = |p| enclosing(&t, p).into_iter().map(|s| s.name).collect::<Vec<_>>();
        assert_eq!(names(at(9, 6)), ["impl Foo", "b"]);
        assert_eq!(names(at(5, 4)), ["impl Foo", "a"], "a range holds its start");
        assert_eq!(names(at(7, 5)), ["impl Foo", "a"], "and its end");
        assert_eq!(names(at(7, 6)), ["impl Foo"]);
        assert_eq!(names(at(3, 0)), Vec::<String>::new(), "between symbols");
        assert_eq!(names(at(1, 5)), ["Foo", "x"]);
        assert_eq!(enclosing(&[], at(0, 0)), []);
        assert_eq!(enclosing(&t, at(9, 6))[1].name_at, at(8, 7));
    }

    #[test]
    fn enclosing_and_level_read_an_answer_with_out_of_order_siblings() {
        let r = |a: u32, b: u32| json!({"start": {"line": a, "character": 0}, "end": {"line": b, "character": 1}});
        let answer = json!([
            {"name": "b", "kind": 12, "range": r(8, 11), "selectionRange": r(8, 8)},
            {"name": "a", "kind": 12, "range": r(5, 7), "selectionRange": r(5, 5)}
        ]);
        let t = crate::symbols::document(&answer);
        let names = |p| enclosing(&t, p).into_iter().map(|s| s.name).collect::<Vec<_>>();
        assert_eq!(names(at(6, 0)), ["a"]);
        assert_eq!(names(at(9, 0)), ["b"]);
        let level: Vec<_> = level(&t, at(6, 0), 0).into_iter().map(|s| s.name).collect();
        assert_eq!(level, ["a", "b"]);
    }

    #[test]
    fn level_lists_the_siblings_at_a_depth() {
        let t = tree();
        let names = |d| level(&t, at(9, 6), d).into_iter().map(|s| s.name).collect::<Vec<_>>();
        assert_eq!(names(0), ["Foo", "impl Foo"]);
        assert_eq!(names(1), ["a", "b"]);
        assert!(names(2).is_empty(), "nothing inside b");
    }

    fn parsed(language: Language, text: &str) -> Buffer {
        let mut buf = Buffer::from_str(text);
        buf.syntax.set_language(language);
        let job = buf.syntax.update(&buf.rope, crate::syntax::DEFAULT_MAX_BYTES).unwrap();
        buf.syntax.parsed(job.run());
        buf
    }

    fn chain(language: Language, text: &str, marker: &str) -> Vec<(String, SymbolKind)> {
        let buf = parsed(language, text);
        let at = ByteIdx(text.find(marker).unwrap());
        ts_chain(buf.syntax.tree().unwrap(), &buf.rope, language, at)
            .into_iter()
            .map(|s| (s.name, s.kind))
            .collect()
    }

    const RUST_SRC: &str = "mod m {\n    struct Foo;\n    impl Foo {\n        fn bar(&self) {\n            let x = 1;\n        }\n    }\n    impl Display for Foo {\n        fn fmt(&self) {}\n    }\n}\nfn top() {}\n";

    #[test]
    fn rust_chain_reads_mod_impl_and_fn() {
        assert_eq!(
            chain(Language::Rust, RUST_SRC, "let x"),
            [
                ("m".into(), SymbolKind::MODULE),
                ("impl Foo".into(), SymbolKind::OBJECT),
                ("bar".into(), SymbolKind::METHOD)
            ]
        );
        let names: Vec<String> = chain(Language::Rust, RUST_SRC, "fn fmt")
            .into_iter()
            .map(|s| s.0)
            .collect();
        assert_eq!(names, ["m", "impl Display for Foo", "fmt"], "a range holds its start");
        assert_eq!(chain(Language::Rust, RUST_SRC, "fn top").len(), 1);
        assert_eq!(chain(Language::Rust, RUST_SRC, "fn top")[0].1, SymbolKind::FUNCTION);
    }

    #[test]
    fn rust_level_lists_siblings_without_nesting() {
        let buf = parsed(Language::Rust, RUST_SRC);
        let at = ByteIdx(RUST_SRC.find("let x").unwrap());
        let tree = buf.syntax.tree().unwrap();
        let names = |d| {
            ts_level(tree, &buf.rope, Language::Rust, at, d)
                .into_iter()
                .map(|s| s.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(0), ["m", "top"]);
        assert_eq!(names(1), ["Foo", "impl Foo", "impl Display for Foo"]);
        assert_eq!(names(2), ["bar"]);
    }

    #[test]
    fn c_chain_reads_the_declarator_name() {
        let src = "struct point { int x; };\nstatic int *make(int n) {\n    return 0;\n}\n";
        let names: Vec<String> = chain(Language::C, src, "return").into_iter().map(|s| s.0).collect();
        assert_eq!(names, ["make"]);
        assert!(chain(Language::C, src, "int x").iter().any(|s| s.0 == "point"));
        // A struct without a body is a use, not a scope.
        let used = "void f(struct point *p) {\n    p;\n}\n";
        let names: Vec<String> = chain(Language::C, used, "p;").into_iter().map(|s| s.0).collect();
        assert_eq!(names, ["f"]);
    }

    #[test]
    fn python_and_go_and_ts_chains() {
        let py = "class A:\n    def m(self):\n        pass\n";
        assert_eq!(
            chain(Language::Python, py, "pass"),
            [("A".into(), SymbolKind::CLASS), ("m".into(), SymbolKind::METHOD)]
        );
        let go = "package p\ntype T struct{}\nfunc (t T) Run() {\n\tx := 1\n}\n";
        assert_eq!(chain(Language::Go, go, "x :="), [("Run".into(), SymbolKind::METHOD)]);
        assert_eq!(chain(Language::Go, go, "struct")[0], ("T".into(), SymbolKind::STRUCT));
        let ts = "class C {\n  m() {\n    return 1;\n  }\n}\n";
        assert_eq!(
            chain(Language::TypeScript, ts, "return"),
            [("C".into(), SymbolKind::CLASS), ("m".into(), SymbolKind::METHOD)]
        );
        assert!(chain(Language::Markdown, "# x\n", "x").is_empty());
    }

    #[test]
    fn cpp_and_javascript_chains() {
        let cpp =
            "namespace ns {\nclass K {\n  int m() {\n    return 1;\n  }\n};\n}\nint ns::K::free_fn() { return 2; }\n";
        assert_eq!(
            chain(Language::Cpp, cpp, "return 1"),
            [
                ("ns".into(), SymbolKind::NAMESPACE),
                ("K".into(), SymbolKind::CLASS),
                ("m".into(), SymbolKind::METHOD)
            ]
        );
        assert_eq!(chain(Language::Cpp, cpp, "return 2")[0].0, "ns::K::free_fn");
        let js = "class C {\n  m() {\n    return 1;\n  }\n}\nfunction f() {\n  return 2;\n}\n";
        assert_eq!(
            chain(Language::JavaScript, js, "return 1"),
            [("C".into(), SymbolKind::CLASS), ("m".into(), SymbolKind::METHOD)]
        );
        assert_eq!(
            chain(Language::JavaScript, js, "return 2"),
            [("f".into(), SymbolKind::FUNCTION)]
        );
    }

    #[test]
    fn hit_rects_follow_the_trimmed_and_cut_crumbs() {
        let row = CellRect::new(5, 2, 20, 1);
        let v = layout(items(&["src", "main.rs", "foo", "bar"]), 20);
        assert!(v.trimmed);
        let hit = v.hit(row);
        assert_eq!(hit.row, row);
        assert!(!hit.symbols.is_empty());
        for (r, depth) in &hit.symbols {
            let part = v.parts.iter().find(|p| p.item.depth == Some(*depth)).unwrap();
            assert_eq!((r.x, r.y, r.width), (row.x + part.x, 2, part.width));
            assert!(r.x + r.width <= row.x + row.width, "inside the row");
        }
        assert!(
            hit.symbols
                .iter()
                .all(|(_, d)| v.parts.iter().any(|p| p.item.depth == Some(*d)))
        );
        // Path crumbs are no hits; a cut last crumb keeps its cut width.
        let v = layout(items(&["a", "b", "a_very_long_function_name"]), 10);
        let hit = v.hit(CellRect::new(0, 0, 10, 1));
        assert_eq!(hit.symbols.len(), 1);
        assert_eq!(hit.symbols[0].0.x + hit.symbols[0].0.width, 10);
    }

    #[test]
    fn a_huge_name_is_cut_at_80_chars_on_a_char_boundary() {
        let src = format!("fn {}() {{\n    1;\n}}\n", "é".repeat(1000));
        let names: Vec<String> = chain(Language::Rust, &src, "1;").into_iter().map(|s| s.0).collect();
        assert_eq!(names, ["é".repeat(80)]);
    }

    fn items(texts: &[&str]) -> Vec<Item> {
        texts
            .iter()
            .enumerate()
            .map(|(i, t)| Item {
                text: (*t).into(),
                icon: (i > 1).then_some(('f', "k")),
                depth: (i > 1).then(|| i - 2),
            })
            .collect()
    }

    #[test]
    fn layout_places_crumbs_and_trims_from_the_left() {
        let v = layout(items(&["src", "main.rs", "foo", "bar"]), 60);
        assert!(!v.trimmed);
        let xs: Vec<(u16, u16)> = v.parts.iter().map(|p| (p.x, p.width)).collect();
        // "src", "main.rs", then icon + "foo" (5), icon + "bar" (5), three cells apart.
        assert_eq!(xs, [(1, 3), (7, 7), (17, 5), (25, 5)]);
        let v = layout(items(&["src", "main.rs", "foo", "bar"]), 20);
        assert!(v.trimmed);
        assert_eq!(v.parts.first().unwrap().item.text, "foo");
        assert_eq!(v.parts.last().unwrap().item.text, "bar");
        assert!(v.parts.iter().all(|p| p.x + p.width <= 20));
        // The last crumb alone too wide: kept, cut at the edge.
        let v = layout(items(&["a", "b", "a_very_long_function_name"]), 10);
        assert_eq!(v.parts.len(), 1);
        assert_eq!(v.parts[0].width, 10 - v.parts[0].x);
        assert!(layout(Vec::new(), 10).parts.is_empty());
    }
}
