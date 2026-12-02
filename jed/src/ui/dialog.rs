//! Modal prompts: `dialog_rows::dialog_view` content painted in cells, its box centred here.

use ratatui::Frame;
use ratatui::layout::{Alignment, Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::app::{App, Prompt};
use crate::dialog_rows::{Tone, dialog_cells, dialog_view};

pub fn render(f: &mut Frame, area: Rect, app: &App, prompt: &Prompt) -> Option<Rect> {
    let style = app.theme.get("dialog");
    let key = style.patch(app.theme.get("dialog.key"));
    let field = style.patch(app.theme.get("dialog.input"));
    let tone = |t: Tone| match t {
        Tone::Plain => style,
        Tone::Key => key,
        Tone::Input => field,
        // Selected text (a rename's prefilled name) is replaced by typing.
        Tone::Selected => field.patch(app.theme.get("editor.selection")),
        Tone::Error => style.patch(app.theme.get("dialog.error")),
    };
    let view = dialog_view(app, prompt);
    let cells = dialog_cells(&view, area);
    let (rect, input_rect) = (cells.rect, cells.input);
    let mut lines: Vec<Line> = view
        .lines
        .iter()
        .map(|l| {
            let line = Line::from(
                l.pieces
                    .iter()
                    .map(|p| Span::styled(p.text.clone(), tone(p.tone)))
                    .collect::<Vec<_>>(),
            );
            if l.centered {
                line.alignment(Alignment::Center)
            } else {
                line
            }
        })
        .collect();
    if let Some((input, input_rect)) = view.input.as_ref().zip(input_rect) {
        // Stretch the input field across the dialog.
        let line = &mut lines[input.row];
        let pad = (rect.width as usize).saturating_sub(4 + line.width());
        line.spans.push(Span::styled(" ".repeat(pad), field));
        let x = (rect.x + 1 + input.cursor_col() as u16).min(rect.x + rect.width - 2);
        f.set_cursor_position(Position { x, y: input_rect.y });
    }
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(style.patch(app.theme.get("dialog.border")))
        .style(style);
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).style(Style::default()).block(block), rect);
    input_rect
}
