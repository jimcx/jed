//! Editor settings: the `[settings]` table shared by the user's `~/.config/jed/settings.toml` and a
//! workspace's `.workspace`, and how the two layer over the defaults.
//!
//! | key                | type | default   | what it does                                                   |
//! |--------------------|------|-----------|----------------------------------------------------------------|
//! | `tab_width`        | int  | 4         | Columns per tab stop (0 is ignored)                            |
//! | `insert_spaces`    | bool | true      | Tab inserts spaces                                             |
//! | `tabs_at_bottom`  | bool | false     | Dock each group's tab bar at the bottom of the group           |
//! | `touch_layout`    | bool | false     | The touch layout: padded 3-row tab bars (`--touch` also sets it) |
//! | `breadcrumbs`     | bool | false     | A row above each editor: the file's path and the symbols enclosing the cursor |
//! | `sticky_scroll`  | bool | false     | The enclosing scopes' first lines pinned at an editor's top while scrolling |
//! | `detect_indentation` | bool | true    | A file's own indentation (spaces / tabs, size) overrides the two above |
//! | `syntax_max_bytes` | int  | 8388608   | No parse tree (no highlighting) past this size; 0: never parse |
//! | `auto_close_pairs` | bool | true      | Brackets/quotes auto-close, type over, delete in pairs, wrap   |
//! | `auto_indent`      | bool | true      | Enter indents; a closing bracket first on a line outdents it    |
//! | `match_brackets`   | bool | true      | Highlight the bracket next to the cursor and its partner       |
//! | `selection_highlight` | bool | true   | Highlight the selected text's other occurrences; count them in the status bar |
//! | `semantic_highlighting` | str | `"on"` | The language server's semantic colours (and clangd's dimmed inactive code) over tree-sitter's: `on` or `off` |
//! | `quick_suggestions`| bool | true      | Typing a word asks the language server for completions         |
//! | `word_based_suggestions` | bool | true | Ctrl+Space and quick suggestions offer the words of open buffers (same language) where no language server answers |
//! | `render_whitespace`| str  | `"all"`   | Draw spaces `·` / tabs `→`: `none` `boundary` `selection` `trailing` `all` |
//! | `word_wrap`       | str  | `"off"`   | Wrap long lines at the editor's width: `off` or `on` (the touch layout: `on` unless set) |
//! | `cursor_style`     | str  | `"line"`  | The cursor's shape: `line` (a bar), `block` or `underline`     |
//! | `cursor_blinking`  | bool | true      | The cursor blinks                                              |
//! | `hex_bytes_per_line` | int | 32       | A hex tab's widest row: a power of two from 1 to 64            |
//! | `hex_group_bytes`  | int  | 1         | The hex column's byte grouping at start (`xxd -g`): 1, 2, 4 or 8 |
//! | `hex_byte_order`   | str  | `"little"` | The hex data inspector's starting byte order: `little` or `big` |
//! | `rulers`           | int list | unset | Columns drawn as a thin vertical line behind the text; unset, `git-commit` has `[72]` (`[]` turns it off) |
//! | `scrollback`       | int  | 5000      | Lines kept above the screen, for shell and task tabs            |
//! | `spell_check_scope` | str | `"all"` | What the spell checker looks at: `all` (comments, strings, identifiers), `comments_and_strings` or `off` |
//! | `spell_check_min_length` | int | 3 | Words shorter than this are not checked                    |
//! | `spell_check_problems` | bool | false | Misspellings are listed in the Problems panel               |
//! | `spell_check_language` | str | `"en_AU"` | The dictionary (Hunspell name; docs/spell-check.md)      |
//! | `spell_check_ignore_words` | str list | `[]` | Extra words accepted everywhere (case-insensitive)   |
//! | `spell_check_off_languages` | str list | `[]` | Language ids not spell-checked, e.g. `["log"]`       |
//! | `mouse_wheel_scroll_lines` | int | 3 | Lines one wheel notch scrolls, 1 to 100 (jed-gui only) |
//! | `smooth_scrolling` | bool | true | Animate scrolls a command causes, about 120 ms (jed-gui only) |
//! | `scrollback_compression` | bool | true  | Keep old scrollback lines zstd-compressed (less memory)     |
//! | `replace_untouched_tab` | bool | false | Opening a file closes the active tab if it was never edited or saved |
//! | `font_family` | str | `"monospace"` | The GUI's editor font (jed-gui only; a family name, or `monospace` for the system's monospace font; a missing family falls back to it; ligatures off) |
//! | `font_size` | float | 14 | The GUI's editor font size in points, 6 to 96 (jed-gui only) |
//! | `review_drafts_on_forge` | bool | true | A saved review comment goes to the forge's pending review     |
//! | `[lsp] idle_stop_minutes` | int | 60 | Stop the language servers after this long without input, restart them on the next (0: never). Its own key beside `[lsp.<id>]`, not under `[settings]`; `.workspace`'s wins |
//!
//! Precedence, per key: defaults ← `settings.toml` ← `.workspace` (`layer`). `[window]` (`title`, `status_bar`) layers the same way (`WindowConfig::layered`).
//!
//! Errors: in `settings.toml` an unknown key or a value of the wrong type (or out of range, as a
//! `hex_bytes_per_line` that isn't a power of two from 1 to 64) is reported and skipped,
//! the other keys still apply (VS Code warns about unknown settings and ignores them); a TOML syntax
//! error keeps the defaults. `.workspace` is stricter (`deny_unknown_fields`): any error rejects the
//! whole file and keeps its last good version, since it also holds the commands trust covers.
//!
//! Adding a setting: a field in `edit::Settings` (and its default), an `Option` field here, a line in
//! `apply`, a row in the table above, a line in `TEMPLATE` and the field in
//! `template_lists_every_key_at_its_default`'s literal (it won't compile until then).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::edit::{CursorStyle, RenderWhitespace, SemanticHighlighting, Settings, SpellScope, WordWrap};
use crate::workspace::config::{LspServer, WindowConfig};

pub const FILE_NAME: &str = "settings.toml";

/// Settings a file sets; `None` leaves the value below it (see `layer`).
#[derive(Debug, Default, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct SettingsOverrides {
    pub tab_width: Option<usize>,
    pub insert_spaces: Option<bool>,
    /// Guess spaces / tabs and the indent size from a file's text on load (VS Code's
    /// `editor.detectIndentation`).
    pub detect_indentation: Option<bool>,
    /// No parse tree (so no highlighting) for buffers bigger than this; 0 turns parsing off.
    pub syntax_max_bytes: Option<usize>,
    /// Brackets and quotes auto-close, type over and delete in pairs, and wrap a selection.
    pub auto_close_pairs: Option<bool>,
    /// Enter keeps / adds / removes indentation; a closing bracket typed first on a line outdents
    /// it (VS Code's `editor.autoIndent`, off = `none`).
    pub auto_indent: Option<bool>,
    /// Highlight the bracket at the cursor and its partner (VS Code's `editor.matchBrackets`).
    pub match_brackets: Option<bool>,
    /// Highlight the selected text's other occurrences (VS Code's `editor.selectionHighlight`).
    pub selection_highlight: Option<bool>,
    /// The server's semantic tokens drawn over tree-sitter's colours (VS Code's `editor.semanticHighlighting.enabled`).
    pub semantic_highlighting: Option<SemanticHighlighting>,
    /// Typing a word char asks for completions (VS Code's `editor.quickSuggestions`, code only).
    pub quick_suggestions: Option<bool>,
    /// Words of the open buffers as completions without a server (VS Code's `editor.wordBasedSuggestions`).
    pub word_based_suggestions: Option<bool>,
    /// Which whitespace is drawn as `·` / `→` (VS Code's `editor.renderWhitespace`).
    pub render_whitespace: Option<RenderWhitespace>,
    /// Whether long lines wrap at the editor's width (VS Code's `editor.wordWrap`).
    pub word_wrap: Option<WordWrap>,
    /// Dock each group's tab bar at the bottom of the group.
    pub tabs_at_bottom: Option<bool>,
    /// The touch layout (`--touch` wins); no per-language override.
    pub touch_layout: Option<bool>,
    /// The path and enclosing symbols row above each text editor.
    pub breadcrumbs: Option<bool>,
    /// The enclosing scopes' first lines pinned at the top of each text editor.
    pub sticky_scroll: Option<bool>,
    /// The cursor's shape (VS Code's `editor.cursorStyle`; `line` is its default bar).
    pub cursor_style: Option<CursorStyle>,
    /// The cursor blinks (VS Code's `editor.cursorBlinking`, here only on or off).
    pub cursor_blinking: Option<bool>,
    /// A hex tab's widest row in bytes; anything but a power of two from 1 to 64 is an error.
    #[serde(deserialize_with = "hex_bytes_per_line")]
    pub hex_bytes_per_line: Option<usize>,
    /// The hex column's starting byte grouping; anything but 1, 2, 4 or 8 is an error.
    #[serde(deserialize_with = "hex_group_bytes")]
    pub hex_group_bytes: Option<usize>,
    /// The hex data inspector's starting byte order: `little` or `big`.
    pub hex_byte_order: Option<crate::hex::ByteOrder>,
    /// Columns that get a vertical ruler line (VS Code's `editor.rulers`); set, even to `[]`, it
    /// replaces a language's own default (`git-commit`: 72).
    pub rulers: Option<Vec<usize>>,
    /// Lines kept above the screen for a shell tab or a task run (VS Code's
    /// `terminal.integrated.scrollback`), read when the run is created.
    pub scrollback: Option<usize>,
    /// What the spell checker checks (`all` / `comments_and_strings` / `off`).
    pub spell_check_scope: Option<SpellScope>,
    /// Words shorter than this are not spell-checked.
    pub spell_check_min_length: Option<usize>,
    /// Misspellings are listed in the Problems panel.
    pub spell_check_problems: Option<bool>,
    /// The spell checker's dictionary: a Hunspell language name (`en_AU`, `de_DE`, ...).
    #[serde(deserialize_with = "spell_check_language")]
    pub spell_check_language: Option<String>,
    /// Extra words the spell checker accepts, besides the dictionary files.
    pub spell_check_ignore_words: Option<Vec<String>>,
    /// Language ids the spell checker skips (a `.workspace` list replaces the user's).
    pub spell_check_off_languages: Option<Vec<String>>,
    /// Keep old scrollback lines compressed (less memory, a little CPU), read when the run is created.
    pub scrollback_compression: Option<bool>,
    /// Lines one wheel notch scrolls in the GUI (1 to 100), `mouse_wheel_scroll_lines`.
    pub mouse_wheel_scroll_lines: Option<usize>,
    /// Animate command-driven scrolls in the GUI, `smooth_scrolling`.
    pub smooth_scrolling: Option<bool>,
    /// Opening a file closes the active tab if it was never edited or saved.
    pub replace_untouched_tab: Option<bool>,
    /// Saved review comments go to the forge's pending review.
    pub review_drafts_on_forge: Option<bool>,
    /// The GUI's editor font family.
    pub font_family: Option<String>,
    /// The GUI's editor font size in points.
    pub font_size: Option<f32>,
}

fn spell_check_language<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let name = String::deserialize(d)?;
    if crate::spellcheck::valid_language(&name) {
        Ok(Some(name))
    } else {
        Err(serde::de::Error::custom(format!(
            "must be a dictionary name such as \"en_AU\", not \"{name}\""
        )))
    }
}

/// A power of two from 1 to `max`, else an error saying so.
fn pow2_up_to<'de, D: serde::Deserializer<'de>>(d: D, max: usize) -> Result<Option<usize>, D::Error> {
    let n = usize::deserialize(d)?;
    if n.is_power_of_two() && n <= max {
        Ok(Some(n))
    } else {
        Err(serde::de::Error::custom(format!(
            "must be a power of two from 1 to {max}, not {n}"
        )))
    }
}

fn hex_group_bytes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<usize>, D::Error> {
    pow2_up_to(d, crate::hex::MAX_GROUP)
}

fn hex_bytes_per_line<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<usize>, D::Error> {
    pow2_up_to(d, crate::hex::MAX_BYTES_PER_ROW)
}

impl SettingsOverrides {
    /// Sets every key this names on `s`.
    pub fn apply(&self, s: &mut Settings) {
        if let Some(w) = self.tab_width.filter(|w| *w > 0) {
            s.tab_width = w;
        }
        if let Some(sp) = self.insert_spaces {
            s.insert_spaces = sp;
        }
        if let Some(on) = self.detect_indentation {
            s.detect_indentation = on;
        }
        if let Some(max) = self.syntax_max_bytes {
            s.syntax_max_bytes = max;
        }
        if let Some(on) = self.auto_close_pairs {
            s.auto_close_pairs = on;
        }
        if let Some(on) = self.auto_indent {
            s.auto_indent = on;
        }
        if let Some(on) = self.match_brackets {
            s.match_brackets = on;
        }
        if let Some(on) = self.selection_highlight {
            s.selection_highlight = on;
        }
        if let Some(mode) = self.semantic_highlighting {
            s.semantic_highlighting = mode;
        }
        if let Some(on) = self.quick_suggestions {
            s.quick_suggestions = on;
        }
        if let Some(on) = self.word_based_suggestions {
            s.word_based_suggestions = on;
        }
        if let Some(mode) = self.render_whitespace {
            s.render_whitespace = mode;
        }
        if let Some(on) = self.tabs_at_bottom {
            s.tabs_at_bottom = on;
        }
        if let Some(on) = self.touch_layout {
            s.touch_layout = on;
        }
        if let Some(on) = self.breadcrumbs {
            s.breadcrumbs = on;
        }
        if let Some(on) = self.sticky_scroll {
            s.sticky_scroll = on;
        }
        if let Some(mode) = self.word_wrap {
            s.word_wrap = mode;
        }
        if let Some(style) = self.cursor_style {
            s.cursor_style = style;
        }
        if let Some(on) = self.cursor_blinking {
            s.cursor_blinking = on;
        }
        if let Some(r) = &self.rulers {
            s.rulers = Some(r.clone());
        }
        if let Some(n) = self.hex_bytes_per_line {
            s.hex_bytes_per_line = n;
        }
        if let Some(n) = self.hex_group_bytes {
            s.hex_group_bytes = n;
        }
        if let Some(o) = self.hex_byte_order {
            s.hex_byte_order = o;
        }
        if let Some(n) = self.scrollback {
            s.scrollback = n;
        }
        if let Some(n) = self.mouse_wheel_scroll_lines {
            s.mouse_wheel_scroll_lines = n.clamp(1, 100);
        }
        if let Some(on) = self.smooth_scrolling {
            s.smooth_scrolling = on;
        }
        if let Some(scope) = self.spell_check_scope {
            s.spell_check_scope = scope;
        }
        if let Some(n) = self.spell_check_min_length {
            s.spell_check_min_length = n;
        }
        if let Some(on) = self.spell_check_problems {
            s.spell_check_problems = on;
        }
        if let Some(language) = &self.spell_check_language {
            s.spell_check_language = language.clone();
        }
        if let Some(words) = &self.spell_check_ignore_words {
            s.spell_check_ignore_words = words.clone();
        }
        if let Some(ids) = &self.spell_check_off_languages {
            s.spell_check_off_languages = ids.clone();
        }
        if let Some(on) = self.scrollback_compression {
            s.scrollback_compression = on;
        }
        if let Some(on) = self.replace_untouched_tab {
            s.replace_untouched_tab = on;
        }
        if let Some(on) = self.review_drafts_on_forge {
            s.review_drafts_on_forge = on;
        }
        if let Some(family) = &self.font_family {
            s.font_family = family.clone();
        }
        if let Some(size) = self.font_size {
            s.font_size = size.clamp(6.0, 96.0);
        }
    }
}

/// The settings in effect: defaults, then the user's `settings.toml`, then `.workspace`, per key.
pub fn layer(user: &SettingsOverrides, workspace: &SettingsOverrides) -> Settings {
    let mut s = Settings::default();
    user.apply(&mut s);
    workspace.apply(&mut s);
    s
}

/// The user's `settings.toml`: what it sets, and a message per problem found loading it.
#[derive(Debug, Default, Clone)]
pub struct UserSettings {
    pub overrides: SettingsOverrides,
    /// `[lsp.<language id>]`: the user's language servers (the ids are checked by `main`, once the
    /// syntax plugins are registered: see `lsp::config::user_servers`).
    pub lsp: BTreeMap<String, LspServer>,
    /// `[window]`: layered under `.workspace`'s (`Workspace::window_title` / `status_bar`).
    pub window: WindowConfig,
    /// `[lsp] idle_stop_minutes` (0 = never): layered under `.workspace`'s (`Workspace::lsp_idle_stop`).
    pub lsp_idle_stop_minutes: Option<u64>,
    pub errors: Vec<String>,
}

/// Blocking: call before the UI starts (as `main` does) or from `spawn_blocking`.
/// A missing file is no settings and no error.
pub fn load(path: &Path) -> UserSettings {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => UserSettings::default(),
        Err(e) => UserSettings {
            overrides: SettingsOverrides::default(),
            lsp: BTreeMap::new(),
            window: WindowConfig::default(),
            lsp_idle_stop_minutes: None,
            errors: vec![format!("{FILE_NAME}: {e}")],
        },
    }
}

/// Blocking, for a live reload. Like `load`, but a file that can't be read or parsed at all is an
/// `Err`, so the caller keeps the last good settings (as a `.workspace` reload does); problems in
/// single keys still apply the rest, reported.
pub fn reload(path: &Path) -> Result<UserSettings, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => table(&text).map(config),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(UserSettings::default()),
        Err(e) => Err(format!("{FILE_NAME}: {e}")),
    }
}

/// Blocking. Writes `TEMPLATE` to `path` (creating its directory) unless the file exists; never
/// overwrites one, even if it appears meanwhile (`create_new`).
pub fn create_if_missing(path: &Path) -> Result<std::path::PathBuf, String> {
    use std::io::Write;
    let fail = |e: std::io::Error| format!("Can't create {}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    match std::fs::OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut f) => f.write_all(TEMPLATE.as_bytes()).map_err(fail)?,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(fail(e)),
    }
    Ok(path.to_path_buf())
}

/// Parses `settings.toml`, skipping (and reporting) unknown keys and badly typed values.
pub fn parse(text: &str) -> UserSettings {
    match table(text) {
        Ok(table) => config(table),
        Err(error) => UserSettings {
            overrides: SettingsOverrides::default(),
            lsp: BTreeMap::new(),
            window: WindowConfig::default(),
            lsp_idle_stop_minutes: None,
            errors: vec![error],
        },
    }
}

/// The file's TOML, or the message for a syntax error (the whole file is then unusable).
fn table(text: &str) -> Result<toml::Table, String> {
    toml::from_str(text).map_err(|e| match e.span() {
        Some(at) => {
            let line = text[..at.start.min(text.len())].matches('\n').count() + 1;
            format!("{FILE_NAME}: line {line}: {}", e.message().trim_end())
        }
        None => format!("{FILE_NAME}: {}", e.message().trim_end()),
    })
}

/// A parsed file's `[settings]` and `[lsp.<id>]` tables, reporting what it can't use.
fn config(table: toml::Table) -> UserSettings {
    let mut errors = Vec::new();
    let mut settings = toml::Table::new();
    let mut lsp = BTreeMap::new();
    let mut window = WindowConfig::default();
    let mut lsp_idle_stop_minutes = None;
    for (key, value) in table {
        match (key.as_str(), value) {
            ("settings", toml::Value::Table(t)) => settings = t,
            ("settings", _) => errors.push(format!("{FILE_NAME}: `settings` must be a table")),
            // Each server on its own, so one bad entry doesn't lose the others.
            ("lsp", toml::Value::Table(t)) => {
                for (id, entry) in t {
                    if id == crate::workspace::config::IDLE_STOP_KEY {
                        match entry {
                            toml::Value::Integer(n) if n >= 0 => lsp_idle_stop_minutes = Some(n as u64),
                            _ => errors.push(format!(
                                "{FILE_NAME}: [lsp] `{id}` must be a whole number of minutes (0 = never)"
                            )),
                        }
                        continue;
                    }
                    match entry.try_into::<LspServer>() {
                        Ok(server) => {
                            lsp.insert(id, server);
                        }
                        Err(e) => errors.push(format!(
                            "{FILE_NAME}: [lsp.{}]: {}",
                            crate::lsp::toml_key(&id),
                            e.message().trim_end()
                        )),
                    }
                }
            }
            // Each key on its own, like [settings].
            ("window", toml::Value::Table(t)) => {
                for (k, v) in t {
                    let one = toml::Value::Table(toml::Table::from_iter([(k.clone(), v)]));
                    match one.try_into::<WindowConfig>() {
                        Ok(w) => window = window.layered(&w),
                        Err(e) if e.message().starts_with("unknown field") => {
                            errors.push(format!("{FILE_NAME}: unknown [window] key `{k}`"))
                        }
                        Err(e) => errors.push(format!("{FILE_NAME}: [window] `{k}`: {}", e.message().trim_end())),
                    }
                }
            }
            ("window", _) => errors.push(format!("{FILE_NAME}: `window` must be a table")),
            ("lsp", _) => errors.push(format!("{FILE_NAME}: `lsp` must be a table of [lsp.<language id>]")),
            (_, toml::Value::Table(_)) => errors.push(format!("{FILE_NAME}: unknown table [{key}]")),
            _ => errors.push(format!("{FILE_NAME}: `{key}` belongs under [settings]")),
        }
    }
    // Each key on its own, so one bad key doesn't lose the others.
    settings.retain(|key, value| {
        let one = toml::Table::from_iter([(key.to_string(), value.clone())]);
        match toml::Value::Table(one).try_into::<SettingsOverrides>() {
            Ok(_) => true,
            Err(e) if e.message().starts_with("unknown field") => {
                errors.push(format!("{FILE_NAME}: unknown setting `{key}`"));
                false
            }
            Err(e) => {
                errors.push(format!("{FILE_NAME}: `{key}`: {}", e.message().trim_end()));
                false
            }
        }
    });
    let overrides = toml::Value::Table(settings)
        .try_into()
        .unwrap_or_else(|e: toml::de::Error| {
            errors.push(format!("{FILE_NAME}: {}", e.message().trim_end()));
            SettingsOverrides::default()
        });
    UserSettings {
        overrides,
        lsp,
        window,
        lsp_idle_stop_minutes,
        errors,
    }
}

/// What "Preferences: Open User Settings" writes when there's no `settings.toml` yet: every key,
/// commented out, at its default.
pub const TEMPLATE: &str = "\
# jed user settings. Uncomment a line to change it.
# A workspace's .workspace [settings] table overrides these, key by key.
# Changes apply as soon as the file is saved.

[settings]
# tab_width = 4
# insert_spaces = true
# detect_indentation = true  # a file's own indentation overrides the two above
# syntax_max_bytes = 8388608
# auto_close_pairs = true
# auto_indent = true
# match_brackets = true
# selection_highlight = true  # highlight the selected text's other occurrences
# semantic_highlighting = \"on\"  # on or off
# quick_suggestions = true
# word_based_suggestions = true  # words of open buffers where no language server answers
# render_whitespace = \"all\"  # none, boundary, selection, trailing or all
# word_wrap = \"off\"  # off or on
# tabs_at_bottom = false  # dock each group's tab bar at the bottom
# touch_layout = false  # padded 3-row tab bars for a touch screen (jed --touch sets it too)
# breadcrumbs = false  # a row above each editor: the file's path and the symbols around the cursor
# sticky_scroll = false  # pin the enclosing scopes' first lines at an editor's top while scrolling
# cursor_style = \"line\"  # line, block or underline
# cursor_blinking = true
# rulers = []  # columns that get a vertical line, e.g. [80, 120]; unset, git commit messages get 72 (set, even [], replaces it)
# hex_bytes_per_line = 32  # a hex tab's widest row: 1, 2, 4, 8, 16, 32 or 64 bytes
# hex_group_bytes = 1  # the hex column's starting byte grouping: 1, 2, 4 or 8 (xxd -g)
# hex_byte_order = \"little\"  # the hex data inspector's starting byte order: little or big
# scrollback = 5000  # lines kept above the screen, for shell and task tabs
# spell_check_scope = \"all\"  # all (comments, strings, identifiers), comments_and_strings or off
# spell_check_min_length = 3  # shorter words are not checked
# spell_check_problems = false  # list misspellings in the Problems panel
# spell_check_language = \"en_AU\"  # the dictionary: en_AU ships, others via scripts/fetch-dictionary
# spell_check_ignore_words = []  # extra accepted words, e.g. [\"tokio\"]; more in dictionary.txt
# spell_check_off_languages = []  # language ids not checked, e.g. [\"log\"]
# mouse_wheel_scroll_lines = 3  # jed-gui only: lines one wheel notch scrolls (1 to 100)
# smooth_scrolling = true  # jed-gui only: animate scrolls a command causes (about 120 ms)
# scrollback_compression = true  # keep old scrollback lines compressed: less memory, a little CPU
# replace_untouched_tab = false  # opening a file closes the active tab if it was never edited or saved
# review_drafts_on_forge = true  # a saved review comment goes to the forge's pending review
# font_family = \"monospace\"  # jed-gui only: the editor font
# font_size = 14  # jed-gui only: the editor font size in points (6 to 96)

# The language server for a language id (a built-in one's, such as python, or a syntax plugin's),
# in every workspace. A trusted .workspace [lsp.<id>] wins over this; this wins over the built-in
# clangd, ty, rust-analyzer and sourcekit-lsp. command: a name on PATH; args and init_options are optional.
# Tells several jed windows apart; a .workspace [window] wins over this, key by key.
# [window]
# title = \"my project\"  # the window title is \"jed <title>\" instead of the root's path
# status_bar = \"blue\"  # red, orange, yellow, green, cyan, blue, purple, magenta, grey or auto
# title_bar = true  # a row at the top: \"jed <root>\" (or the title above) and the buttons below
# Buttons at the title bar's far right: a palette command (its id) or a task, and an optional label.
# [[window.buttons]]
# command = \"file.save\"
# label = \"S\"  # the text shown; default is the command's title or the task's name
# [[window.buttons]]
# task = \"build\"

# Stop the language servers after this many minutes without input (they restart on the next
# key or click, documents reopened); 0 = never. A .workspace [lsp] idle_stop_minutes wins.
# [lsp]
# idle_stop_minutes = 60

# [lsp.lua]
# command = \"lua-language-server\"
# args = []
# init_options = { }
";

#[cfg(test)]
mod tests {
    use super::*;

    fn set(text: &str) -> SettingsOverrides {
        let u = parse(text);
        assert_eq!(u.errors, Vec::<String>::new());
        u.overrides
    }

    #[test]
    fn lsp_entries_are_read_each_on_its_own() {
        let u = parse(
            "[lsp.lua]\ncommand = \"lua-language-server\"\nargs = [\"-v\"]\ninit_options = { a = 1 }\n\
             [lsp.bad]\nargs = []\n[lsp.python]\ncommand = \"pyright\"\nnope = 1\n[settings]\ntab_width = 2\n",
        );
        assert_eq!(u.lsp.keys().collect::<Vec<_>>(), ["lua"]);
        assert_eq!(u.lsp["lua"].args, ["-v"]);
        assert!(u.lsp["lua"].init_options.is_some());
        assert_eq!(u.overrides.tab_width, Some(2));
        assert_eq!(u.errors.len(), 2, "{:?}", u.errors);
        assert!(
            u.errors
                .iter()
                .any(|e| e.contains("[lsp.bad]") && e.contains("command"))
        );
        assert!(u.errors.iter().any(|e| e.contains("[lsp.python]")));
        assert!(parse("lsp = 1").errors[0].contains("`lsp` must be a table"));
        // The template's example parses once uncommented.
        assert!(
            parse(&TEMPLATE.replace("# [lsp.", "[lsp.").replace("# command", "command"),)
                .lsp
                .contains_key("lua")
        );
        let t = parse(
            &TEMPLATE
                .replace("# [lsp]", "[lsp]")
                .replace("# idle_stop_minutes", "idle_stop_minutes"),
        );
        assert_eq!(
            (t.lsp_idle_stop_minutes, t.errors.len()),
            (Some(60), 0),
            "{:?}",
            t.errors
        );
    }

    #[test]
    fn idle_stop_minutes_sits_beside_the_servers() {
        let u = parse("[lsp]\nidle_stop_minutes = 5\n[lsp.rust]\ncommand = \"ra\"\n");
        assert_eq!(u.errors, Vec::<String>::new());
        assert_eq!(u.lsp_idle_stop_minutes, Some(5));
        assert_eq!(u.lsp.keys().collect::<Vec<_>>(), ["rust"], "not read as a server");
        assert_eq!(parse("[lsp]\nidle_stop_minutes = 0\n").lsp_idle_stop_minutes, Some(0));
        assert_eq!(parse("").lsp_idle_stop_minutes, None);
        for bad in ["\"sixty\"", "-1", "1.5", "true", "{ command = \"x\" }"] {
            let u = parse(&format!(
                "[lsp.rust]\ncommand = \"ra\"\n[lsp]\nidle_stop_minutes = {bad}\n"
            ));
            assert_eq!(u.lsp_idle_stop_minutes, None, "{bad}");
            assert_eq!(u.errors.len(), 1, "{bad}: {:?}", u.errors);
            assert!(
                u.errors[0].contains("[lsp] `idle_stop_minutes` must be a whole number"),
                "{bad}"
            );
        }
        // The servers still load next to a bad value.
        let u = parse("[lsp]\nidle_stop_minutes = \"x\"\n[lsp.rust]\ncommand = \"ra\"\n");
        assert!(u.lsp.contains_key("rust"));
        // A reload reads it too.
        assert_eq!(reload_text("[lsp]\nidle_stop_minutes = 7\n"), Some(7));
    }

    fn reload_text(text: &str) -> Option<u64> {
        config(table(text).unwrap()).lsp_idle_stop_minutes
    }

    #[test]
    fn parses_every_key() {
        let o = set(
            "[settings]\ntab_width = 2\ninsert_spaces = false\nsyntax_max_bytes = 10\nauto_close_pairs = false\n\
             detect_indentation = false\nauto_indent = false\nmatch_brackets = false\nselection_highlight = false\nsemantic_highlighting = \"off\"\nquick_suggestions = false\nword_based_suggestions = false\n\
             render_whitespace = \"trailing\"\n\
             cursor_style = \"block\"\ncursor_blinking = false\nhex_bytes_per_line = 16\nhex_group_bytes = 4\nhex_byte_order = \"big\"\nrulers = [80, 100]\n\
             scrollback = 50\nword_wrap = \"on\"\ntabs_at_bottom = true\ntouch_layout = true\nbreadcrumbs = true\nsticky_scroll = true\n\
             spell_check_scope = \"comments_and_strings\"\nspell_check_min_length = 4\nspell_check_problems = true\n\
             spell_check_language = \"en_AU\"\nspell_check_ignore_words = [\"a\"]\nspell_check_off_languages = [\"log\"]\n",
        );
        assert_eq!(
            o,
            SettingsOverrides {
                tab_width: Some(2),
                insert_spaces: Some(false),
                detect_indentation: Some(false),
                syntax_max_bytes: Some(10),
                auto_close_pairs: Some(false),
                auto_indent: Some(false),
                match_brackets: Some(false),
                selection_highlight: Some(false),
                semantic_highlighting: Some(SemanticHighlighting::Off),
                quick_suggestions: Some(false),
                word_based_suggestions: Some(false),
                render_whitespace: Some(RenderWhitespace::Trailing),
                cursor_style: Some(CursorStyle::Block),
                cursor_blinking: Some(false),
                hex_bytes_per_line: Some(16),
                hex_group_bytes: Some(4),
                hex_byte_order: Some(crate::hex::ByteOrder::Big),
                rulers: Some(vec![80, 100]),
                scrollback: Some(50),
                scrollback_compression: None,
                mouse_wheel_scroll_lines: None,
                smooth_scrolling: None,
                replace_untouched_tab: None,
                review_drafts_on_forge: None,
                font_family: None,
                font_size: None,
                word_wrap: Some(WordWrap::On),
                tabs_at_bottom: Some(true),
                touch_layout: Some(true),
                breadcrumbs: Some(true),
                sticky_scroll: Some(true),
                spell_check_scope: Some(SpellScope::CommentsAndStrings),
                spell_check_min_length: Some(4),
                spell_check_problems: Some(true),
                spell_check_language: Some("en_AU".into()),
                spell_check_ignore_words: Some(vec!["a".to_string()]),
                spell_check_off_languages: Some(vec!["log".to_string()]),
            }
        );
    }

    #[test]
    fn render_whitespace_parses_each_mode_and_reports_a_bad_value() {
        for (text, mode) in [
            ("none", RenderWhitespace::None),
            ("boundary", RenderWhitespace::Boundary),
            ("selection", RenderWhitespace::Selection),
            ("trailing", RenderWhitespace::Trailing),
            ("all", RenderWhitespace::All),
        ] {
            let o = set(&format!("[settings]\nrender_whitespace = \"{text}\"\n"));
            assert_eq!(o.render_whitespace, Some(mode));
        }
        assert_eq!(Settings::default().render_whitespace, RenderWhitespace::All);
        let u = parse("[settings]\nrender_whitespace = \"some\"\ntab_width = 2\n");
        assert_eq!(u.overrides.render_whitespace, None);
        assert_eq!(u.overrides.tab_width, Some(2), "the other key still applies");
        assert_eq!(u.errors.len(), 1, "{:?}", u.errors);
        assert!(u.errors[0].contains("`render_whitespace`"), "{:?}", u.errors);
        assert_eq!(parse("[settings]\nrender_whitespace = true\n").errors.len(), 1);
    }

    #[test]
    fn word_wrap_parses_each_mode_and_reports_a_bad_value() {
        for (text, mode) in [("off", WordWrap::Off), ("on", WordWrap::On)] {
            let o = set(&format!("[settings]\nword_wrap = \"{text}\"\n"));
            assert_eq!(o.word_wrap, Some(mode));
        }
        assert_eq!(Settings::default().word_wrap, WordWrap::Off);
        assert_eq!(WordWrap::default(), WordWrap::Off, "the enum's #[default]");
        let u = parse("[settings]\nword_wrap = \"bounded\"\ntab_width = 2\n");
        assert_eq!(u.overrides.word_wrap, None);
        assert_eq!(u.overrides.tab_width, Some(2), "the other key still applies");
        assert_eq!(u.errors.len(), 1, "{:?}", u.errors);
        assert!(u.errors[0].contains("`word_wrap`"), "{:?}", u.errors);
        assert_eq!(parse("[settings]\nword_wrap = true\n").errors.len(), 1);
    }

    #[test]
    fn cursor_style_parses_each_shape_and_reports_a_bad_value() {
        for (text, style) in [
            ("line", CursorStyle::Line),
            ("block", CursorStyle::Block),
            ("underline", CursorStyle::Underline),
        ] {
            let o = set(&format!("[settings]\ncursor_style = \"{text}\"\n"));
            assert_eq!(o.cursor_style, Some(style));
        }
        let d = Settings::default();
        assert_eq!(
            (d.cursor_style, d.cursor_blinking),
            (CursorStyle::Line, true),
            "VS Code's"
        );
        let u = parse("[settings]\ncursor_style = \"bar\"\ncursor_blinking = false\n");
        assert_eq!(u.overrides.cursor_style, None);
        assert_eq!(u.overrides.cursor_blinking, Some(false), "the other key still applies");
        assert_eq!(u.errors.len(), 1, "{:?}", u.errors);
        assert!(u.errors[0].contains("`cursor_style`"), "{:?}", u.errors);
    }

    #[test]
    fn smooth_scrolling_is_on_unless_turned_off_and_the_workspace_wins() {
        assert!(Settings::default().smooth_scrolling);
        let user = set("[settings]\nsmooth_scrolling = false\n");
        assert!(!layer(&user, &SettingsOverrides::default()).smooth_scrolling);
        let ws = set("[settings]\nsmooth_scrolling = true\n");
        assert!(layer(&user, &ws).smooth_scrolling);
    }

    #[test]
    fn scrollback_compression_is_on_unless_turned_off_and_the_workspace_wins() {
        assert!(Settings::default().scrollback_compression);
        let user = set("[settings]\nscrollback_compression = false\n");
        assert!(!layer(&user, &SettingsOverrides::default()).scrollback_compression);
        let ws = set("[settings]\nscrollback_compression = true\n");
        assert!(
            layer(&user, &ws).scrollback_compression,
            "the workspace overrides the user"
        );
        let ws_off = set("[settings]\nscrollback_compression = false\n");
        assert!(!layer(&SettingsOverrides::default(), &ws_off).scrollback_compression);
    }

    #[test]
    fn scrollback_defaults_to_5000_lines() {
        assert_eq!(Settings::default().scrollback, 5_000);
        let o = set("[settings]\nscrollback = 100\n");
        assert_eq!(layer(&o, &SettingsOverrides::default()).scrollback, 100);
    }

    #[test]
    fn hex_bytes_per_line_must_be_a_power_of_two_up_to_64() {
        assert_eq!(Settings::default().hex_bytes_per_line, 32);
        for n in [1, 2, 4, 8, 16, 32, 64] {
            let o = set(&format!("[settings]\nhex_bytes_per_line = {n}\n"));
            assert_eq!(layer(&o, &SettingsOverrides::default()).hex_bytes_per_line, n);
        }
        for bad in ["0", "3", "48", "128", "-16", "\"16\""] {
            let u = parse(&format!("[settings]\nhex_bytes_per_line = {bad}\ntab_width = 2\n"));
            assert_eq!(u.overrides.hex_bytes_per_line, None, "{bad}");
            assert_eq!(u.overrides.tab_width, Some(2), "the other key still applies");
            assert_eq!(u.errors.len(), 1, "{bad}: {:?}", u.errors);
            assert!(u.errors[0].contains("`hex_bytes_per_line`"), "{:?}", u.errors);
            assert_eq!(
                layer(&u.overrides, &SettingsOverrides::default()).hex_bytes_per_line,
                32
            );
        }
        let u = parse("[settings]\nhex_bytes_per_line = 24\n");
        assert!(
            u.errors[0].contains("power of two from 1 to 64, not 24"),
            "{:?}",
            u.errors
        );
        // Through the file, as `main` loads it.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        std::fs::write(&path, "[settings]\nhex_bytes_per_line = 8\n").unwrap();
        assert_eq!(load(&path).overrides.hex_bytes_per_line, Some(8));
        // `.workspace` rejects the whole file, as for any badly typed value.
        use crate::workspace::config::WorkspaceConfig;
        let ws = WorkspaceConfig::parse("[settings]\nhex_bytes_per_line = 16\n").unwrap();
        assert_eq!(ws.settings.hex_bytes_per_line, Some(16));
        let err = WorkspaceConfig::parse("[settings]\nhex_bytes_per_line = 12\n").unwrap_err();
        assert!(err.contains("power of two"), "{err}");
    }

    #[test]
    fn empty_file_sets_nothing() {
        assert_eq!(set(""), SettingsOverrides::default());
        assert_eq!(set("[settings]\n"), SettingsOverrides::default());
        assert_eq!(set("# just a comment\n"), SettingsOverrides::default());
    }

    #[test]
    fn missing_file_is_silent() {
        let dir = tempfile::tempdir().unwrap();
        let u = load(&dir.path().join(FILE_NAME));
        assert!(u.errors.is_empty());
        assert_eq!(u.overrides, SettingsOverrides::default());
    }

    #[test]
    fn bad_keys_are_reported_and_skipped() {
        let u = parse("[settings]\ntab_widht = 2\ninsert_spaces = \"no\"\nauto_close_pairs = false\ntab_width = -1\n");
        assert_eq!(
            u.overrides,
            SettingsOverrides {
                auto_close_pairs: Some(false),
                ..Default::default()
            },
            "the good key still applies"
        );

        assert_eq!(u.errors.len(), 3, "{:?}", u.errors);
        assert!(
            u.errors.iter().any(|e| e.contains("unknown setting `tab_widht`")),
            "{:?}",
            u.errors
        );
        assert!(u.errors.iter().any(|e| e.contains("`insert_spaces`")), "{:?}", u.errors);
        assert!(u.errors.iter().any(|e| e.contains("`tab_width`")), "{:?}", u.errors);
    }

    #[test]
    fn misplaced_keys_and_tables_are_reported() {
        let u = parse("tab_width = 2\n[files]\nexclude = []\n[settings]\nauto_close_pairs = false\n");
        assert_eq!(u.overrides.auto_close_pairs, Some(false));
        assert_eq!(u.overrides.tab_width, None);
        assert_eq!(u.errors.len(), 2, "{:?}", u.errors);
        assert!(
            u.errors
                .iter()
                .any(|e| e.contains("`tab_width` belongs under [settings]"))
        );
        assert!(u.errors.iter().any(|e| e.contains("unknown table [files]")));
        assert_eq!(parse("settings = 3").errors.len(), 1);
    }

    #[test]
    fn syntax_error_keeps_defaults() {
        let u = parse("[settings\ntab_width = 2");
        assert_eq!(u.overrides, SettingsOverrides::default());
        assert_eq!(u.errors.len(), 1);
        assert!(u.errors[0].starts_with("settings.toml: line 1: "), "{:?}", u.errors);
        // Good lines before the error don't apply either.
        let u = parse("[settings]\nauto_close_pairs = false\ntab_width = = 2\n");
        assert_eq!(u.overrides, SettingsOverrides::default());
        assert_eq!(u.errors.len(), 1);
        assert!(u.errors[0].starts_with("settings.toml: line 3: "), "{:?}", u.errors);
    }

    /// Each key on its own: user only, workspace only, both (workspace wins), neither (default).
    #[test]
    fn layering_precedence_per_key() {
        let d = Settings::default();
        let none = SettingsOverrides::default();
        let user = SettingsOverrides {
            tab_width: Some(2),
            syntax_max_bytes: Some(100),
            auto_close_pairs: Some(false),
            ..Default::default()
        };
        let ws = SettingsOverrides {
            tab_width: Some(8),
            insert_spaces: Some(false),
            auto_close_pairs: Some(true),
            ..Default::default()
        };

        let s = layer(&none, &none);
        assert_eq!(
            (s.tab_width, s.insert_spaces, s.syntax_max_bytes, s.auto_close_pairs),
            (d.tab_width, d.insert_spaces, d.syntax_max_bytes, d.auto_close_pairs)
        );
        let s = layer(&user, &none);
        assert_eq!((s.tab_width, s.syntax_max_bytes, s.auto_close_pairs), (2, 100, false));
        assert_eq!(s.insert_spaces, d.insert_spaces);
        let s = layer(&none, &ws);
        assert_eq!((s.tab_width, s.insert_spaces, s.auto_close_pairs), (8, false, true));
        assert_eq!(s.syntax_max_bytes, d.syntax_max_bytes);
        let s = layer(&user, &ws);
        assert_eq!(s.tab_width, 8, "workspace wins");
        assert!(s.auto_close_pairs, "workspace turns it back on");
        assert!(!s.insert_spaces, "workspace only");
        assert_eq!(s.syntax_max_bytes, 100, "user only: the workspace doesn't set it");

        let zero = SettingsOverrides {
            tab_width: Some(0),
            ..Default::default()
        };
        assert_eq!(layer(&user, &zero).tab_width, 2, "tab_width 0 is ignored");
        // `syntax_max_bytes = 0` means "never parse": a workspace 0 beats the user's value, and
        // the user's 0 stays when the workspace doesn't set it.
        let off = SettingsOverrides {
            syntax_max_bytes: Some(0),
            ..Default::default()
        };
        assert_eq!(layer(&user, &off).syntax_max_bytes, 0);
        assert_eq!(layer(&off, &ws).syntax_max_bytes, 0);
        assert_eq!(layer(&off, &none).syntax_max_bytes, 0);
    }

    /// The template, uncommented, sets every key, to its default.
    #[test]
    fn template_lists_every_key_at_its_default() {
        // The `[lsp.<id>]` example is checked by `lsp_entries_are_read_each_on_its_own`.
        let uncommented: String = TEMPLATE
            .split("\n# The language server")
            .next()
            .unwrap()
            .lines()
            .map(|l| l.strip_prefix("# ").filter(|l| l.contains(" = ")).unwrap_or(l))
            .collect::<Vec<_>>()
            .join("\n");
        let o = set(&uncommented);
        let keys = toml::Table::try_from(&o).unwrap();
        // Every field named (no `..`): a new field doesn't compile until it's added here.
        let every = SettingsOverrides {
            tab_width: Some(1),
            insert_spaces: Some(true),
            detect_indentation: Some(true),
            syntax_max_bytes: Some(1),
            auto_close_pairs: Some(true),
            auto_indent: Some(true),
            match_brackets: Some(true),
            selection_highlight: Some(true),
            semantic_highlighting: Some(SemanticHighlighting::On),
            quick_suggestions: Some(true),
            word_based_suggestions: Some(true),
            render_whitespace: Some(RenderWhitespace::All),
            cursor_style: Some(CursorStyle::Line),
            cursor_blinking: Some(true),
            hex_bytes_per_line: Some(1),
            hex_group_bytes: Some(1),
            hex_byte_order: Some(crate::hex::ByteOrder::Big),
            rulers: Some(Vec::new()),
            scrollback: Some(5_000),
            scrollback_compression: Some(false),
            mouse_wheel_scroll_lines: Some(5),
            smooth_scrolling: Some(false),
            replace_untouched_tab: Some(true),
            review_drafts_on_forge: Some(true),
            font_family: Some("Menlo".into()),
            font_size: Some(13.5),
            word_wrap: Some(WordWrap::Off),
            tabs_at_bottom: Some(false),
            touch_layout: Some(false),
            breadcrumbs: Some(false),
            sticky_scroll: Some(false),
            spell_check_scope: Some(SpellScope::All),
            spell_check_min_length: Some(3),
            spell_check_problems: Some(false),
            spell_check_language: Some("en_AU".into()),
            spell_check_ignore_words: Some(Vec::new()),
            spell_check_off_languages: Some(Vec::new()),
        };
        let fields = toml::Table::try_from(&every).unwrap();
        assert_eq!(
            keys.keys().collect::<Vec<_>>(),
            fields.keys().collect::<Vec<_>>(),
            "a key is missing from TEMPLATE"
        );
        let mut s = Settings::default();
        o.apply(&mut s);
        let d = Settings::default();
        assert_eq!(
            (s.tab_width, s.insert_spaces, s.syntax_max_bytes, s.auto_close_pairs),
            (d.tab_width, d.insert_spaces, d.syntax_max_bytes, d.auto_close_pairs)
        );
        assert_eq!(
            (
                s.auto_indent,
                s.match_brackets,
                s.selection_highlight,
                s.semantic_highlighting,
                s.quick_suggestions,
                s.word_based_suggestions,
                s.render_whitespace,
                s.cursor_style,
                s.cursor_blinking,
                s.hex_bytes_per_line,
                s.detect_indentation,
                // Unset differs from `[]` only for a language's own default (git-commit's 72).
                s.rulers.clone().unwrap_or_default()
            ),
            (
                d.auto_indent,
                d.match_brackets,
                d.selection_highlight,
                d.semantic_highlighting,
                d.quick_suggestions,
                d.word_based_suggestions,
                d.render_whitespace,
                d.cursor_style,
                d.cursor_blinking,
                d.hex_bytes_per_line,
                d.detect_indentation,
                d.rulers.clone().unwrap_or_default()
            )
        );
        assert!(parse(TEMPLATE).errors.is_empty());
        assert_eq!(s.word_wrap, d.word_wrap);
        assert_eq!(s.hex_byte_order, d.hex_byte_order);
        assert_eq!(s.hex_group_bytes, d.hex_group_bytes);
        assert_eq!(s.tabs_at_bottom, d.tabs_at_bottom);
        assert_eq!(s.touch_layout, d.touch_layout);
        assert_eq!(s.breadcrumbs, d.breadcrumbs);
        assert_eq!(s.sticky_scroll, d.sticky_scroll);
        assert_eq!(
            (
                s.spell_check_scope,
                s.spell_check_min_length,
                s.spell_check_problems,
                s.spell_check_language.clone()
            ),
            (
                d.spell_check_scope,
                d.spell_check_min_length,
                d.spell_check_problems,
                d.spell_check_language.clone()
            )
        );
        assert_eq!(s.spell_check_ignore_words, d.spell_check_ignore_words);
        assert_eq!(s.spell_check_off_languages, d.spell_check_off_languages);
    }

    #[test]
    fn spell_check_settings_parse_layer_and_report_bad_values() {
        for (text, scope) in [
            ("all", SpellScope::All),
            ("comments_and_strings", SpellScope::CommentsAndStrings),
            ("off", SpellScope::Off),
        ] {
            let o = set(&format!("[settings]\nspell_check_scope = \"{text}\"\n"));
            assert_eq!(o.spell_check_scope, Some(scope));
        }
        assert_eq!(Settings::default().spell_check_scope, SpellScope::All);
        let u = parse("[settings]\nspell_check_scope = \"comments\"\ntab_width = 2\n");
        assert_eq!(u.overrides.spell_check_scope, None);
        assert_eq!(u.overrides.tab_width, Some(2));
        assert_eq!(u.errors.len(), 1, "{:?}", u.errors);
        assert!(u.errors[0].contains("`spell_check_scope`"), "{:?}", u.errors);
        assert_eq!(
            parse("[settings]\nspell_check_language = \"fr\"\n").errors.len(),
            0,
            "any installed name"
        );
        assert_eq!(parse("[settings]\nspell_check_language = \"../x\"\n").errors.len(), 1);
        assert_eq!(parse("[settings]\nspell_check_language = 3\n").errors.len(), 1);
        assert_eq!(parse("[settings]\nspell_check_min_length = \"3\"\n").errors.len(), 1);
        assert_eq!(parse("[settings]\nspell_check_ignore_words = [1]\n").errors.len(), 1);

        let user = set(
            "[settings]\nspell_check_min_length = 5\nspell_check_problems = true\nspell_check_language = \"en_AU\"\n\
             spell_check_ignore_words = [\"tokio\"]\nspell_check_off_languages = [\"log\"]\n",
        );
        let workspace = set("[settings]\nspell_check_scope = \"off\"\nspell_check_off_languages = [\"json\"]\n");
        let s = layer(&user, &workspace);
        assert_eq!(s.spell_check_scope, SpellScope::Off);
        assert_eq!(s.spell_check_min_length, 5);
        assert!(s.spell_check_problems);
        assert_eq!(s.spell_check_ignore_words, ["tokio"]);
        assert_eq!(
            s.spell_check_off_languages,
            ["json"],
            "a workspace list replaces the user's"
        );
    }

    #[test]
    fn create_if_missing_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join(FILE_NAME);
        assert_eq!(create_if_missing(&path).unwrap(), path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), TEMPLATE);
        std::fs::write(&path, "[settings]\ntab_width = 3\n").unwrap();
        create_if_missing(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[settings]\ntab_width = 3\n");
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;
    use crate::workspace::config::StatusBarColor;

    #[test]
    fn window_table_is_read_per_key_and_layers_under_workspace() {
        let u = parse("[window]\ntitle = \"mine\"\nstatus_bar = \"green\"\nnope = 1\n");
        assert_eq!(u.window.title.as_deref(), Some("mine"));
        assert_eq!(u.window.status_bar, Some(StatusBarColor::Green));
        assert_eq!(u.errors.len(), 1, "{:?}", u.errors);
        let ws = crate::workspace::config::WindowConfig {
            title: None,
            status_bar: Some(StatusBarColor::Red),
            ..Default::default()
        };
        let l = u.window.layered(&ws);
        assert_eq!(
            (l.title.as_deref(), l.status_bar),
            (Some("mine"), Some(StatusBarColor::Red))
        );
        assert_eq!(parse("[window]\nstatus_bar = \"pink\"\n").errors.len(), 1);
    }

    #[test]
    fn title_bar_and_buttons_are_read_and_checked() {
        use crate::workspace::config::ButtonAction;
        let u = parse(
            "[window]\ntitle_bar = true\n[[window.buttons]]\ncommand = \"file.save\"\nlabel = \"S\"\n\
             [[window.buttons]]\ntask = \"build\"\n",
        );
        assert!(u.errors.is_empty(), "{:?}", u.errors);
        assert_eq!(u.window.title_bar, Some(true));
        let b = u.window.buttons.as_ref().unwrap();
        assert_eq!((b[0].text().as_str(), b[1].text().as_str()), ("S", "build"));
        assert_eq!(b[1].action, ButtonAction::Task("build".into()));
        for bad in [
            "command = \"nope.nope\"",
            "task = \"a\"\ncommand = \"file.save\"",
            "label = \"x\"",
        ] {
            let text = format!("[window]\nbuttons = [{{ {} }}]\n", bad.replace('\n', ", "));
            assert_eq!(parse(&text).errors.len(), 1, "{text}");
        }
    }
}
