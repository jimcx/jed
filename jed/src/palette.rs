//! Command palette, quick open, go to line and small pickers: one input over a list of rows.
//! Fuzzy matching through `nucleo`. No drawing here.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use nucleo::pattern::{CaseMatching, Normalization, Pattern};
use nucleo::{Config, Matcher, Nucleo, Utf32Str, Utf32String};

use crate::command::Command;
use crate::field::TextField;
use crate::history::{self, Entry, Snapshot};
use crate::logs::Tool;
use crate::recent;
use crate::scrollbar::ListScroll;
use crate::syntax::Language;
use crate::tasks::{NamedEnvironment, Source, Template};

/// Quick open shows at most this many files (the best matches).
pub const MAX_FILE_ROWS: u32 = 200;

/// What the palette was opened for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    /// Commands (`>`), files (no prefix) or go to line (`:`), switched by the input's first character, as VS Code.
    QuickOpen,
    /// "Set Log Level": a level, or a typed filter.
    LogLevel,
    /// "File History: Compare" / "Restore": an entry of the active file's history (the entries are
    /// the app's: `app.file_history.picker`). Accepting compares, opens or restores, by `action`.
    History { action: crate::history::HistoryAction },
    /// "Run Task": a task template (`App::task_templates`); accepting runs it.
    Tasks,
    /// "Tasks: Select Environment": an environment (`App::task_environments`) or none; accepting
    /// makes it the one tasks fill their `{{NAME}}`s from.
    Environment,
    /// "Open Recent Workspace": a recent workspace (the entries are the app's:
    /// `app.recent.picker`); accepting opens it in another jed (`recent::how_to_open`).
    Recent,
    /// "Tools: Open Log": a tool with a log (`App::log_tools`); accepting opens its log tab.
    Logs,
    /// The status bar's indentation item: the indentation commands (`INDENTATION_ACTIONS`).
    Indentation,
    /// "Indent Using Spaces / Tabs", "Change Tab Display Size": sizes 1–8 for `buffer`
    /// (`size_rows`); accepting sets it.
    IndentSize {
        buffer: crate::buffer::BufferId,
        kind: SizeKind,
    },
    /// "Change Language Mode": every `Language` (`language_rows`) for `buffer`; accepting
    /// picks it.
    Language { buffer: crate::buffer::BufferId },
    /// "File: Compare Active File With…": the open texts (`compare_rows`), then the workspace's
    /// files; accepting compares the pick (left) with `right` (the active buffer).
    Compare { right: crate::buffer::BufferId },
    /// "File: Compare Open Editors…": an open text (`compare_rows`). The first pick (`first`
    /// `None`) reopens the picker for the second; the first pick is the left side.
    CompareEditors { first: Option<crate::buffer::BufferId> },
    /// "Hex: Copy As…": the `hex::CopyFormat`s (`copy_as_rows`; `value`: the selection is 1 / 2 / 4 / 8
    /// bytes, so the value row is offered); accepting copies the selection in the pick.
    HexCopyAs { value: bool },
}

/// What an indent size picked sets (`Picker::IndentSize`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeKind {
    Spaces,
    Tabs,
    /// Only how wide tabs are drawn.
    TabDisplay,
}

/// The status bar indentation item's picker, in this order (VS Code's).
pub const INDENTATION_ACTIONS: [Command; 6] = [
    Command::IndentUsingSpaces,
    Command::IndentUsingTabs,
    Command::ChangeTabDisplaySize,
    Command::DetectIndentation,
    Command::ConvertIndentationToSpaces,
    Command::ConvertIndentationToTabs,
];

/// Indent sizes offered (VS Code's).
pub const INDENT_SIZES: std::ops::RangeInclusive<usize> = 1..=8;

/// What the rows are, from the picker and the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Commands,
    Files,
    GoToLine,
    /// `@`: the active file's symbols.
    Symbols,
    /// `#`: the workspace's symbols (`workspace/symbol`).
    WorkspaceSymbols,
    LogLevel,
    History,
    Tasks,
    Environment,
    Recent,
    Logs,
    Indentation,
    IndentSize,
    Language,
    Compare,
    HexCopyAs,
}

pub const COMMANDS_PREFIX: char = '>';
pub const LINE_PREFIX: char = ':';
pub const SYMBOLS_PREFIX: char = '@';
pub const WORKSPACE_SYMBOLS_PREFIX: char = '#';

/// What accepting a row does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Run(Command),
    /// Workspace-relative path.
    Open(PathBuf),
    SetLogLevel(&'static str),
    /// A file history entry.
    History(Snapshot),
    /// A task template, by name.
    RunTask(String),
    /// An environment by name; `None` = no environment.
    SelectEnvironment(Option<String>),
    /// A recent workspace's root.
    OpenWorkspace(PathBuf),
    /// A tool's log.
    OpenLog(Tool),
    /// An indent size (`Picker::IndentSize`).
    IndentSize(usize),
    /// A language (`Picker::Language`).
    Language(Language),
    /// An open text to compare (`Picker::Compare`, `Picker::CompareEditors`).
    CompareBuffer(crate::buffer::BufferId),
    /// An open untitled buffer to show (quick open).
    ShowBuffer(crate::buffer::BufferId),
    /// A format to copy a hex selection in (`Picker::HexCopyAs`).
    HexCopyAs(crate::hex::CopyFormat),
    /// A symbol of the active file (`Mode::Symbols`): its index in the flat list
    /// (`app.symbol_pick.items`).
    GoToSymbol(usize),
    /// A symbol of the workspace (`Mode::WorkspaceSymbols`): its index in the last answer
    /// (`app.workspace_pick`).
    GoToWorkspaceSymbol(usize),
}

/// One line in the list. Hits are char indices to highlight.
#[derive(Debug, Clone)]
pub struct Row {
    pub label: String,
    pub label_hits: Vec<usize>,
    /// Dimmed after the label (a file's folder, a level's meaning).
    pub detail: String,
    pub detail_hits: Vec<usize>,
    /// Right-aligned key binding.
    pub keys: Option<String>,
    /// A kind icon before the label (a symbol's) and its theme key.
    pub icon: Option<(char, &'static str)>,
    pub action: Action,
}

pub struct Palette {
    pub picker: Picker,
    pub field: TextField,
    pub rows: Vec<Row>,
    pub selected: usize,
    pub scroll: usize,
    /// List rows visible in the last render, for paging.
    pub height: usize,
    /// Shown above the rows: go to line help, "no matches", errors.
    pub hint: Option<String>,
}

pub const LOG_LEVELS: [(&str, &str); 6] = [
    ("trace", "everything, incl. every key press (input)"),
    ("debug", "commands and their timing"),
    ("info", "the default"),
    ("warn", "slow frames, recoverable problems"),
    ("error", "failures only"),
    ("off", "nothing"),
];

impl Palette {
    /// Fits the list to a frame: the rows drawn (at least 1), then the scroll re-clamped.
    pub fn fit(&mut self, list_cap: u16) {
        self.height = list_cap.max(1) as usize;
        self.scroll = self.scroll.min(self.rows.len().saturating_sub(self.height));
    }

    pub fn new(picker: Picker, text: &str) -> Self {
        Self {
            picker,
            field: TextField::new(text.to_string()),
            rows: Vec::new(),
            selected: 0,
            scroll: 0,
            height: 1,
            hint: None,
        }
    }

    pub fn mode(&self) -> Mode {
        match self.picker {
            Picker::LogLevel => Mode::LogLevel,
            Picker::History { .. } => Mode::History,
            Picker::Tasks => Mode::Tasks,
            Picker::Environment => Mode::Environment,
            Picker::Recent => Mode::Recent,
            Picker::Logs => Mode::Logs,
            Picker::Indentation => Mode::Indentation,
            Picker::IndentSize { .. } => Mode::IndentSize,
            Picker::Language { .. } => Mode::Language,
            Picker::Compare { .. } | Picker::CompareEditors { .. } => Mode::Compare,
            Picker::HexCopyAs { .. } => Mode::HexCopyAs,
            Picker::QuickOpen => match self.field.text.chars().next() {
                Some(COMMANDS_PREFIX) => Mode::Commands,
                Some(LINE_PREFIX) => Mode::GoToLine,
                Some(SYMBOLS_PREFIX) => Mode::Symbols,
                Some(WORKSPACE_SYMBOLS_PREFIX) => Mode::WorkspaceSymbols,
                _ => Mode::Files,
            },
        }
    }

    /// The input without its mode prefix.
    pub fn query(&self) -> &str {
        match self.mode() {
            Mode::Commands | Mode::GoToLine | Mode::Symbols | Mode::WorkspaceSymbols => &self.field.text[1..],
            Mode::Files
            | Mode::LogLevel
            | Mode::History
            | Mode::Tasks
            | Mode::Environment
            | Mode::Recent
            | Mode::Logs
            | Mode::Indentation
            | Mode::IndentSize
            | Mode::Language
            | Mode::Compare
            | Mode::HexCopyAs => &self.field.text,
        }
    }

    /// New rows; the selection goes back to the top.
    pub fn set_rows(&mut self, rows: Vec<Row>) {
        self.rows = rows;
        self.selected = 0;
        self.scroll = 0;
    }

    pub fn selected_row(&self) -> Option<&Row> {
        self.rows.get(self.selected)
    }

    /// Moves the selection by `delta`, clamped, keeping it in view.
    pub fn move_selection(&mut self, delta: isize) {
        if self.rows.is_empty() {
            return;
        }
        self.select(self.selected.saturating_add_signed(delta).min(self.rows.len() - 1));
    }

    pub fn select(&mut self, index: usize) {
        self.selected = index.min(self.rows.len().saturating_sub(1));
        let height = self.height.max(1);
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + height {
            self.scroll = self.selected + 1 - height;
        }
    }

    /// The first row shown and the last such top (what a pixel wheel carries a fraction over).
    pub fn scroll_extent(&self) -> (usize, usize) {
        let max = self.rows.len().saturating_sub(self.height.max(1));
        (self.scroll.min(max), max)
    }

    pub fn scroll_by(&mut self, delta: isize) {
        let mut l = ListScroll {
            top: self.scroll,
            height: self.height,
        };
        l.scroll_by_raw(self.rows.len(), delta);
        self.scroll = l.top;
    }
}

fn pattern(query: &str) -> Pattern {
    Pattern::parse(query, CaseMatching::Smart, Normalization::Smart)
}

/// Rows for the commands matching `query` (by title or by name), best first; all of them,
/// alphabetically, for an empty query. `keys` gives each command's binding label.
pub fn command_rows(query: &str, commands: &[Command], keys: impl Fn(Command) -> Option<String>) -> Vec<Row> {
    let pattern = pattern(query);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    let mut scored: Vec<(u32, Row)> = commands
        .iter()
        .filter_map(|&c| {
            let title = c.title();
            let mut hits = Vec::new();
            let by_title = pattern.indices(Utf32Str::new(&title, &mut buf), &mut matcher, &mut hits);
            let score = match by_title {
                Some(s) => s,
                None => {
                    hits.clear();
                    pattern.score(Utf32Str::new(&c.name(), &mut buf), &mut matcher)?
                }
            };
            Some((
                score,
                Row {
                    label: title,
                    label_hits: sorted(hits),
                    detail: String::new(),
                    detail_hits: Vec::new(),
                    keys: keys(c),
                    icon: None,
                    action: Action::Run(c),
                },
            ))
        })
        .collect();
    scored.sort_by(|(sa, a), (sb, b)| sb.cmp(sa).then_with(|| a.label.cmp(&b.label)));
    scored.into_iter().map(|(_, r)| r).collect()
}

/// Rows for the commands the palette lists: [`command_rows`], with the `recent` commands first in
/// that order while `query` is empty (VS Code's "recently used"), the rest alphabetical.
pub fn command_rows_with_recent(
    query: &str,
    commands: &[Command],
    recent: &[Command],
    keys: impl Fn(Command) -> Option<String>,
) -> Vec<Row> {
    let mut rows = command_rows(query, commands, keys);
    if query.is_empty() {
        // Stable: the commands that aren't recent stay alphabetical.
        rows.sort_by_cached_key(|row| match row.action {
            Action::Run(c) => recent.iter().position(|r| *r == c).unwrap_or(usize::MAX),
            _ => usize::MAX,
        });
    }
    rows
}

/// A recent file's row, as [`FileMatcher::rows`] builds one: the file name, its folder dimmed.
fn recent_file_row(rel: &Path) -> Row {
    Row {
        label: rel
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        label_hits: Vec::new(),
        detail: rel
            .parent()
            .map_or_else(String::new, |p| p.to_string_lossy().into_owned()),
        detail_hits: Vec::new(),
        keys: None,
        icon: None,
        action: Action::Open(rel.to_path_buf()),
    }
}

/// Quick open's rows with the `recent` files first (in that order), then the walk's `rows`
/// without the files a recent row already shows; at most [`MAX_FILE_ROWS`] in all.
pub fn file_rows_with_recent(rows: Vec<Row>, recent: &[PathBuf]) -> Vec<Row> {
    file_rows_with_open(Vec::new(), rows, recent)
}

/// Quick open's rows: the `open` texts' rows (untitled buffers, which no walk finds) first, then
/// [`file_rows_with_recent`]'s; at most [`MAX_FILE_ROWS`] in all.
pub fn file_rows_with_open(open: Vec<Row>, rows: Vec<Row>, recent: &[PathBuf]) -> Vec<Row> {
    let mut out = open;
    out.extend(recent.iter().map(|rel| recent_file_row(rel)));
    out.extend(
        rows.into_iter()
            .filter(|row| !matches!(&row.action, Action::Open(rel) if recent.contains(rel))),
    );
    out.truncate(MAX_FILE_ROWS as usize);
    out
}

/// Rows for an indent size picker: the `INDENT_SIZES` matching `query`, in order, `current`
/// marked "current" and the settings' size (`configured`) "configured" (VS Code's
/// "Configured Tab Size").
pub fn size_rows(query: &str, current: usize, configured: usize) -> Vec<Row> {
    let query = query.trim();
    INDENT_SIZES
        .filter_map(|n| {
            let label = n.to_string();
            let hit = !query.is_empty() && label.starts_with(query);
            if !query.is_empty() && !hit {
                return None;
            }
            let mut marks = Vec::new();
            if n == current {
                marks.push("current");
            }
            if n == configured {
                marks.push("configured");
            }
            Some(Row {
                label,
                label_hits: if hit { vec![0] } else { Vec::new() },
                detail: marks.join(", "),
                detail_hits: Vec::new(),
                keys: None,
                icon: None,
                action: Action::IndentSize(n),
            })
        })
        .collect()
}

/// Rows for "Hex: Copy As…": the formats matching `query` by title, in order (the value one only
/// when `value`), each with an example dimmed after it.
pub fn copy_as_rows(query: &str, value: bool) -> Vec<Row> {
    let pattern = pattern(query);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    crate::hex::CopyFormat::ALL
        .into_iter()
        .filter(|&f| value || f != crate::hex::CopyFormat::Value)
        .filter_map(|f| {
            let mut hits = Vec::new();
            pattern.indices(Utf32Str::new(f.title(), &mut buf), &mut matcher, &mut hits)?;
            Some(Row {
                label: f.title().into(),
                label_hits: sorted(hits),
                detail: f.example().into(),
                detail_hits: Vec::new(),
                keys: None,
                icon: None,
                action: Action::HexCopyAs(f),
            })
        })
        .collect()
}

/// Rows for the symbols matching `query` (by name): document order for an empty query, else best
/// first. Each row's action is the symbol's index in `symbols`.
pub fn symbol_rows(query: &str, symbols: &[crate::symbols::FlatSymbol]) -> Vec<Row> {
    let pattern = pattern(query);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    let mut scored: Vec<(u32, Row)> = symbols
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let mut hits = Vec::new();
            let score = if query.is_empty() {
                0
            } else {
                pattern.indices(Utf32Str::new(&s.name, &mut buf), &mut matcher, &mut hits)?
            };
            Some((
                score,
                Row {
                    label: s.name.clone(),
                    label_hits: sorted(hits),
                    detail: s.container.clone().unwrap_or_default(),
                    detail_hits: Vec::new(),
                    keys: None,
                    icon: Some(crate::symbols::icon(s.kind)),
                    action: Action::GoToSymbol(i),
                },
            ))
        })
        .collect();
    // Stable: equal scores stay in document order.
    scored.sort_by(|(a, _), (b, _)| b.cmp(a));
    scored.into_iter().map(|(_, r)| r).collect()
}

/// Rows for the workspace symbols the server answered for `query`, in its order when `query`
/// is empty, else the ones that also match it locally first (best first, highlighted), the rest
/// after (the server's matching is its own). Detail: the container, then the file relative to
/// `root`. Each row's action is the item's index in `items`.
pub fn workspace_symbol_rows(query: &str, items: &[crate::symbols::WorkspaceItem], root: &Path) -> Vec<Row> {
    let pattern = pattern(query);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    let mut scored: Vec<(Option<u32>, Row)> = items
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut hits = Vec::new();
            let score = if query.is_empty() {
                None
            } else {
                pattern.indices(Utf32Str::new(&s.name, &mut buf), &mut matcher, &mut hits)
            };
            let file = s.path.strip_prefix(root).unwrap_or(&s.path).to_string_lossy();
            let detail = match &s.container {
                Some(c) if !c.is_empty() => format!("{c}  {file}"),
                _ => file.into_owned(),
            };
            (
                score,
                Row {
                    label: s.name.clone(),
                    label_hits: sorted(hits),
                    detail,
                    detail_hits: Vec::new(),
                    keys: None,
                    icon: Some(crate::symbols::icon(s.kind)),
                    action: Action::GoToWorkspaceSymbol(i),
                },
            )
        })
        .collect();
    // Stable: equal scores (and the unmatched) keep the server's order.
    scored.sort_by(|(a, _), (b, _)| b.cmp(a));
    scored.into_iter().map(|(_, r)| r).collect()
}

/// Rows for "Change Language Mode": `languages` matching `query` by name or id, in order,
/// `current` marked.
pub fn language_rows(query: &str, languages: &[Language], current: Language) -> Vec<Row> {
    let pattern = pattern(query);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    languages
        .iter()
        .filter_map(|&lang| {
            let (mut label_hits, mut detail_hits) = (Vec::new(), Vec::new());
            let id = lang.id();
            if !query.is_empty() {
                let by_name = pattern.indices(Utf32Str::new(lang.name(), &mut buf), &mut matcher, &mut label_hits);
                if by_name.is_none() {
                    label_hits.clear();
                    pattern.indices(Utf32Str::new(id, &mut buf), &mut matcher, &mut detail_hits)?;
                }
            }
            let detail = if lang == current {
                format!("({id}) current")
            } else {
                format!("({id})")
            };
            Some(Row {
                label: lang.name().to_string(),
                label_hits: sorted(label_hits),
                // Hits are char indices into the detail, which starts with `(`.
                detail_hits: sorted(detail_hits).into_iter().map(|i| i + 1).collect(),
                detail,
                keys: None,
                icon: None,
                action: Action::Language(lang),
            })
        })
        .collect()
}

/// An open text offered by the compare pickers.
pub struct OpenText {
    pub id: crate::buffer::BufferId,
    pub name: String,
    /// The file's folder (workspace-relative), or `untitled`.
    pub folder: String,
    pub dirty: bool,
}

/// Rows for the compare pickers: the open `texts` matching `query` by name, in order; a dirty
/// one is marked `unsaved`.
pub fn compare_rows(query: &str, texts: &[OpenText]) -> Vec<Row> {
    let pattern = pattern(query);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    texts
        .iter()
        .filter_map(|t| {
            let mut hits = Vec::new();
            if !query.is_empty() {
                pattern.indices(Utf32Str::new(&t.name, &mut buf), &mut matcher, &mut hits)?;
            }
            let mut detail = t.folder.clone();
            if t.dirty {
                if !detail.is_empty() {
                    detail.push_str(" \u{b7} ");
                }
                detail.push_str("unsaved");
            }
            Some(Row {
                label: t.name.clone(),
                label_hits: sorted(hits),
                detail,
                detail_hits: Vec::new(),
                keys: None,
                icon: None,
                action: Action::CompareBuffer(t.id),
            })
        })
        .collect()
}

/// Quick open's rows for the open untitled `texts` matching `query` by name, as
/// [`compare_rows`] shows them; accepting one shows its tab.
pub fn untitled_rows(query: &str, texts: &[OpenText]) -> Vec<Row> {
    let mut rows = compare_rows(query, texts);
    for row in &mut rows {
        if let Action::CompareBuffer(id) = row.action {
            row.action = Action::ShowBuffer(id);
        }
    }
    rows
}

/// Rows for "Set Log Level", `current` marked.
pub fn log_level_rows(query: &str, current: Option<&str>) -> Vec<Row> {
    let pattern = pattern(query);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    LOG_LEVELS
        .iter()
        .filter_map(|&(level, about)| {
            let mut hits = Vec::new();
            pattern.indices(Utf32Str::new(level, &mut buf), &mut matcher, &mut hits)?;
            let detail = if current == Some(level) {
                format!("{about} (current)")
            } else {
                about.to_string()
            };
            Some(Row {
                label: level.to_string(),
                label_hits: sorted(hits),
                detail,
                detail_hits: Vec::new(),
                keys: None,
                icon: None,
                action: Action::SetLogLevel(level),
            })
        })
        .collect()
}

/// Rows for a file's history `entries` (newest first, kept in that order) matching `query`:
/// "3 min ago · 12 KB", the time (UTC) dimmed after it. `now` in ms since the epoch.
pub fn history_rows(query: &str, entries: &[Entry], now: u64) -> Vec<Row> {
    let pattern = pattern(query);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    entries
        .iter()
        .filter_map(|e| {
            let label = format!("{} · {}", history::ago(e.time, now), history::size_label(e.size));
            let detail = history::utc_label(e.time);
            let (mut label_hits, mut detail_hits) = (Vec::new(), Vec::new());
            if !query.is_empty() {
                let by_label = pattern.indices(Utf32Str::new(&label, &mut buf), &mut matcher, &mut label_hits);
                if by_label.is_none() {
                    label_hits.clear();
                    pattern.indices(Utf32Str::new(&detail, &mut buf), &mut matcher, &mut detail_hits)?;
                }
            }
            Some(Row {
                label,
                label_hits: sorted(label_hits),
                detail,
                detail_hits: sorted(detail_hits),
                keys: None,
                icon: None,
                action: Action::History(e.snapshot()),
            })
        })
        .collect()
}

/// Rows for "Run Task": each template matching `query` by name (else by command), best first
/// (all, by name, for an empty query): the name, the command dimmed, where it's defined at the
/// right (`.workspace` / `tasks.toml`).
pub fn task_rows(query: &str, templates: &[Template]) -> Vec<Row> {
    let pattern = pattern(query);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    let mut scored: Vec<(u32, Row)> = templates
        .iter()
        .filter_map(|t| {
            let (mut label_hits, mut detail_hits) = (Vec::new(), Vec::new());
            let detail = t.task.command.replace(['\n', '\r', '\t'], " ");
            let score = match pattern.indices(Utf32Str::new(&t.name, &mut buf), &mut matcher, &mut label_hits) {
                Some(s) => s,
                None => {
                    label_hits.clear();
                    pattern.indices(Utf32Str::new(&detail, &mut buf), &mut matcher, &mut detail_hits)?
                }
            };
            let source = match t.source {
                Source::Workspace => crate::workspace::FILE_NAME,
                Source::User => crate::tasks::templates::FILE_NAME,
            };
            Some((
                score,
                Row {
                    label: t.name.clone(),
                    label_hits: sorted(label_hits),
                    detail,
                    detail_hits: sorted(detail_hits),
                    keys: Some(source.to_string()),
                    icon: None,
                    action: Action::RunTask(t.name.clone()),
                },
            ))
        })
        .collect();
    scored.sort_by(|(sa, a), (sb, b)| sb.cmp(sa).then_with(|| a.label.cmp(&b.label)));
    scored.into_iter().map(|(_, r)| r).collect()
}

/// Rows for "Tasks: Select Environment": "(none)" first, then the `environments` (sorted by name) whose
/// name matches `query`, each with its variables dimmed after it and where it is defined; the
/// `current` one is marked.
pub fn environment_rows(query: &str, environments: &[NamedEnvironment], current: Option<&str>) -> Vec<Row> {
    let pattern = pattern(query);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    let none = std::iter::once(("(none)", "No environment".to_string(), None, None));
    let named = environments.iter().map(|e| {
        let vars: Vec<String> = e.vars.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let source = match e.source {
            Source::Workspace => crate::workspace::FILE_NAME,
            Source::User => crate::tasks::templates::FILE_NAME,
        };
        (e.name.as_str(), vars.join("  "), Some(e.name.clone()), Some(source))
    });
    none.chain(named)
        .filter_map(|(label, detail, name, source)| {
            let mut hits = Vec::new();
            pattern.indices(Utf32Str::new(label, &mut buf), &mut matcher, &mut hits)?;
            let is_current = name.as_deref() == current;
            Some(Row {
                label: label.to_string(),
                label_hits: sorted(hits),
                detail: if is_current {
                    format!("{detail} (current)")
                } else {
                    detail
                },
                detail_hits: Vec::new(),
                keys: source.map(str::to_string),
                icon: None,
                action: Action::SelectEnvironment(name),
            })
        })
        .collect()
}

/// Rows for "Tools: Open Log": the `tools` (in their order) whose name matches `query`, best
/// first, each with what it is dimmed after it.
pub fn log_rows(query: &str, tools: &[Tool]) -> Vec<Row> {
    let pattern = pattern(query);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    let mut scored: Vec<(u32, Row)> = tools
        .iter()
        .filter_map(|tool| {
            let mut hits = Vec::new();
            let score = pattern.indices(Utf32Str::new(tool.name(), &mut buf), &mut matcher, &mut hits)?;
            let detail = match tool {
                Tool::Jed => "jed's own log",
                Tool::Server(_) => "language server",
                Tool::Grammar(_) => "syntax plugin build",
                Tool::Review => "code review requests",
                Tool::Claude => "Claude Code requests",
            };
            Some((
                score,
                Row {
                    label: tool.name().to_string(),
                    label_hits: sorted(hits),
                    detail: detail.into(),
                    detail_hits: Vec::new(),
                    keys: None,
                    icon: None,
                    action: Action::OpenLog(tool.clone()),
                },
            ))
        })
        .collect();
    // Stable: equal scores (an empty query) keep the tools' order.
    scored.sort_by(|(a, _), (b, _)| b.cmp(a));
    scored.into_iter().map(|(_, r)| r).collect()
}

/// Rows for "Open Recent Workspace": each entry (most recent first) matching `query` by folder
/// name, else by path, best first (ties keep the recency order): the folder name, its path with
/// `~` for `home` dimmed, and "open" at the right for one already open in a terminal window.
pub fn recent_rows(query: &str, entries: &[recent::Entry], home: &std::path::Path) -> Vec<Row> {
    let pattern = pattern(query);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    let mut scored: Vec<(u32, Row)> = entries
        .iter()
        .filter_map(|e| {
            let label = recent::folder_name(&e.path);
            let detail = recent::display(&e.path, home);
            let (mut label_hits, mut detail_hits) = (Vec::new(), Vec::new());
            let score = match pattern.indices(Utf32Str::new(&label, &mut buf), &mut matcher, &mut label_hits) {
                Some(s) => s,
                None => {
                    label_hits.clear();
                    pattern.indices(Utf32Str::new(&detail, &mut buf), &mut matcher, &mut detail_hits)?
                }
            };
            Some((
                score,
                Row {
                    label,
                    label_hits: sorted(label_hits),
                    detail,
                    detail_hits: sorted(detail_hits),
                    keys: (e.window.is_some() || e.gui_window).then(|| "open".to_string()),
                    icon: None,
                    action: Action::OpenWorkspace(e.path.clone()),
                },
            ))
        })
        .collect();
    // Stable: equal scores (all of them for an empty query) stay most recent first.
    scored.sort_by(|(sa, _), (sb, _)| sb.cmp(sa));
    scored.into_iter().map(|(_, r)| r).collect()
}

/// A go to line query: `12`, `12:5` or `12,5` (1-based). `None` if it isn't one.
pub fn parse_line(query: &str) -> Option<(usize, Option<usize>)> {
    let query = query.trim();
    let num = |s: &str| s.trim().parse::<usize>().ok().filter(|n| *n > 0);
    match query.split_once([':', ',']) {
        Some((line, col)) => Some((num(line)?, Some(num(col)?))),
        None => Some((num(query)?, None)),
    }
}

/// The file part of a quick open query: drops a `:line[:col]` suffix, also while it's being
/// typed (`main.rs:`, `main.rs:12:`), so the matches don't empty and come back on each `:`.
pub fn file_query(query: &str) -> &str {
    let mut name = query;
    for _ in 0..2 {
        match name.rsplit_once(':') {
            Some((rest, n)) if !rest.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => name = rest,
            _ => break,
        }
    }
    name
}

fn sorted(mut hits: Vec<u32>) -> Vec<usize> {
    hits.sort_unstable();
    hits.dedup();
    hits.into_iter().map(|i| i as usize).collect()
}

/// Quick open's file list: the walk pushes paths in from a blocking task; `nucleo` matches
/// on its own threads. `notify` (given at creation) is called when there's something new to `tick`.
pub struct FileMatcher {
    nucleo: Nucleo<PathBuf>,
    matcher: Matcher,
    query: String,
    /// Set to stop the walk feeding the current list.
    pub cancel: Arc<AtomicBool>,
    /// The walk for the current list has finished.
    pub walked: bool,
    /// Counts walks, so a finished old walk isn't taken for the current one.
    pub generation: u64,
}

impl FileMatcher {
    pub fn new(notify: Arc<dyn Fn() + Sync + Send>) -> Self {
        Self {
            nucleo: Nucleo::new(Config::DEFAULT.match_paths(), notify, None, 1),
            matcher: Matcher::new(Config::DEFAULT.match_paths()),
            query: String::new(),
            cancel: Arc::new(AtomicBool::new(true)),
            walked: false,
            generation: 0,
        }
    }

    /// Empties the list (stopping any walk) and returns what the next walk should push into.
    pub fn restart(&mut self) -> (FileInjector, Arc<AtomicBool>) {
        self.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.nucleo.restart(true);
        self.walked = false;
        self.generation += 1;
        (FileInjector(self.nucleo.injector()), self.cancel.clone())
    }

    /// Stops the walk and drops the list (until the next `restart`).
    pub fn stop(&mut self) {
        self.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        self.nucleo.restart(true);
        self.walked = false;
    }

    pub fn set_query(&mut self, query: &str) {
        if query == self.query {
            return;
        }
        let append = query.starts_with(&self.query);
        self.nucleo
            .pattern
            .reparse(0, query, CaseMatching::Smart, Normalization::Smart, append);
        self.query = query.to_string();
    }

    /// Takes in finished matching without waiting. True while matching is still running.
    pub fn tick(&mut self) -> bool {
        self.nucleo.tick(0).running
    }

    /// Files matched so far, of how many walked.
    pub fn counts(&self) -> (u32, u32) {
        let s = self.nucleo.snapshot();
        (s.matched_item_count(), s.item_count())
    }

    /// The best matches as rows: file name, then its folder.
    pub fn rows(&mut self) -> Vec<Row> {
        let snapshot = self.nucleo.snapshot();
        let pattern = snapshot.pattern().column_pattern(0);
        let n = snapshot.matched_item_count().min(MAX_FILE_ROWS);
        let mut hits = Vec::new();
        snapshot
            .matched_items(0..n)
            .map(|item| {
                let rel = item.data;
                hits.clear();
                pattern.indices(item.matcher_columns[0].slice(..), &mut self.matcher, &mut hits);
                let hits = sorted(std::mem::take(&mut hits));
                let label = rel
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                let detail = rel
                    .parent()
                    .map_or_else(String::new, |p| p.to_string_lossy().into_owned());
                // The haystack is `detail/label`: split the hits between them.
                // nucleo folds some names (CR LF) to fewer chars than the path has.
                let label_start = item.matcher_columns[0].len().saturating_sub(label.chars().count());
                Row {
                    label_hits: hits
                        .iter()
                        .filter(|&&i| i >= label_start)
                        .map(|i| i - label_start)
                        .collect(),
                    detail_hits: hits.iter().copied().filter(|&i| i < detail.chars().count()).collect(),
                    label,
                    detail,
                    keys: None,
                    icon: None,
                    action: Action::Open(rel.clone()),
                }
            })
            .collect()
    }
}

/// Where a walk pushes the files it finds.
pub struct FileInjector(nucleo::Injector<PathBuf>);

impl FileInjector {
    pub fn push(&self, rel: PathBuf) {
        self.0.push(rel, |p, cols| {
            cols[0] = Utf32String::from(p.to_string_lossy().as_ref());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Motion;

    #[test]
    fn prefixes_pick_the_mode() {
        let mut p = Palette::new(Picker::QuickOpen, ">sav");
        assert_eq!((p.mode(), p.query()), (Mode::Commands, "sav"));
        p.field = TextField::new(":12".into());
        assert_eq!((p.mode(), p.query()), (Mode::GoToLine, "12"));
        p.field = TextField::new("main.rs".into());
        assert_eq!((p.mode(), p.query()), (Mode::Files, "main.rs"));
        assert_eq!(Palette::new(Picker::LogLevel, ">x").mode(), Mode::LogLevel);
    }

    #[test]
    fn at_prefix_is_symbols_and_rows_filter_by_name_in_document_order() {
        let p = Palette::new(Picker::QuickOpen, "@ma");
        assert_eq!((p.mode(), p.query()), (Mode::Symbols, "ma"));
        let sym = |name: &str, container: Option<&str>| crate::symbols::FlatSymbol {
            name: name.into(),
            kind: lsp_types::SymbolKind::FUNCTION,
            container: container.map(str::to_string),
            start: crate::buffer::pos::LspPos { line: 0, character: 0 },
        };
        let items = [sym("zeta", None), sym("main", Some("app")), sym("alpha", None)];
        let all = symbol_rows("", &items);
        let names: Vec<&str> = all.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(names, ["zeta", "main", "alpha"]);
        assert_eq!(all[1].detail, "app");
        assert_eq!(all[1].action, Action::GoToSymbol(1));
        let some = symbol_rows("mn", &items);
        assert_eq!(some.len(), 1);
        assert_eq!(some[0].label_hits, [0, 3]);
        // Best match first, not document order: the exact name beats a scattered match.
        let items = [sym("a_b_c_main", None), sym("main", None)];
        let names: Vec<String> = symbol_rows("main", &items).into_iter().map(|r| r.label).collect();
        assert_eq!(names, ["main", "a_b_c_main"]);
    }

    #[test]
    fn hash_prefix_is_workspace_symbols_and_rows_show_container_and_file() {
        let p = Palette::new(Picker::QuickOpen, "#ma");
        assert_eq!((p.mode(), p.query()), (Mode::WorkspaceSymbols, "ma"));
        let item = |name: &str, container: Option<&str>, path: &str| crate::symbols::WorkspaceItem {
            name: name.into(),
            kind: lsp_types::SymbolKind::FUNCTION,
            container: container.map(str::to_string),
            path: PathBuf::from(path),
            start: None,
        };
        let items = [
            item("zeta", None, "/w/src/z.rs"),
            item("a_b_c_main", Some("impl Foo"), "/w/src/a.rs"),
            item("main", None, "/elsewhere/m.rs"),
        ];
        let root = Path::new("/w");
        let all = workspace_symbol_rows("", &items, root);
        let details: Vec<&str> = all.iter().map(|r| r.detail.as_str()).collect();
        assert_eq!(details, ["src/z.rs", "impl Foo  src/a.rs", "/elsewhere/m.rs"]);
        // Best local match first, the server's other rows kept after.
        let some = workspace_symbol_rows("main", &items, root);
        let names: Vec<&str> = some.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(names, ["main", "a_b_c_main", "zeta"]);
        assert_eq!(some[0].action, Action::GoToWorkspaceSymbol(2));
        assert!(some[2].label_hits.is_empty());
    }

    #[test]
    fn task_rows_show_name_command_and_source() {
        let t = |name: &str, command: &str, source| Template {
            name: name.into(),
            task: crate::tasks::Task {
                command: command.into(),
                cwd: None,
                env: Default::default(),
            },
            source,
        };
        let templates = [
            t("build", "cargo build", Source::Workspace),
            t("test", "cargo test\n--all", Source::User),
        ];
        let rows = task_rows("", &templates);
        let shown: Vec<_> = rows
            .iter()
            .map(|r| (r.label.as_str(), r.detail.as_str(), r.keys.as_deref()))
            .collect();
        assert_eq!(
            shown,
            [
                ("build", "cargo build", Some(".workspace")),
                ("test", "cargo test --all", Some("tasks.toml"))
            ]
        );
        assert_eq!(rows[0].action, Action::RunTask("build".into()));
        let rows = task_rows("tst", &templates);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].label.as_str(), rows[0].label_hits.as_slice()),
            ("test", &[0, 2, 3][..])
        );
        // By command when the name doesn't match.
        let rows = task_rows("--all", &templates);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].label_hits.is_empty() && !rows[0].detail_hits.is_empty());
        assert_eq!(Palette::new(Picker::Tasks, ">x").mode(), Mode::Tasks);
    }

    #[test]
    fn log_rows_list_tools_in_order_and_filter_by_name() {
        let tools = [
            Tool::Jed,
            Tool::Server("clangd".into()),
            Tool::Server("rust-analyzer".into()),
        ];
        let rows = log_rows("", &tools);
        let shown: Vec<_> = rows.iter().map(|r| (r.label.as_str(), r.detail.as_str())).collect();
        assert_eq!(
            shown,
            [
                ("jed", "jed's own log"),
                ("clangd", "language server"),
                ("rust-analyzer", "language server")
            ]
        );
        let rows = log_rows("rust", &tools);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].action, Action::OpenLog(tools[2].clone()));
        assert_eq!(rows[0].label_hits, [0, 1, 2, 3]);
    }

    #[test]
    fn recent_rows_show_name_and_tilde_path_in_recency_order() {
        let home = std::path::Path::new("/home/me");
        let mut entries = vec![
            recent::Entry::new("/home/me/src/jed".into()),
            recent::Entry::new("/srv/www".into()),
            recent::Entry::new("/home/me/notes".into()),
        ];
        entries[1].window = Some(crate::termctl::WindowRef("7".into()));
        entries[2].gui_window = true;
        let rows = recent_rows("", &entries, home);
        let shown: Vec<_> = rows
            .iter()
            .map(|r| (r.label.as_str(), r.detail.as_str(), r.keys.as_deref()))
            .collect();
        assert_eq!(
            shown,
            [
                ("jed", "~/src/jed", None),
                ("www", "/srv/www", Some("open")),
                ("notes", "~/notes", Some("open"))
            ]
        );
        assert_eq!(rows[2].action, Action::OpenWorkspace("/home/me/notes".into()));
        let rows = recent_rows("nts", &entries, home);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].label.as_str(), rows[0].label_hits.as_slice()),
            ("notes", &[0, 2, 4][..])
        );
        // By path when the name doesn't match.
        let rows = recent_rows("srv", &entries, home);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].label_hits.is_empty() && rows[0].detail_hits == [1, 2, 3]);
        assert_eq!(Palette::new(Picker::Recent, ">x").mode(), Mode::Recent);
        assert_eq!(Palette::new(Picker::Logs, ">x").mode(), Mode::Logs);
        assert_eq!(Palette::new(Picker::Indentation, ">x").mode(), Mode::Indentation);
        let sizes = Picker::IndentSize {
            buffer: 0,
            kind: SizeKind::Spaces,
        };
        assert_eq!(Palette::new(sizes, ">x").query(), ">x");
    }

    #[test]
    fn commands_match_titles_and_names() {
        let cmds = [
            Command::Save,
            Command::SplitRight,
            Command::Move {
                motion: Motion::Left,
                select: false,
            },
        ];
        let rows = command_rows("save", &cmds, |_| None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "File: Save");
        assert_eq!(rows[0].label_hits, vec![6, 7, 8, 9]);
        let rows = command_rows("view.splitR", &cmds, |_| Some("K".into()));
        assert_eq!(rows[0].action, Action::Run(Command::SplitRight), "matched by name");
        assert_eq!(rows[0].keys.as_deref(), Some("K"));
        let all = command_rows("", &cmds, |_| None);
        let labels: Vec<&str> = all.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["Cursor: Move Left", "File: Save", "View: Split Editor Right"]);
    }

    #[test]
    fn empty_command_query_lists_recent_commands_first() {
        let cmds = [
            Command::Save,
            Command::SplitRight,
            Command::Move {
                motion: Motion::Left,
                select: false,
            },
        ];
        let rows = command_rows_with_recent("", &cmds, &[Command::SplitRight, Command::Save], |_| None);
        let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["View: Split Editor Right", "File: Save", "Cursor: Move Left"]);
        assert_eq!(rows[0].action, Action::Run(Command::SplitRight));
        // A recent command this mode doesn't list is left out; the rest stay alphabetical.
        let rows = command_rows_with_recent("", &cmds, &[Command::Quit, Command::Save], |_| Some("K".into()));
        let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["File: Save", "Cursor: Move Left", "View: Split Editor Right"]);
        assert_eq!(rows[0].keys.as_deref(), Some("K"));
        // A typed query keeps the fuzzy score, not the recency order.
        let rows = command_rows_with_recent("save", &cmds, &[Command::SplitRight], |_| None);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "File: Save");
    }

    fn file_row(rel: &str) -> Row {
        let rel = PathBuf::from(rel);
        Row {
            label: rel.file_name().unwrap().to_string_lossy().into_owned(),
            label_hits: Vec::new(),
            detail: rel.parent().unwrap().to_string_lossy().into_owned(),
            detail_hits: Vec::new(),
            keys: None,
            icon: None,
            action: Action::Open(rel),
        }
    }

    #[test]
    fn empty_file_query_lists_recent_files_first_without_duplicates() {
        let walked = vec![file_row("src/a.rs"), file_row("src/main.rs"), file_row("notes.txt")];
        let recent = [PathBuf::from("notes.txt"), PathBuf::from("src/main.rs")];
        let rows = file_rows_with_recent(walked, &recent);
        let shown: Vec<(&str, &str)> = rows.iter().map(|r| (r.label.as_str(), r.detail.as_str())).collect();
        assert_eq!(shown, [("notes.txt", ""), ("main.rs", "src"), ("a.rs", "src")]);
        assert_eq!(rows[0].action, Action::Open("notes.txt".into()));
        assert_eq!(rows.iter().filter(|r| r.label == "main.rs").count(), 1, "no duplicate");
        let rows = file_rows_with_recent(vec![file_row("a.rs")], &[]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "a.rs");
    }

    #[test]
    fn line_queries() {
        assert_eq!(parse_line("12"), Some((12, None)));
        assert_eq!(parse_line(" 12:5 "), Some((12, Some(5))));
        assert_eq!(parse_line("12,5"), Some((12, Some(5))));
        assert_eq!(parse_line(""), None);
        assert_eq!(parse_line("0"), None);
        assert_eq!(parse_line("x"), None);
        assert_eq!(parse_line("3:"), None);
    }

    #[test]
    fn file_queries_drop_the_position() {
        assert_eq!(file_query("main.rs"), "main.rs");
        assert_eq!(file_query("main.rs:"), "main.rs");
        assert_eq!(file_query("main.rs:12"), "main.rs");
        assert_eq!(file_query("main.rs:12:"), "main.rs");
        assert_eq!(file_query("main.rs:12:5"), "main.rs");
        assert_eq!(file_query("a:b.rs:3"), "a:b.rs");
        assert_eq!(file_query("a:b.rs"), "a:b.rs");
        assert_eq!(file_query(":12"), ":12");
    }

    #[test]
    fn selection_scrolls_and_clamps() {
        let mut p = Palette::new(Picker::LogLevel, "");
        p.set_rows(log_level_rows("", Some("info")));
        assert_eq!(p.rows.len(), 6);
        assert!(p.rows[2].detail.ends_with("(current)"));
        p.height = 2;
        p.move_selection(3);
        assert_eq!((p.selected, p.scroll), (3, 2));
        p.move_selection(10);
        assert_eq!(p.selected, 5);
        p.move_selection(-5);
        assert_eq!((p.selected, p.scroll), (0, 0));
        assert_eq!(log_level_rows("dbg", None)[0].label, "debug");
    }

    /// The wheel adds to the scroll as it stands, clamping after (the height may have grown since).
    #[test]
    fn scroll_by_clamps_and_adds_to_a_stale_top() {
        let mut p = Palette::new(Picker::LogLevel, "");
        p.set_rows(log_level_rows("", None));
        p.height = 2;
        p.scroll_by(100);
        assert_eq!(p.scroll, 4, "the last row at the bottom");
        p.scroll_by(-100);
        assert_eq!(p.scroll, 0);
        p.scroll = 5;
        p.scroll_by(-2);
        assert_eq!(p.scroll, 3, "stale top 5 - 2, not clamped to 4 first");
    }

    #[test]
    fn history_rows_keep_the_order_and_filter() {
        let entry = |time: u64, size: u64, hash: &str| Entry {
            id: format!("{time}"),
            time,
            size,
            hash: hash.repeat(64),
        };
        let now = 1_792_245_789_000;
        let entries = [entry(now - 180_000, 12 * 1024, "a"), entry(now - 7_200_000, 300, "b")];
        let rows = history_rows("", &entries, now);
        let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["3 min ago · 12 KB", "2 hr ago · 300 B"]);
        assert_eq!(rows[0].detail, "2026-10-17 14:00:09 UTC");
        assert_eq!(rows[1].action, Action::History(entries[1].snapshot()));
        let rows = history_rows("300", &entries, now);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label_hits, [11, 12, 13]);
        // The time matches too.
        let rows = history_rows("12:03", &entries, now);
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].detail_hits.is_empty());
    }

    #[test]
    fn size_rows_mark_the_current_and_configured_sizes() {
        let rows = size_rows("", 2, 4);
        let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["1", "2", "3", "4", "5", "6", "7", "8"]);
        assert_eq!(rows[1].detail, "current");
        assert_eq!(rows[3].detail, "configured");
        assert_eq!(size_rows("", 4, 4)[3].detail, "current, configured");
        assert_eq!(rows[7].action, Action::IndentSize(8));
        let typed = size_rows(" 6", 2, 4);
        assert_eq!(typed.len(), 1);
        assert_eq!((typed[0].label.as_str(), typed[0].label_hits.clone()), ("6", vec![0]));
        assert!(size_rows("9", 2, 4).is_empty());
    }

    #[test]
    fn compare_rows_list_open_texts_marking_unsaved_ones() {
        let text = |id, name: &str, folder: &str, dirty| OpenText {
            id,
            name: name.into(),
            folder: folder.into(),
            dirty,
        };
        let texts = [
            text(3, "main.rs", "src", true),
            text(5, "Untitled-1", "untitled", false),
            text(7, "notes.md", "", true),
        ];
        let rows = compare_rows("", &texts);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].action, Action::CompareBuffer(3));
        assert_eq!(rows[0].detail, "src \u{b7} unsaved");
        assert_eq!(rows[1].detail, "untitled");
        assert_eq!(rows[2].detail, "unsaved");
        let by_name = compare_rows("untit", &texts);
        assert_eq!(by_name.len(), 1);
        assert_eq!(by_name[0].action, Action::CompareBuffer(5));
        assert!(!by_name[0].label_hits.is_empty());
        assert!(compare_rows("zzz", &texts).is_empty());
    }

    #[test]
    fn language_rows_filter_by_name_or_id_and_mark_the_current() {
        let all = [
            Language::PlainText,
            Language::Rust,
            Language::ShellScript,
            Language::Cpp,
        ];
        let rows = language_rows("", &all, Language::Rust);
        let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["Plain Text", "Rust", "Shell Script", "C++"]);
        assert_eq!(rows[1].detail, "(rust) current");
        assert_eq!(rows[1].action, Action::Language(Language::Rust));
        let by_name = language_rows("rus", &all, Language::PlainText);
        assert_eq!(by_name.len(), 1);
        assert_eq!(by_name[0].label_hits, vec![0, 1, 2]);
        let by_id = language_rows("cpp", &all, Language::PlainText);
        assert_eq!(by_id.len(), 1);
        assert!(by_id[0].label_hits.is_empty() && !by_id[0].detail_hits.is_empty());
        assert!(language_rows("zzz", &all, Language::Rust).is_empty());
    }

    /// `fit` keeps at least one row and pulls the scroll back to the last full page.
    #[test]
    fn fit_clamps_the_scroll() {
        let mut p = Palette::new(Picker::QuickOpen, ">");
        p.rows = command_rows("", &Command::all(), |_| None);
        let n = p.rows.len();
        assert!(n > 10);
        p.scroll = n;
        p.fit(6);
        assert_eq!((p.height, p.scroll), (6, n - 6));
        p.fit(0);
        assert_eq!(p.height, 1);
    }
}
