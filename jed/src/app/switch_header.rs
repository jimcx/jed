//! Switch Header/Source (Alt+O, `editor.switchHeaderSource`, the clangd extension's command):
//! the active C / C++ file's header or source. clangd's `textDocument/switchSourceHeader` is
//! asked first (it knows the project's layout through its index); no server, an error (another
//! server: method not found) or a `null` answer falls back to a file of the other kind with the
//! same stem in the same folder, found off the UI thread (`FileEvent::Counterpart`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use lsp_types::Uri;
use serde_json::{Value, json};

use super::files::FileEvent;
use super::lsp::{Pending, Request};
use super::{App, AppEvent, Level};
use crate::buffer::BufferId;

/// Header extensions, in the order a folder's candidates are preferred.
const HEADERS: &[&str] = &["h", "hpp", "hh", "hxx", "h++"];
/// Source extensions, in the order a folder's candidates are preferred.
const SOURCES: &[&str] = &["c", "cpp", "cc", "cxx", "c++", "m", "mm"];

/// The extensions of the other kind for `path` (a header's sources, a source's headers); `None`
/// when it is neither.
fn other_kind(path: &Path) -> Option<&'static [&'static str]> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if HEADERS.contains(&ext.as_str()) {
        Some(SOURCES)
    } else if SOURCES.contains(&ext.as_str()) {
        Some(HEADERS)
    } else {
        None
    }
}

/// Of the file `names` in `path`'s folder, the one with `path`'s stem and an extension of the
/// other kind (any case), the earliest in `HEADERS` / `SOURCES` order (then by name).
fn pick(path: &Path, names: impl IntoIterator<Item = OsString>) -> Option<OsString> {
    let others = other_kind(path)?;
    let stem = path.file_stem()?;
    names
        .into_iter()
        .filter_map(|name| {
            let p = Path::new(&name);
            if p.file_stem() != Some(stem) {
                return None;
            }
            let ext = p.extension()?.to_str()?.to_ascii_lowercase();
            let rank = others.iter().position(|o| *o == ext)?;
            Some((rank, name))
        })
        .min()
        .map(|(_, name)| name)
}

/// `path`'s counterpart in its own folder (`pick` over the folder's files).
/// Blocking: call from spawn_blocking
fn find_counterpart(path: &Path) -> Option<PathBuf> {
    let dir = path.parent()?;
    let names = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .map(|e| e.file_name());
    pick(path, names).map(|name| dir.join(name))
}

fn no_counterpart(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    format!("No matching header or source file for '{name}'")
}

impl App {
    /// Alt+O: asks the language server for the active file's header / source, else searches its
    /// folder.
    pub(super) fn switch_header_source(&mut self) {
        let group = self.groups.active;
        let Some(tab) = self.group().active_tab() else { return };
        let (buffer, at) = (tab.buffer, tab.view.selections.primary().head);
        let Some(buf) = self.buffers.get_mut(buffer) else {
            return;
        };
        if other_kind(&buf.path).is_none() {
            self.notify(
                Level::Info,
                "Switch Header/Source works on C, C++ and Objective-C files".into(),
            );
            return;
        }
        buf.seal_undo();
        // Its params are a bare `TextDocumentIdentifier` (`uri` at the top: clangd rejects the
        // usual `textDocument` alone, which the manager adds too). clangd doesn't advertise it:
        // another server answers "method not found".
        let extra = json!({ "uri": crate::lsp::uri::from_path(&buf.path).as_str() });
        if !self.send_doc_request(
            (group, buffer, at),
            "textDocument/switchSourceHeader",
            |_| true,
            Request::SwitchHeader,
            extra,
        ) {
            self.switch_header_fallback(buffer);
        }
    }

    /// clangd's answer (current): the counterpart's URI opened, `null` the folder search.
    pub(super) fn switch_header_answer(&mut self, p: &Pending, value: &Value) {
        let path = value
            .as_str()
            .and_then(|s| s.parse::<Uri>().ok())
            .and_then(|uri| crate::lsp::uri::to_path(&uri));
        match path {
            Some(path) => self.open_file(path, true, None),
            None => self.switch_header_fallback(p.buffer),
        }
    }

    /// Searches `buffer`'s folder for its counterpart off the UI thread (`counterpart_found`).
    pub(super) fn switch_header_fallback(&mut self, buffer: BufferId) {
        let Some(from) = self.buffers.get(buffer).map(|b| b.path.clone()) else {
            return;
        };
        let tx = self.tx.clone();
        tokio::task::spawn_blocking(move || {
            let found = find_counterpart(&from);
            let _ = tx.send(AppEvent::Files(FileEvent::Counterpart { from, found }));
        });
    }

    /// The folder search's result: opened while `from` is still the active file.
    pub(super) fn counterpart_found(&mut self, from: &Path, found: Option<PathBuf>) {
        if self.active_buffer().map(|b| b.path.as_path()) != Some(from) {
            return;
        }
        match found {
            Some(path) => self.open_file(path, true, None),
            None => self.notify(Level::Info, no_counterpart(from)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn pick_finds_the_other_kind_with_the_same_stem() {
        let files = names(&["foo.h", "foo.cpp", "foo_test.cpp", "bar.c", "foo.txt"]);
        assert_eq!(pick(Path::new("/w/foo.h"), files.clone()), Some("foo.cpp".into()));
        assert_eq!(pick(Path::new("/w/foo.cpp"), files.clone()), Some("foo.h".into()));
        assert_eq!(pick(Path::new("/w/bar.c"), files.clone()), None, "no bar header");
        assert_eq!(pick(Path::new("/w/foo.txt"), files), None, "neither kind");
    }

    #[test]
    fn pick_prefers_the_earlier_extension_any_case() {
        let files = names(&["foo.hpp", "foo.H", "foo.cc"]);
        assert_eq!(pick(Path::new("/w/foo.cc"), files), Some("foo.H".into()));
        let files = names(&["foo.mm", "foo.cxx"]);
        assert_eq!(pick(Path::new("/w/foo.HPP"), files), Some("foo.cxx".into()));
    }
}
