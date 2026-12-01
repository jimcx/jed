//! The Tools view's visible rows as a neutral model: each row's state mark and its theme key,
//! name, detail text and error count, without any frontend's styling. `ui::tools` paints it as
//! cells and `jed-gui` as native rows.

use crate::tools_view::{self, Row, RowKey, ServerState};

/// One visible row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolRow {
    pub key: RowKey,
    /// The state mark (`○ ● ✗ –`, a task's `●` / `✓` / `✗`, `≡` for jed).
    pub mark: String,
    /// The theme key of the mark's colour.
    pub mark_key: &'static str,
    pub name: String,
    /// What follows the name, dimmed: languages and state, root, a task's status, ….
    pub detail: String,
    /// Error lines in the row's log (the badge shows when above 0).
    pub errors: u64,
    pub selected: bool,
}

/// The mark, its theme key, the name and the detail of `row`.
pub fn row_text(row: &Row) -> (String, &'static str, String, String) {
    match row {
        Row::Server(s) => {
            let state = match (&s.progress, s.state) {
                (Some(p), ServerState::Running) => p.clone(),
                _ => s.state.label().to_string(),
            };
            let mut detail = if s.languages.is_empty() {
                state
            } else {
                format!("{} · {state}", s.languages)
            };
            if let Some(root) = &s.root {
                detail.push_str(&format!(" · {}", root.display()));
            }
            (s.state.glyph().to_string(), s.state.theme_key(), s.name.clone(), detail)
        }
        Row::Task { name, status, .. } => {
            let (mark, key) = crate::panel_rows::task_mark(status);
            let glyph = mark.chars().next().map(String::from).unwrap_or_default();
            (
                glyph,
                key,
                name.clone(),
                format!("task · {}", tools_view::task_label(status)),
            )
        }
        Row::Grammar { id, state, .. } => (
            state.glyph().to_string(),
            state.theme_key(),
            id.clone(),
            format!("syntax plugin · {}", state.label()),
        ),
        Row::Claude { sessions, .. } => {
            let state = if *sessions > 0 {
                ServerState::Running
            } else {
                ServerState::Exited
            };
            let detail = match sessions {
                0 => "claude code · no sessions".to_string(),
                1 => "claude code · 1 session".to_string(),
                n => format!("claude code · {n} sessions"),
            };
            (
                state.glyph().to_string(),
                state.theme_key(),
                "claude (mcp)".into(),
                detail,
            )
        }
        Row::Jed { .. } => (
            "≡".to_string(),
            "sideBar.dim",
            "jed".into(),
            "jed's own log".to_string(),
        ),
    }
}

/// The `height` rows from `top`, `selected` marked.
pub fn tool_rows(rows: &[Row], top: usize, height: usize, selected: Option<usize>) -> Vec<ToolRow> {
    rows.iter()
        .enumerate()
        .skip(top)
        .take(height)
        .map(|(i, row)| {
            let (mark, mark_key, name, detail) = row_text(row);
            ToolRow {
                key: row.key(),
                mark,
                mark_key,
                name,
                detail,
                errors: row.errors(),
                selected: selected == Some(i),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jed_and_claude_rows_have_their_marks_and_details() {
        let rows = [Row::Jed { errors: 3 }, Row::Claude { sessions: 2, errors: 0 }];
        let shown = tool_rows(&rows, 0, 10, Some(1));
        assert_eq!(shown[0].name, "jed");
        assert_eq!(shown[0].mark, "≡");
        assert_eq!(shown[0].errors, 3);
        assert!(!shown[0].selected);
        assert_eq!(shown[1].detail, "claude code · 2 sessions");
        assert!(shown[1].selected);
        assert_eq!(tool_rows(&rows, 1, 10, None).len(), 1);
    }

    #[test]
    fn server_and_grammar_rows_carry_state_progress_root_and_errors() {
        let server = |state, progress: Option<&str>| {
            Row::Server(tools_view::ServerRow {
                name: "clangd".into(),
                languages: "C, C++".into(),
                root: Some("/w/sub".into()),
                state,
                progress: progress.map(String::from),
                errors: 2,
            })
        };
        let rows = [
            server(ServerState::Running, Some("Indexing 40%")),
            server(ServerState::Exited, Some("ignored")),
            Row::Grammar {
                id: "zig".into(),
                state: tools_view::GrammarState::Failed,
                errors: 0,
            },
        ];
        let shown = tool_rows(&rows, 0, 10, None);
        assert_eq!(shown[0].name, "clangd");
        assert_eq!(shown[0].detail, "C, C++ · Indexing 40% · /w/sub");
        assert_eq!(shown[0].errors, 2);
        assert_eq!(shown[0].mark_key, ServerState::Running.theme_key());
        // Progress shows only while running.
        assert_eq!(shown[1].detail, "C, C++ · exited · /w/sub");
        assert_eq!(shown[2].detail, "syntax plugin · failed");
        assert_eq!(shown[2].mark, tools_view::GrammarState::Failed.glyph());
        assert_eq!(shown[2].errors, 0);
    }
}
