//! Signature help's model (no app state, no drawing; `app/signature.rs` drives it,
//! `popup_rows::signature_view` / `signature_content` shape it, `ui::signature` and jed-gui draw
//! it): `parse(result)` reads a `textDocument/signatureHelp` answer into a `Help` with its
//! overloads, which one is active and the active parameter's byte range in that signature's
//! label. The documentation reuses hover's markdown lines.

use std::ops::Range;

use serde_json::Value;

use crate::hover::{self, Line};

/// One overload: its label, the byte range of each parameter in it (`None`: the server's label
/// isn't found in it) and what the server said about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Signature {
    pub label: String,
    pub params: Vec<Option<Range<usize>>>,
    /// The signature's documentation, rendered.
    pub doc: Vec<Line>,
    /// Each parameter's documentation, rendered.
    pub param_docs: Vec<Vec<Line>>,
    /// The signature's own `activeParameter`, which overrides the answer's.
    pub active_param: Option<Option<usize>>,
}

/// A `signatureHelp` answer, read.
#[derive(Debug, Clone, PartialEq)]
pub struct Help {
    pub signatures: Vec<Signature>,
    /// The shown overload (an index into `signatures`).
    pub active: usize,
    /// The answer's `activeParameter` (`None`: the server said null; absent reads as the first).
    pub param: Option<usize>,
}

/// Reads a `textDocument/signatureHelp` result; `None` for null or no signatures.
pub fn parse(result: &Value) -> Option<Help> {
    let list = result.get("signatures")?.as_array()?;
    let signatures: Vec<Signature> = list.iter().filter_map(signature).collect();
    if signatures.is_empty() {
        return None;
    }
    let active = result
        .get("activeSignature")
        .and_then(Value::as_u64)
        .map_or(0, |i| i as usize);
    let active = if active < signatures.len() { active } else { 0 };
    Some(Help {
        signatures,
        active,
        param: active_param(result).unwrap_or(Some(0)),
    })
}

/// `activeParameter` of `v`: absent is `None`, null `Some(None)` (no parameter), a number
/// `Some(Some(n))`.
fn active_param(v: &Value) -> Option<Option<usize>> {
    match v.get("activeParameter")? {
        Value::Null => Some(None),
        n => Some(n.as_u64().map(|n| n as usize)),
    }
}

fn signature(v: &Value) -> Option<Signature> {
    let label = v.get("label")?.as_str()?.replace(['\n', '\r', '\t'], " ");
    let mut params = Vec::new();
    let mut param_docs = Vec::new();
    for p in v.get("parameters").and_then(Value::as_array).into_iter().flatten() {
        params.push(p.get("label").and_then(|l| param_range(&label, l)));
        param_docs.push(p.get("documentation").map(doc).unwrap_or_default());
    }
    Some(Signature {
        params,
        doc: v.get("documentation").map(doc).unwrap_or_default(),
        param_docs,
        active_param: active_param(v),
        label,
    })
}

/// A parameter's label as a byte range of the signature's: a substring (its first occurrence)
/// or `[start, end]` in UTF-16 units.
fn param_range(label: &str, p: &Value) -> Option<Range<usize>> {
    match p {
        Value::String(s) if !s.is_empty() => label.find(s.as_str()).map(|i| i..i + s.len()),
        Value::Array(a) => {
            let (start, end) = (a.first()?.as_u64()? as usize, a.get(1)?.as_u64()? as usize);
            let (start, end) = (utf16_to_byte(label, start)?, utf16_to_byte(label, end)?);
            (start < end).then_some(start..end)
        }
        _ => None,
    }
}

/// The byte offset of UTF-16 offset `n` in `s`; `None` past its end or inside a character.
fn utf16_to_byte(s: &str, n: usize) -> Option<usize> {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        if units == n {
            return Some(i);
        }
        if units > n {
            return None;
        }
        units += c.len_utf16();
    }
    (units == n).then_some(s.len())
}

/// Documentation (a string is plain text, `MarkupContent` by its kind) as lines.
fn doc(v: &Value) -> Vec<Line> {
    let (text, markdown) = match v {
        Value::String(s) => (s.as_str(), false),
        Value::Object(o) => (
            o.get("value").and_then(Value::as_str).unwrap_or(""),
            o.get("kind").and_then(Value::as_str) == Some("markdown"),
        ),
        _ => return Vec::new(),
    };
    let lines = if markdown {
        hover::markdown(text)
    } else {
        hover::plaintext(text)
    };
    let from = lines
        .iter()
        .position(|l| !l.text.trim().is_empty())
        .unwrap_or(lines.len());
    let to = lines
        .iter()
        .rposition(|l| !l.text.trim().is_empty())
        .map_or(from, |i| i + 1);
    lines[from..to].to_vec()
}

impl Help {
    /// The shown overload.
    pub fn current(&self) -> &Signature {
        &self.signatures[self.active]
    }

    /// The active parameter's index: the shown signature's own, else the answer's.
    pub fn param_index(&self) -> Option<usize> {
        self.current().active_param.unwrap_or(self.param)
    }

    /// The active parameter's byte range in the shown label; `None` when there is none or the
    /// index is out of range.
    pub fn active_range(&self) -> Option<Range<usize>> {
        self.current().params.get(self.param_index()?)?.clone()
    }

    /// Moves to the next (`+1`) or previous overload, wrapping round.
    pub fn cycle(&mut self, by: isize) {
        let n = self.signatures.len() as isize;
        self.active = (self.active as isize + by).rem_euclid(n) as usize;
    }

    /// What goes below the label: the active parameter's documentation, a rule, then the
    /// signature's.
    pub fn doc_lines(&self) -> Vec<Line> {
        let s = self.current();
        let param = self
            .param_index()
            .and_then(|i| s.param_docs.get(i))
            .cloned()
            .unwrap_or_default();
        let mut out = param;
        if !out.is_empty() && !s.doc.is_empty() {
            out.push(Line::rule());
        }
        out.extend(s.doc.iter().cloned());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn string_labels_are_found_in_the_signature() {
        let h = parse(&json!({
            "signatures": [{"label": "fn add(a: i32, b: i32) -> i32",
                "parameters": [{"label": "a: i32"}, {"label": "b: i32"}]}],
            "activeParameter": 1
        }))
        .unwrap();
        let r = h.active_range().unwrap();
        assert_eq!(&h.current().label[r], "b: i32");
    }

    #[test]
    fn offset_labels_are_utf16_units() {
        // "é" is one unit, "😀" two: the label's bytes differ from its UTF-16 offsets.
        let label = "f(é: int, 😀: str)";
        let h = parse(&json!({
            "signatures": [{"label": label, "parameters": [{"label": [2, 8]}, {"label": [10, 17]}]}],
            "activeParameter": 1
        }))
        .unwrap();
        assert_eq!(&label[h.active_range().unwrap()], "😀: str");
        let h = parse(&json!({
            "signatures": [{"label": label, "parameters": [{"label": [2, 8]}]}]
        }))
        .unwrap();
        assert_eq!(&label[h.active_range().unwrap()], "é: int");
    }

    #[test]
    fn bad_indexes_highlight_nothing() {
        let sig = json!({"label": "f(a)", "parameters": [{"label": "a"}]});
        let h = parse(&json!({"signatures": [sig], "activeParameter": 5})).unwrap();
        assert_eq!(h.active_range(), None);
        let h = parse(&json!({"signatures": [sig], "activeParameter": null})).unwrap();
        assert_eq!(h.active_range(), None);
        // An offset pair outside the label, a substring not in it.
        let h = parse(&json!({"signatures": [{"label": "f(a)", "parameters":
            [{"label": [1, 99]}, {"label": "zz"}, {"label": [3, 2]}]}]}))
        .unwrap();
        assert_eq!(h.current().params, [None, None, None]);
        // An active signature past the end reads as the first.
        let h = parse(&json!({"signatures": [sig], "activeSignature": 3})).unwrap();
        assert_eq!(h.active, 0);
    }

    #[test]
    fn a_signatures_own_active_parameter_overrides_the_answers() {
        let h = parse(&json!({
            "signatures": [
                {"label": "f(a, b)", "parameters": [{"label": "a"}, {"label": "b"}]},
                {"label": "f(a, b)", "activeParameter": 1, "parameters": [{"label": "a"}, {"label": "b"}]}],
            "activeSignature": 1, "activeParameter": 0
        }))
        .unwrap();
        assert_eq!(h.param_index(), Some(1));
        let mut h = h;
        h.cycle(1);
        assert_eq!((h.active, h.param_index()), (0, Some(0)));
        h.cycle(-1);
        assert_eq!(h.active, 1);
    }

    #[test]
    fn null_and_empty_answers_are_nothing() {
        assert_eq!(parse(&Value::Null), None);
        assert_eq!(parse(&json!({"signatures": []})), None);
        assert_eq!(parse(&json!({"signatures": [{"nolabel": 1}]})), None);
    }

    #[test]
    fn documentation_comes_from_strings_and_markup() {
        let h = parse(&json!({
            "signatures": [{"label": "f(a)", "documentation": {"kind": "markdown", "value": "Does *f*.\n"},
                "parameters": [{"label": "a", "documentation": "The a."}]}]
        }))
        .unwrap();
        let docs: Vec<String> = h.doc_lines().iter().map(|l| l.text.clone()).collect();
        assert_eq!(docs[0], "The a.");
        assert_eq!(docs.len(), 3, "{docs:?}");
        assert_eq!(h.doc_lines()[1].kind, hover::Kind::Rule);
    }
}
