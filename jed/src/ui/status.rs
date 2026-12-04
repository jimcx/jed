//! Status bar: trust mode, git branch, file, problem counts, language server progress, message
//! (else the cursor line's diagnostic), cursor position, file format, language mode. The layout
//! is the neutral `status_rows::status_view` (also jed-gui's); this paints its rows.

use ratatui::Frame;
use ratatui::layout::Rect;

use crate::app::App;

/// What the status bar drew that a click acts on.
#[derive(Debug, Default)]
pub struct StatusHit {
    /// The problem counts (a click toggles the Problems list).
    pub problems: Option<Rect>,
    /// A text tab's `Spaces: N` / `Tab Size: N` (a click opens the indentation picker).
    pub indentation: Option<Rect>,
    /// The language name (a click opens Change Language Mode).
    pub language: Option<Rect>,
    /// The task environment item at the bar's right end (a click opens "Tasks: Select Environment").
    pub environment: Option<Rect>,
}

/// Draws the status bar; returns where its clickable items are.
pub fn render(f: &mut Frame, area: Rect, app: &App) -> StatusHit {
    let view = crate::status_rows::status_view(app, area);
    let truecolor = app.theme.truecolor();
    let out = f.buffer_mut();
    out.set_style(area, view.base.to_ratatui(truecolor));
    for (row, runs) in view.rows.iter().enumerate() {
        let y = area.y + row as u16;
        for run in runs {
            let x = area.x + run.col as u16;
            let max = usize::from(area.width.saturating_sub(run.col as u16));
            out.set_stringn(x, y, &run.text, max, run.style.to_ratatui(truecolor));
        }
    }
    StatusHit {
        problems: view.problems.map(Into::into),
        indentation: view.indentation.map(Into::into),
        language: view.language.map(Into::into),
        environment: view.environment.map(Into::into),
    }
}
