//! The status bar as neutral rows for both frontends (the TUI paints them in `ui::status`,
//! jed-gui natively): `status_view` lays the bar out on a `canvas::Canvas` read back as
//! `editor_rows::Run`s — the Restricted badge, the branch or single-file hint, a hex / Markdown /
//! text tab's name and counts, problem counts, server progress, the message or the cursor line's
//! diagnostic (warning / error colours), the position and the right-aligned items (occurrences,
//! indentation, encoding, line ending, language), and the task environment at the right end.
//!
//! `StatusView` also carries the bar's rectangles a click acts on (the problem counts, the
//! indentation item, the language and the environment), in `area`'s cells (jed-gui's
//! `App::status_view` puts the bar's top left at 0, 0); the frontends resolve the pointer over
//! them to the `MouseTarget`s `App::mouse_on` handles. This module holds no app state and draws
//! nothing.

use jtui::style::Style;
use ratatui::layout::Rect;
use unicode_width::UnicodeWidthStr;

use crate::app::{App, Level};
use crate::buffer::pos;
use crate::canvas::Canvas;
use crate::diagnostics::Severity;
use crate::editor_rows::Run;
use crate::workspace::config::StatusBarColor;
use crate::workspace::trust::Trust;

/// What the status bar drew, for painting and hit-testing: the bar's rows (one row of runs, in
/// increasing column order, its left at column 0, blank cells of the base style left out), the
/// base style, and each clickable item's rect in the bar's cells.
#[derive(Debug, Clone)]
pub struct StatusView {
    pub area: crate::layout::CellRect,
    /// The bar's background (`statusBar.<colour>`, or the `auto` colour's).
    pub base: Style,
    pub rows: Vec<Vec<Run>>,
    /// The problem counts (a click toggles the Problems list).
    pub problems: Option<crate::layout::CellRect>,
    /// A text tab's `Spaces: N` / `Tab Size: N` (a click opens the indentation picker).
    pub indentation: Option<crate::layout::CellRect>,
    /// The language name (a click opens Change Language Mode).
    pub language: Option<crate::layout::CellRect>,
    /// The task environment item at the bar's right end (a click opens "Tasks: Select Environment").
    pub environment: Option<crate::layout::CellRect>,
}

/// The bar's neutral style: `[window] status_bar`'s colour, or for `auto` one picked from a
/// stable hash (FNV-1a) of the workspace root relative to `$HOME` (the absolute path outside it).
pub fn status_base(app: &App) -> Style {
    let configured = app.workspace.status_bar();
    if configured != StatusBarColor::Auto {
        return app.theme.neutral(configured.theme_key());
    }
    app.theme.status_bar_auto_neutral(auto_slot(app))
}

/// The activity bar's active-item marker (the stripe beside the shown view's icon): the status
/// bar's background (`status_base`), so the two bars match; `None` when the bar has none.
pub fn activity_marker(app: &App) -> Option<jtui::style::Rgb> {
    status_base(app).bg
}

/// The `auto` colour's slot: a stable hash (FNV-1a) of the workspace root relative to `$HOME`
/// (the absolute path outside it).
pub fn auto_slot(app: &App) -> u64 {
    let root = &app.workspace.root;
    let rel = std::env::var_os("HOME")
        .and_then(|h| root.strip_prefix(h).ok())
        .unwrap_or(root.as_path());
    rel.to_string_lossy()
        .bytes()
        .fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// Lays the status bar out in `area` (one row); see the module doc.
pub fn status_view(app: &App, area: Rect) -> StatusView {
    let base = status_base(app);
    let mut out = Canvas::new(area);
    out.set_style(area, base);
    // The task environment sits at the right end; everything else lays out in what's left of it.
    let full = area;
    let environment = environment_label(app).filter(|l| l.width() + 20 <= area.width as usize);
    let env_w = environment.as_ref().map_or(0, |l| l.width() as u16);
    let area = Rect {
        width: area.width - env_w,
        ..area
    };
    let width = area.width as usize;
    let mut x = area.x;

    // Single file mode runs nothing to trust: no badge.
    if app.trust == Trust::Restricted && !app.mode.is_single() {
        let (nx, _) = out.set_stringn(
            x,
            area.y,
            " Restricted ",
            width,
            app.theme.neutral("statusBar.restricted"),
        );
        x = nx;
    }
    // The git branch (or detached commit), `*` / `+` / `!` for unstaged / staged / conflicted
    // changes, as VS Code.
    if app.mode.is_single() {
        let room = width.saturating_sub((x - area.x) as usize);
        x = out
            .set_stringn(x, area.y, app.editor_hint.unwrap_or(" Single file "), room, base)
            .0;
    } else if let Some(git) = &app.git.status {
        let room = width.saturating_sub((x - area.x) as usize);
        x = out.set_stringn(x, area.y, format!(" ⎇ {} ", git.label()), room, base).0;
    }

    // Problems in the workspace (VS Code's `⊗ 1 ⚠ 2`), once a language server runs or any
    // diagnostics were published.
    let counts = app.lsp.diagnostics.counts();
    let problems = (!app.lsp.servers().is_empty() || counts != Default::default()).then(|| {
        format!(
            "{} {}  {} {}  ",
            Severity::Error.icon(),
            counts.of(Severity::Error),
            Severity::Warning.icon(),
            counts.of(Severity::Warning)
        )
    });
    let problems = problems.unwrap_or_default();
    // The message to show: a notification, else the diagnostic on the cursor line.
    let mut message = app.message.as_ref().map(|msg| {
        let msg_style = match msg.level {
            Level::Info => base,
            Level::Warning => app.theme.neutral("statusBar.warning"),
            Level::Error => app.theme.neutral("statusBar.error"),
        };
        (msg.text.clone(), msg_style)
    });

    let mut right_x = area.x + area.width;
    // The counts' cells: from `x`, `problems` (without its trailing gap) cut at `end`.
    let counts_at = |x: u16, end: u16| {
        let w = (problems.trim_end().width() as u16).min(end.saturating_sub(x));
        (w > 0).then_some(Rect {
            x,
            y: area.y,
            width: w,
            height: 1,
        })
    };
    let mut counts = None;
    let mut indentation = None;
    let mut language = None;
    if let Some(h) = app.active_hex() {
        let flag = if h.deleted { " [deleted]" } else { " [read-only]" };
        let name = format!(" {}{flag}  ", h.name());
        let left = format!("{name}{problems}");
        let right = format!("{} ", hex_status(h).join("   "));
        let right_w = right.width().min(width);
        right_x = area.x + (width - right_w) as u16;
        out.set_stringn(right_x, area.y, &right, right_w, base);
        let room = right_x.saturating_sub(x) as usize;
        let start = x;
        x = out.set_stringn(x, area.y, &left, room, base).0;
        if !problems.is_empty() {
            counts = counts_at(start + name.width() as u16, x);
        }
    } else if let Some(i) = app.active_image() {
        let flag = if i.deleted { " [deleted]" } else { " [read-only]" };
        let name = format!(" {}{flag}  ", i.name());
        let left = format!("{name}{problems}");
        let right = format!("{} ", i.status());
        let right_w = right.width().min(width);
        right_x = area.x + (width - right_w) as u16;
        out.set_stringn(right_x, area.y, &right, right_w, base);
        let room = right_x.saturating_sub(x) as usize;
        let start = x;
        x = out.set_stringn(x, area.y, &left, room, base).0;
        if !problems.is_empty() {
            counts = counts_at(start + name.width() as u16, x);
        }
    } else if let Some(m) = app.active_markdown() {
        let source = m.path.as_ref().map_or_else(
            || m.name.clone(),
            |p| crate::app::tab_tip::path_text(&app.workspace.root, p),
        );
        let name = format!(" Markdown preview of {source} [read-only]  ");
        let left = format!("{name}{problems}");
        let right = format!("Ln {}, Col {} ", m.cursor.0 + 1, m.cursor.1 + 1);
        let right_w = right.width().min(width);
        right_x = area.x + (width - right_w) as u16;
        out.set_stringn(right_x, area.y, &right, right_w, base);
        let room = right_x.saturating_sub(x) as usize;
        let start = x;
        x = out.set_stringn(x, area.y, &left, room, base).0;
        if !problems.is_empty() {
            counts = counts_at(start + name.width() as u16, x);
        }
    } else if let (Some(buf), Some(tab)) = (app.active_buffer(), app.group().active_tab()) {
        if message.is_none() {
            let head = tab.view.selections.primary().head;
            let line = pos::line_of(&buf.rope, head);
            let (start, end, _) = pos::line_bounds(&buf.rope, line);
            message = buf.diagnostics.for_line(start, end, head).map(|m| {
                let text = m.diag.message.split_whitespace().collect::<Vec<_>>().join(" ");
                (format!("{} {text}", m.diag.severity.icon()), base)
            });
        }
        // Merge conflicts in the file (the editor scanned it earlier in this frame): VS Code's
        // "2 conflicts" beside the name.
        let conflicts = buf
            .conflicts
            .count()
            .filter(|&n| n > 0)
            .map(|n| format!("! {n} conflict{}  ", if n == 1 { "" } else { "s" }))
            .unwrap_or_default();
        let dirty = if buf.is_dirty() { " ●" } else { "" };
        let flag = if buf.deleted {
            " [deleted]"
        } else if buf.read_only.is_some() {
            " [read-only]"
        } else {
            ""
        };
        let name = format!(" {}{dirty}{flag}  ", buf.name());
        let left = format!("{name}{conflicts}{problems}");

        // As VS Code: the position for one selection, the count for several.
        let count = tab.view.selections.len();
        let position = if count > 1 {
            format!("{count} selections")
        } else {
            let head = tab.view.selections.primary().head;
            let line = pos::line_of(&buf.rope, head) + 1;
            let col = pos::display_col(&buf.rope, head, app.settings.for_buffer(buf).tab_width).0 + 1;
            format!("Ln {line}, Col {col}")
        };
        // The selected text's occurrences (the editor refreshed them earlier in this frame),
        // unless the find widget is open: it shows its own count.
        let position = match tab.view.occurrences.count() {
            Some(n) if !app.find.visible => {
                format!("{n} occurrence{}   {position}", if n == 1 { "" } else { "s" })
            }
            _ => position,
        };
        let settings = app.settings.for_buffer(buf);
        let indent = if settings.insert_spaces {
            format!("Spaces: {}", settings.indent_size())
        } else {
            format!("Tab Size: {}", settings.tab_width)
        };
        let encoding = if buf.bom { "UTF-8 with BOM" } else { "UTF-8" };
        // Indentation, encoding, line ending, language: all shown, but in editor mode the hint
        // wins: the position stays, then each of the language, the indentation, the line ending
        // and the encoding while it fits beside the hint.
        let items = [indent.as_str(), encoding, buf.eol.label(), buf.syntax.language().name()];
        let mut shown = [true; 4];
        if app.editor_hint.is_some() {
            let budget = width.saturating_sub((x - area.x) as usize);
            let mut used = position.width() + 1;
            shown = [false; 4];
            for i in [3, 0, 2, 1] {
                if used + 3 + items[i].width() <= budget {
                    used += 3 + items[i].width();
                    shown[i] = true;
                }
            }
        }
        let mut right = position.clone();
        for (item, _) in items.iter().zip(shown).filter(|(_, on)| *on) {
            right.push_str("   ");
            right.push_str(item);
        }
        right.push(' ');

        let right_w = right.width().min(width);
        right_x = area.x + (width - right_w) as u16;
        out.set_stringn(right_x, area.y, &right, right_w, base);
        // The indent label's cells, as far as they're drawn (a narrow bar cuts `right`'s end).
        let end = area.x + area.width;
        let indent_x = (right_x as usize + position.width() + 3).min(end as usize) as u16;
        let indent_w = if shown[0] {
            (indent.width() as u16).min(end - indent_x)
        } else {
            0
        };
        indentation = (indent_w > 0).then_some(Rect::new(indent_x, area.y, indent_w, 1));
        if shown[3] {
            let before: usize = items
                .iter()
                .zip(shown)
                .take(3)
                .filter(|(_, on)| *on)
                .map(|(i, _)| 3 + i.width())
                .sum();
            let x0 = (right_x as usize + position.width() + before + 3).min(end as usize) as u16;
            let w = (items[3].width() as u16).min(end - x0);
            language = (w > 0).then_some(Rect::new(x0, area.y, w, 1));
        }
        // Editor mode: the file's name whole or not at all, never a stub of it after the hint.
        let room = match right_x.saturating_sub(x) as usize {
            room if app.editor_hint.is_some() && room < name.trim_end().width() => 0,
            room => room,
        };
        let start = x;
        x = out.set_stringn(x, area.y, &left, room, base).0;
        if !problems.is_empty() {
            counts = counts_at(start + (name.width() + conflicts.width()) as u16, x);
        }
    } else if !problems.is_empty() {
        let start = x;
        x = out.set_stringn(x, area.y, format!(" {problems}"), width, base).0;
        counts = counts_at(start + 1, x);
    }

    // A language server at work (`$/progress`): `rust-analyzer: Indexing 40% 3/25 (core)`.
    if let Some(progress) = app.lsp.progress() {
        let room = right_x.saturating_sub(x + 1) as usize;
        x = out.set_stringn(x, area.y, format!(" {progress} "), room, base).0;
    }

    if let Some((text, msg_style)) = message {
        let room = right_x.saturating_sub(x + 1) as usize;
        out.set_stringn(x, area.y, format!(" {text} "), room, msg_style);
    }
    let environment = environment.map(|label| {
        let rect = Rect::new(full.x + full.width - env_w, full.y, env_w, 1);
        out.set_stringn(rect.x, rect.y, &label, env_w as usize, base);
        rect
    });
    StatusView {
        area: full.into(),
        base,
        rows: out.runs(base),
        problems: counts.map(Into::into),
        indentation: indentation.map(Into::into),
        language: language.map(Into::into),
        environment: environment.map(Into::into),
    }
}

/// ` Env: Release ` (` Env: none `), shown once the workspace or `tasks.toml` defines environments
/// or one is selected; not in single file mode (it runs no tasks).
fn environment_label(app: &App) -> Option<String> {
    if app.mode.is_single() || (app.environment.is_none() && app.task_environments().is_empty()) {
        return None;
    }
    Some(format!(" Env: {} ", app.environment.as_deref().unwrap_or("none")))
}

/// A hex tab's part of the status bar: the cursor's offset in hex and decimal and its byte's
/// value (none in an empty file), the selection's length, the file's size.
fn hex_status(h: &crate::hex::HexTab) -> Vec<String> {
    let mut parts = Vec::new();
    if let Some(b) = h.doc.byte(h.cursor as u64) {
        let c = h.cursor;
        parts.push(format!("Offset 0x{c:x} ({c})"));
        parts.push(format!("0x{b:02x} {b}"));
    }
    if let Some(sel) = h.selection() {
        let n = sel.len();
        parts.push(format!("{n} byte{} selected", if n == 1 { "" } else { "s" }));
    }
    parts.push(crate::hex::size_text(h.len() as u64));
    parts
}
