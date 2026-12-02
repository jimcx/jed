//! The modal prompt as content, with no drawing or placement: its text lines as styled pieces (a
//! theme tone each), its buttons (a piece that stands for a key), the input field's text and the
//! field's row. `ui::dialog` lays the centred box out in cells; jed-gui sizes and places it in
//! pixels (pressing a button sends its key through the same `handle_prompt_key`). The title row
//! and blank rows are lines too.

use crossterm::event::KeyCode;
use ratatui::layout::Rect;
use unicode_width::UnicodeWidthStr;

use crate::app::{App, InputKind, Prompt};
use crate::explorer_rows::FieldText;
use crate::search_rows::field_text;
use crate::workspace::trust::Trust;

/// Lines of commands shown in the trust dialog before "and N more".
const MAX_TRUST_LINES: usize = 12;

/// Which theme entry a piece takes: `dialog` patched with the tone's key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// `dialog.key`: a button's key hint, a command, a name.
    Key,
    /// `dialog.input`: the input field.
    Input,
    /// `dialog.input` + `editor.selection`: the field's selected text.
    Selected,
    /// `dialog.error`.
    Error,
}

/// A run of text in one tone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogPiece {
    pub text: String,
    pub tone: Tone,
    /// The key a press on this piece (a button) stands for.
    pub press: Option<KeyCode>,
}

/// One row of the box's content.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DialogLine {
    pub pieces: Vec<DialogPiece>,
    pub centered: bool,
}

impl DialogLine {
    /// Width in cells.
    pub fn width(&self) -> usize {
        self.pieces.iter().map(|p| p.text.width()).sum()
    }

    /// The whole text.
    pub fn text(&self) -> String {
        self.pieces.iter().map(|p| p.text.as_str()).collect()
    }

    fn of(text: impl Into<String>, tone: Tone) -> Self {
        DialogLine {
            pieces: vec![piece(text, tone, None)],
            centered: false,
        }
    }

    /// The pieces that stand for a button's key, if any.
    pub fn buttons(&self) -> impl Iterator<Item = &DialogPiece> {
        self.pieces.iter().filter(|p| p.press.is_some())
    }
}

fn piece(text: impl Into<String>, tone: Tone, press: Option<KeyCode>) -> DialogPiece {
    DialogPiece {
        text: text.into(),
        tone,
        press,
    }
}

/// The input row of a name prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogInput {
    /// The row among `lines`.
    pub row: usize,
    pub field: FieldText,
}

impl DialogInput {
    /// The caret's cell in the row (after the one-cell padding before the text).
    pub fn cursor_col(&self) -> usize {
        let text = &self.field.text;
        1 + text[..self.field.cursor.min(text.len())].width()
    }
}

/// The prompt's content: its lines and, for a name prompt, the input row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogView {
    /// The content rows (the first is blank).
    pub lines: Vec<DialogLine>,
    pub input: Option<DialogInput>,
}

/// The key a button labelled `[k]` presses: `Enter`, `Esc` or the letter.
fn key_of(k: &str) -> KeyCode {
    match k {
        "Enter" => KeyCode::Enter,
        "Esc" => KeyCode::Esc,
        _ => KeyCode::Char(k.chars().next().unwrap_or(' ')),
    }
}

/// A row of buttons, `[K]rest   `, centred.
fn buttons(choices: &[(&str, &str)]) -> DialogLine {
    let mut pieces = Vec::new();
    for (k, rest) in choices {
        let press = Some(key_of(k));
        pieces.push(piece(format!("[{k}]"), Tone::Key, press));
        pieces.push(piece(*rest, Tone::Plain, press));
        pieces.push(piece("   ", Tone::Plain, None));
    }
    DialogLine { pieces, centered: true }
}

/// The prompt's box in cells over `area` and its input row's rect. The TUI's placement (the GUI
/// sizes and centres its own box).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialogCells {
    pub rect: Rect,
    pub input: Option<Rect>,
}

pub fn dialog_cells(view: &DialogView, area: Rect) -> DialogCells {
    let content_w = view.lines.iter().map(|l| l.width()).max().unwrap_or(0) as u16;
    let width = (content_w + 4).clamp(44.min(area.width), area.width);
    let height = (view.lines.len() as u16 + 3).min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let input = view.input.as_ref().map(|input| Rect {
        x: rect.x + 1,
        y: rect.y + 1 + input.row as u16,
        width: width.saturating_sub(2),
        height: 1,
    });
    DialogCells { rect, input }
}

/// The prompt as content.
pub fn dialog_view(app: &App, prompt: &Prompt) -> DialogView {
    let name_of = |id| app.buffers.get(id).map(|b| b.name()).unwrap_or_default();
    // Paths relative to the workspace, which itself shows as its name.
    let rel = |p: &std::path::Path| match p.strip_prefix(&app.workspace.root) {
        Ok(r) if r.as_os_str().is_empty() => app.workspace.name(),
        Ok(r) => format!("{}/{}", app.workspace.name(), r.display()),
        Err(_) => p.display().to_string(),
    };
    let raw = |s: String| DialogLine::of(s, Tone::Plain);

    let mut lines = vec![raw(String::new())];
    let mut input_row = None;
    let mut field = None;
    match prompt {
        Prompt::SaveBeforeClose { buffer, .. } => {
            lines.push(raw(format!(" Save changes to {}?", name_of(*buffer))));
            lines.push(raw(String::new()));
            lines.push(buttons(&[("S", "ave"), ("D", "on't Save"), ("C", "ancel")]));
        }
        Prompt::SaveAllBeforeQuit { buffers } => {
            let q = match buffers.as_slice() {
                [one] => format!(" Save changes to {} before quitting?", name_of(*one)),
                many => format!(" Save changes to {} files before quitting?", many.len()),
            };
            lines.push(raw(q));
            for id in buffers.iter().take(8).filter(|_| buffers.len() > 1) {
                lines.push(raw(format!("   {}", name_of(*id))));
            }
            lines.push(raw(String::new()));
            let save = if buffers.len() > 1 { "ave All" } else { "ave" };
            lines.push(buttons(&[("S", save), ("D", "on't Save"), ("C", "ancel")]));
        }
        Prompt::Trust { commands } => {
            lines.push(raw(format!(
                " {} in this folder can run these commands:",
                crate::workspace::FILE_NAME
            )));
            lines.push(raw(String::new()));
            for c in commands.iter().take(MAX_TRUST_LINES) {
                lines.push(DialogLine::of(format!("   {c}"), Tone::Key));
            }
            if commands.len() > MAX_TRUST_LINES {
                lines.push(raw(format!("   …and {} more", commands.len() - MAX_TRUST_LINES)));
            }
            lines.push(raw(String::new()));
            lines.push(raw(" Trust them only if you trust the authors of this folder.".into()));
            lines.push(raw(" In Restricted mode they won't run; editing still works.".into()));
            // Reopened from "Manage Workspace Trust": say what was decided before.
            match app.trust {
                Trust::Trusted => lines.push(raw(" Currently: trusted.".into())),
                Trust::Restricted => lines.push(raw(" Currently: Restricted mode.".into())),
                Trust::NotNeeded | Trust::Undecided => {}
            }
            lines.push(raw(String::new()));
            lines.push(buttons(&[("T", "rust"), ("R", "estricted mode")]));
        }
        Prompt::SaveBeforeStage { buffer, what, .. } => {
            let what = match what {
                crate::app::What::File => "it",
                crate::app::What::Line => "the change",
                crate::app::What::Ranges | crate::app::What::Diff => "the selected lines",
            };
            lines.push(raw(format!(" Save {} before staging {what}?", name_of(*buffer))));
            lines.push(raw(" Changes are staged from the file on disk.".into()));
            lines.push(raw(String::new()));
            lines.push(buttons(&[("S", "ave and Stage"), ("C", "ancel")]));
        }
        Prompt::SaveBeforeStageAll { buffers, all, .. } => {
            let what = if *all { "all changes" } else { "the selected files" };
            let q = match buffers.as_slice() {
                [one] => format!(" Save {} before staging {what}?", name_of(*one)),
                many => format!(" Save {} files before staging {what}?", many.len()),
            };
            lines.push(raw(q));
            for id in buffers.iter().take(8).filter(|_| buffers.len() > 1) {
                lines.push(raw(format!("   {}", name_of(*id))));
            }
            lines.push(raw(" Changes are staged from the files on disk.".into()));
            lines.push(raw(String::new()));
            lines.push(buttons(&[("S", "ave and Stage"), ("C", "ancel")]));
        }
        Prompt::RestoreBackups => {
            let offered = &app.backups.offered;
            let q = match offered.as_slice() {
                [one] => format!(
                    " Unsaved changes to {} were backed up",
                    one.label().unwrap_or_else(|| rel(&one.path))
                ),
                many => format!(" Unsaved changes to {} files were backed up", many.len()),
            };
            lines.push(raw(q));
            lines.push(raw(" when jed last stopped without saving them:".into()));
            let now = crate::history::now_ms();
            for b in offered.iter().take(MAX_TRUST_LINES) {
                let ago = crate::history::ago(b.time, now);
                lines.push(DialogLine {
                    pieces: vec![
                        piece(
                            format!("   {}", b.label().unwrap_or_else(|| rel(&b.path))),
                            Tone::Key,
                            None,
                        ),
                        piece(format!("  {ago}"), Tone::Plain, None),
                    ],
                    centered: false,
                });
            }
            if offered.len() > MAX_TRUST_LINES {
                lines.push(raw(format!("   …and {} more", offered.len() - MAX_TRUST_LINES)));
            }
            lines.push(raw(String::new()));
            lines.push(raw(" Restore puts them back in their tabs, unsaved.".into()));
            lines.push(raw(" Later keeps them for the next time jed opens this folder.".into()));
            lines.push(raw(String::new()));
            lines.push(buttons(&[("R", "estore"), ("D", "iscard"), ("L", "ater")]));
        }
        Prompt::ConfirmReplace {
            occurrences,
            files,
            with,
        } => {
            lines.push(raw(format!(" Replace {occurrences} occurrences across {files} files?")));
            let with = if with.is_empty() {
                "nothing".to_string()
            } else {
                format!("'{with}'")
            };
            lines.push(raw(format!(" With {with}; open files are left unsaved.")));
            lines.push(raw(String::new()));
            lines.push(buttons(&[("R", "eplace"), ("C", "ancel")]));
        }
        Prompt::ConfirmOverwrite { path, .. } => {
            lines.push(raw(format!(" {} already exists. Overwrite it?", rel(path))));
            lines.push(raw(String::new()));
            lines.push(buttons(&[("O", "verwrite"), ("C", "ancel")]));
        }
        Prompt::ConfirmStageConflict { path, .. } => {
            lines.push(raw(format!(
                " {} still has conflict markers. Stage it as resolved?",
                rel(path)
            )));
            lines.push(raw(String::new()));
            lines.push(buttons(&[("S", "tage anyway"), ("C", "ancel")]));
        }
        Prompt::ConfirmDiscard {
            files,
            open,
            closed,
            trash,
        } => {
            let what = match files.as_slice() {
                [one] => rel(one),
                many => format!("{} files", many.len()),
            };
            lines.push(raw(format!(" Discard changes in {what}?")));
            if *open || *closed {
                lines.push(raw(" The file is rewritten on disk now; File History: Restore".into()));
                lines.push(raw(" brings the text back.".into()));
            }
            if *trash > 0 {
                lines.push(raw(" Untracked files are moved to the Trash.".into()));
            }
            lines.push(raw(String::new()));
            lines.push(buttons(&[("D", "iscard"), ("C", "ancel")]));
        }
        Prompt::ConfirmDelete { path, is_dir } => {
            let what = if *is_dir { "folder" } else { "file" };
            lines.push(raw(format!(" Move {what} {} to the Trash?", rel(path))));
            lines.push(raw(String::new()));
            lines.push(buttons(&[("T", "rash"), ("C", "ancel")]));
        }
        Prompt::ConfirmDeleteComment { place, .. } => {
            lines.push(raw(format!(" Delete your comment on {place}?")));
            lines.push(raw(" It is removed from the forge; this can't be undone.".into()));
            lines.push(raw(String::new()));
            lines.push(buttons(&[("D", "elete"), ("C", "ancel")]));
        }
        Prompt::ConfirmWithdraw { what, approved, .. } => {
            let verdict = if *approved { "approval" } else { "change request" };
            lines.push(raw(format!(" Withdraw your {verdict} of {what}?")));
            lines.push(raw(
                " The forge dismisses your review; the merge request is not changed.".into(),
            ));
            lines.push(raw(String::new()));
            lines.push(buttons(&[("W", "ithdraw"), ("C", "ancel")]));
        }
        Prompt::ConfirmDiscardReview {
            what,
            on_forge,
            local_only,
            ..
        } => {
            lines.push(raw(format!(
                " Discard your pending review of {what} on the forge ({on_forge} comment(s))?"
            )));
            lines.push(raw(" The forge deletes it; this can't be undone.".into()));
            if !local_only.is_empty() {
                lines.push(raw(format!(
                    " {} draft(s) only on this machine are kept (L deletes them too).",
                    local_only.len()
                )));
            }
            lines.push(raw(String::new()));
            if local_only.is_empty() {
                lines.push(buttons(&[("D", "iscard"), ("C", "ancel")]));
            } else {
                lines.push(buttons(&[("D", "iscard"), ("L", "ocal drafts too"), ("C", "ancel")]));
            }
        }
        Prompt::InstallShellIntegration { snippet, init, line } => {
            let home = crate::paths::home();
            let short = |p: &std::path::Path| match p.strip_prefix(&home) {
                Ok(r) => format!("~/{}", r.display()),
                Err(_) => p.display().to_string(),
            };
            lines.push(raw(" The tab bar follows each command the shell runs:".into()));
            lines.push(raw(" add this line to the shell's init file.".into()));
            lines.push(raw(String::new()));
            lines.push(DialogLine::of(format!("   {line}"), Tone::Key));
            lines.push(raw(String::new()));
            lines.push(raw(format!(" The snippet it sources: {}", short(snippet))));
            lines.push(raw(format!(" Init file: {}", short(init))));
            lines.push(raw(String::new()));
            lines.push(raw(" A new shell tab picks it up; jed never runs the shell.".into()));
            lines.push(raw(String::new()));
            let append = format!("ppend to {}", short(init));
            lines.push(buttons(&[("C", "opy"), ("A", &append)]));
        }
        Prompt::Input(input) => {
            let title = match &input.kind {
                InputKind::NewFile { dir } => format!(" New file in {}/", rel(dir)),
                InputKind::NewFolder { dir } => format!(" New folder in {}/", rel(dir)),
                InputKind::SaveAs { buffer } => format!(" Save {} as", name_of(*buffer)),
                InputKind::RenameSymbol { old, .. } => format!(" Rename '{old}' to"),
            };
            lines.push(raw(title));
            lines.push(raw(String::new()));
            // Selected text (a rename's prefilled name) is replaced by typing.
            let text = &input.field.text;
            let sel = input.field.selection().unwrap_or(0..0);
            lines.push(DialogLine {
                pieces: vec![
                    piece(" ", Tone::Input, None),
                    piece(&text[..sel.start], Tone::Input, None),
                    piece(&text[sel.clone()], Tone::Selected, None),
                    piece(&text[sel.end..], Tone::Input, None),
                    piece(" ", Tone::Input, None),
                ],
                centered: false,
            });
            input_row = Some(lines.len() - 1);
            field = Some(field_text(&input.field));
            lines.push(match input.error {
                Some(e) => DialogLine::of(format!(" {e}"), Tone::Error),
                None => raw(String::new()),
            });
            lines.push(buttons(&[("Enter", " confirm"), ("Esc", " cancel")]));
        }
    }

    let input = input_row.zip(field).map(|(row, field)| DialogInput { row, field });
    DialogView { lines, input }
}
