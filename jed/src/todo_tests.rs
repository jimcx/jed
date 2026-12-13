//! End-to-end tests for single PLAN.md TODO items, one `mod` per item.
//!
//! - `task_environments`: `[environments.<name>]` in `tasks.toml` / `.workspace`; "Tasks: Select
//!   Environment" picks one (or none); a task's `{{NAME}}`s are filled from it, a missing name
//!   stops the run with a message; the status bar's `Env:` item shows it and opens the picker; the
//!   session keeps it; `.workspace`'s environments need trust.
//!
//! - `render_whitespace`: spaces drawn as `·` and tabs as `→` (in the tab's first cell) in
//!   `editorWhitespace.foreground` (over syntax colours), text columns unchanged, under the
//!   selection background and never dimming a drawn cursor; each of VS Code's modes (`none` / `boundary` / `selection` /
//!   `trailing` / `all`) from `settings.toml` and `.workspace`, a bad value reported; "View:
//!   Toggle Render Whitespace" from the palette, session-only and kept across a `.workspace` reload.
//! - `scroll_bars`: a vertical scroll bar in each editor group's last column (text and diff
//!   tabs): the thumb sized to the screen's share and placed at the top line, none for a text
//!   that fits; pressing the thumb and dragging scrolls (also with the pointer off the bar, until
//!   release), a press on the track centres the thumb there, neither moving a cursor nor focusing
//!   the group; the wheel over it scrolls; a press reported past the right edge grabs it; hover / drag colours (no hover left after a release
//!   elsewhere); text clicks unchanged; below the changed-on-disk banner, none for a group
//!   without tabs, the find widget left of it, tiny editors.
//! - `side_scroll_bars`: the same bar in the last column of the explorer tree, the Search view's
//!   results, the Source Control list and the bottom panel's Problems / Locations lists: the
//!   thumb from the list's rows, height and top; hover, press-and-drag (off the bar and past the
//!   end: where the wheel's end is), a press on the track, the wheel over it; the list's
//!   selection and the focus unchanged; counts, git letters and buttons left of it; lists that
//!   fit show no thumb and their bar ignores clicks; no bar for an empty list or another tab;
//!   a drag whose list goes away (another view, the panel hidden, another tab) scrolls nothing.
//! - `inline_blame`: "Git: Toggle Inline Blame" (off by default; palette or command) draws the
//!   primary cursor line's blame `GAP` cells after its text in
//!   `git.blame.editorDecorationForeground` (`Ann, 6 yr ago • First commit`), following the
//!   cursor without recomputing; hidden by a selection over lines; "Uncommitted changes" for an
//!   unsaved edit (after the delay), back after undo; a new commit outside jed shows; cut with
//!   "…" at the text area's edge (not on the scroll bar), none on a line filling the width,
//!   the text never moved; nothing for untracked files, outside a repository, or toggled off;
//!   staged lines still uncommitted; nothing computed while off or for background tabs; turned
//!   off and on again it is blamed afresh (an amended HEAD commit shows).
//! - `review_blame`: inline blame in a review diff: the caret's right-side line's label after
//!   its text, none on a deleted line, with a selection over lines or with blame off; its hash
//!   opens the commit.
//! - `folder_filter`: the Search view's files to include / exclude (shown by `…` / Cmd+Shift+J)
//!   narrow the search as the reference filtered by hand (folder names, paths, `*.md`, lists),
//!   on top of `.workspace`'s excludes; exclude beats include; `!` within a field; dirty buffers
//!   (also ones whose file is gone) filtered the same way; an invalid glob's error and nothing
//!   run; hidden fields still apply (`…` lit); Tab / Shift+Tab, clicks, pastes, the debounce and
//!   the list below them; "Find in Folder…" from an explorer folder's right-click and the
//!   palette (a file's right-click still shows its history).
//! - `rust_language_server`: `rust-analyzer` is the built-in server for Rust (no
//!   `initializationOptions`; `.workspace` `[lsp.rust]` overrides it when trusted); work-done
//!   progress shows in the status bar ("rust-analyzer: Indexing 40% 3/25 (core)") until it ends;
//!   ContentModified answers are dropped quietly; a server dying during `initialize` says why
//!   (its last stderr line); and against the real `rust-analyzer` (skipped
//!   with a note when it doesn't run) on a tiny crate: hover, definition, references, completion,
//!   `cargo check` errors on save, rename and format document.
//! - `revert_hunks`: a red Revert button (`diffEditor.revertAction`) on each change's first row
//!   of an unstaged diff (Index ↔ Working Tree) — the left column's right end side by side, left
//!   of Stage inline — and "Git: Revert Change at Cursor": an open file's buffer gets the index's
//!   lines back as `git checkout -p` would write them (dirty, disk and index untouched, one undo
//!   step each), refused when the buffer changed since the diff; a file not open is rewritten on
//!   disk (index untouched, not opened, its text before kept in the file history), refused when
//!   it changed; none on staged or Compare with Disk diffs, refused for an untracked file.
//! - `back_forward`: Go Back / Go Forward (Ctrl+- / Ctrl+Shift+-; Linux Ctrl+Alt+-) return to
//!   the places before jumps — quick open, go to line, Cmd+Home / End, switching tabs, F8, go to
//!   definition (here and in a file not open), a Search view result, a Problems / Locations list
//!   row, quick open's `:line` and `file:line` in the same file — with their selection and
//!   scroll, and forward again; a new jump drops the forward entries; a move of 10+ lines in one
//!   step is recorded (10 lines are, 9 aren't), edits aren't; edits before an entry (and a
//!   reload from disk) move it; a closed tab's file is reopened, a file deleted from disk
//!   skipped; a closed group's place opens in the active group; a diff tab counts as its file;
//!   at most 50 entries.
//! - `diff_syntax`: diff tabs draw both sides in the file's syntax colours (token foregrounds),
//!   side by side and inline, a block comment over several lines coloured where only its middle
//!   line changed, under the removed / inserted line and changed-part backgrounds; plain over
//!   `syntax_max_bytes` and for an unknown extension; `.workspace` associations pick the
//!   language; a comment opened above a scrolled view coloured; an edit of the open buffer
//!   re-coloured after the diff's reload.
//! - `indent_lines`: Tab with a selection over lines (or a whole line) indents every line it
//!   touches (empty ones skipped; one ending at a line's start doesn't take it), a cursor or
//!   part of a line still gets a tab; Shift+Tab outdents (also at a cursor), Cmd+] / Cmd+[
//!   (Linux Ctrl) indent / outdent whatever the selection; to the next / previous tab stop
//!   (fewer spaces than a level outdent to none); tabs from `insert_spaces = false` or a
//!   Makefile; selections keep their text and direction; several selections, each line once;
//!   one undo step each, none when nothing changes; refused on a read-only buffer; the
//!   line-command budget at 61k selections (release).
//! - `resize_pointer`: the mouse pointer is a resize arrow (OSC 22: `ew-resize` / `ns-resize`)
//!   over the side panel's edge, the bottom panel's top border and split dividers (by
//!   direction), kept while dragging one wherever the pointer goes, back to the default
//!   elsewhere and during a text drag.
//! - `diff_open_file`: "Git: Toggle Changes / File" switches between a file and its diff tab
//!   (the group's own, else its changes), each landing on the other's cursor line; the diff
//!   header's Open File button opens the file there, also when it isn't open yet.
//! - `first_reveal`: a list's selection revealed before it was ever drawn scrolls on its first
//!   draw, the least that shows it: Ctrl+Shift+G keeps "Changes" above the first file, the
//!   Explorer's start file far down a long folder lands on the bottom row, and the Search
//!   view's results, Problems, Locations (Shift+F12), the Tools view and Git History keep the
//!   row above the selected one in view.
//! - `cursor_style`: `cursor_style` (`line` default / `block` / `underline`) and
//!   `cursor_blinking` (default true): secondary cursors drawn underlined (in
//!   `editor.cursor.secondaryUnderline`) for `line` / `underline`, reversed for `block`, mid-line
//!   and at a line's end; a `.workspace` reload sends the new DECSCUSR once (the bytes enter /
//!   restore write: `terminal`'s unit tests); a task's own DECSCUSR stays in its terminal.
//! - `move_tabs`: "View: Move Editor into Next / Previous Group" (Ctrl+Cmd+Right / Left; Linux
//!   Ctrl+Alt+Right / Left) moves the active tab, its selections and scroll kept, into the
//!   neighbouring group in reading order (right of its active tab), which gets the focus (also
//!   from the explorer); with no next group into a new split to the right, a group's only tab
//!   with none stays put, no previous group does nothing; a group left empty closes; into a group showing the same buffer the tab there takes the
//!   moved view (no duplicate); diff tabs move too. "View: Move Editor Left / Right"
//!   (Cmd+Shift+PageUp / PageDown; Linux Ctrl) swaps it with its neighbour, no wrap, still
//!   active and shown in a full tab bar.
//! - `text_field_keys`: text fields take the editor's keys — Shift+Home then typing replaces the
//!   find query (matches follow), line start / end keys (Home / End; Cmd+Left / Right, Ctrl+A / E
//!   on macOS; Ctrl+Home / End on Linux), word deletes and Home / End in the Search view's query,
//!   Cmd+A / C / X in the find widget (`app.clipboard`; nothing copied without a selection; Linux
//!   Ctrl+V pastes), global and find-context `keybindings.toml` rebinds applying in the field (not
//!   the editor), global non-field commands still running from a field (Cmd+B, Cmd+Shift+P), the
//!   palette and a rename prompt's field, the selected range drawn selected (find widget and
//!   prompt), a long query scrolled to the cursor and a short one drawn from the input's start.
//! - `text_field_mouse`: a click in the find widget's query / replace, the Search view's query
//!   and the palette's input places the cursor where clicked (through the field's sideways
//!   scroll), a drag selects (past either end selecting to it), Shift+click extends, a double
//!   click selects the word and a triple click all; the clicked input takes the focus.
//! - `mru`: the command palette and quick open list the last 20 commands picked from the palette
//!   and the last 20 files opened first while their input is empty, most recent first, without
//!   duplicates (a file's walk row kept out by its recent row); a typed query keeps the fuzzy
//!   score; a key-bound command isn't recorded; both lists stop at 20; a failed open isn't
//!   recorded, and a file opened through a `..` spelling is normalized so it can't duplicate.
//! - `window_identity`: `.workspace` `[window] title` names the window `jed <title>` (the OSC 2
//!   title only; the user vars and OSC 7 keep the root) and `status_bar` tints the status bar
//!   from `Theme`'s `statusBar.<colour>` keys; each colour draws, live reload updates both
//!   (the title re-sent, not pushed) and a bad colour is reported with the last good kept.
//! - `title_bar`: `[window] title_bar = true` draws a row at the top with `jed <root>` (or
//!   `jed <title>`) on an indigo background and `[[window.buttons]]` at its right (label
//!   override, defaults to the command's title / task's name); a click runs the command or task,
//!   and the rest of the screen lays out one row lower.
//! - `term_mouse`: mouse events reach a shell or task tab's program as xterm's mouse input when
//!   it asked for them (clicks, drags, moves and the wheel as SGR bytes, the run's own cells), a
//!   left click still focusing it; with the mouse off nothing reaches the program and the wheel
//!   scrolls the scrollback, as it does while the view is scrolled back.
//! - `copy_paths`: "File: Copy Path of Active File" and "File: Copy Relative Path of Active File"
//!   (palette commands) put the active file's absolute path, and its path relative to the
//!   workspace root (the absolute path again when the file isn't inside it), on the clipboard; the
//!   active file is a text or diff tab's, and there's nothing for a tab without one.
//! - `explorer_path_commands`: "Explorer: Copy Path" / "Copy Relative Path" copy the selected row's
//!   path, "Explorer: Reveal Active File" expands to and selects the active file's row (a diff
//!   tab's too) and focuses the explorer, and "Explorer: Collapse Folders" closes every folder;
//!   with nothing selected / no active file they leave the clipboard and focus alone. Reveal in
//!   Finder's program and arguments and its failure warning are unit-tested in `app/side.rs` (no
//!   program is spawned).
//! - `live_reload`: `settings.toml` and `keybindings.toml` reload when they change (the config dir
//!   is watched, non-recursively): the user's settings apply live, still layered under
//!   `.workspace` per key (a `.workspace` reload re-layers the same values), a new binding works
//!   without a restart, a `[lsp.<id>]` change replaces the user's servers, and a file that can't
//!   be read or parsed is reported while the last good settings / keymap stay.
//! - `selection_highlight`: the selected text's other occurrences drawn in
//!   `editor.selectionHighlight` (literal, case-sensitive, one line, not blank), `N occurrences`
//!   in the status bar unless the find widget is open, re-searched after an edit, off with the
//!   `selection_highlight` setting.
//! - `keyboard_protocol`: the start-up kitty-protocol warning shows in a terminal without the
//!   protocol and no terminal (jed-gui) shows none; typing reaches the buffer in both.
//! - `open_order`: the file asked for last stays active when reads finish out of order.
//! - `switch_header_source`: Switch Header/Source opens the file clangd's
//!   `textDocument/switchSourceHeader` names; a `null` answer falls back to a same-stem file of
//!   the other kind in the folder; none there says so.

mod render_whitespace {
    use std::fs;
    use std::path::{Path, PathBuf};

    use crossterm::event::{KeyCode as K, KeyModifiers as M};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Position;
    use ratatui::style::{Color, Modifier};

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::config::settings;
    use crate::edit::RenderWhitespace;

    fn write(root: &Path, rel: &str, text: &str) -> PathBuf {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    /// An app on `<dir>/ws` (`.workspace` text `workspace`), the user's `settings.toml` holding
    /// `[settings]` + `user`, with `a.txt` (holding `text`) open. Returns it, the root and the
    /// `settings.toml` path.
    fn open_app(dir: &tempfile::TempDir, user: &str, workspace: &str, text: &str) -> (App, PathBuf, PathBuf) {
        open_file(dir, user, workspace, "a.txt", text)
    }

    /// `open_app` with the open file named `name`.
    fn open_file(
        dir: &tempfile::TempDir,
        user: &str,
        workspace: &str,
        name: &str,
        text: &str,
    ) -> (App, PathBuf, PathBuf) {
        let base = crate::workspace::normalize(dir.path());
        let config_dir = base.join("config");
        let user_file = write(&config_dir, settings::FILE_NAME, &format!("[settings]\n{user}"));
        let root = base.join("ws");
        write(&root, ".workspace", workspace);
        let path = write(&root, name, text);
        let loaded = settings::load(&user_file);
        let ws = crate::workspace::Workspace::load(root.clone()).with_user_settings(loaded.overrides);
        let trust = crate::workspace::trust::TrustStore::load(base.join("trust.toml"));
        let initial = crate::app::InitialFile {
            buffer: Buffer::open(&path).unwrap(),
            goto: None,
        };
        let mut app = App::new(ws, trust, Some(initial), true);
        app.config_dir = config_dir;
        app.report_errors(loaded.errors);
        app.enable_file_watching();
        app.test_start();
        (app, root, user_file)
    }

    fn draw(app: &mut App) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(80, 12)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    /// A drawn cell of the text area: its symbol, foreground, background, modifiers.
    struct Cell {
        sym: String,
        fg: Color,
        bg: Color,
        modifier: Modifier,
    }

    /// The first `n` cells of buffer line `line` (with no scrolling).
    fn cells(app: &App, term: &Terminal<TestBackend>, line: u16, n: u16) -> Vec<Cell> {
        let text = app.hits.groups[0].text;
        (0..n)
            .map(|x| {
                let c = &term.backend().buffer()[(text.x + x, text.y + line)];
                Cell {
                    sym: c.symbol().to_string(),
                    fg: c.fg,
                    bg: c.bg,
                    modifier: c.modifier,
                }
            })
            .collect()
    }

    /// Buffer line `line` as drawn, `n` cells.
    fn row(app: &App, term: &Terminal<TestBackend>, line: u16, n: u16) -> String {
        cells(app, term, line, n).iter().map(|c| c.sym.as_str()).collect()
    }

    /// Draws and returns buffer line 0's first 12 cells.
    fn drawn_line0(app: &mut App) -> String {
        let term = draw(app);
        row(app, &term, 0, 12)
    }

    fn dim(app: &App) -> Color {
        app.theme.get("editorWhitespace.foreground").fg.unwrap()
    }

    fn run_command(app: &mut App, title: &str) {
        app.test_execute(Command::ShowCommands);
        app.type_text(title);
        let p = app.palette.as_ref().unwrap();
        assert_eq!(p.rows[p.selected].label, title);
        app.press(K::Enter, M::NONE);
    }

    const TEXT: &str = "\tab  c d \n\nend\n";

    #[tokio::test(flavor = "multi_thread")]
    async fn all_by_default_draws_dots_and_arrows_without_moving_text() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _, _) = open_app(&dir, "", "", TEXT);
        assert_eq!(app.settings.render_whitespace, RenderWhitespace::All, "the default");
        // The cursor away from the whitespace (cursor cells aren't dimmed).
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 0, 12), "→   ab··c·d·");
        let cs = cells(&app, &term, 0, 12);
        for x in [0, 6, 7, 9, 11] {
            assert_eq!(cs[x].fg, dim(&app), "cell {x} in the whitespace colour");
        }
        assert_ne!(cs[4].fg, dim(&app), "text keeps its colour");

        // Off: the same columns, blanks instead of glyphs.
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _, _) = open_app(&dir, "render_whitespace = \"none\"\n", "", TEXT);
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 0, 12), "    ab  c d ");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn boundary_skips_single_spaces_between_words() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _, _) = open_app(&dir, "render_whitespace = \"boundary\"\n", "", TEXT);
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 0, 12), "→   ab··c d·");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn trailing_draws_only_whitespace_at_line_ends() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _, _) = open_app(&dir, "render_whitespace = \"trailing\"\n", "", "\ta b  \n  \nx\n");
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 0, 9), "    a b··");
        assert_eq!(row(&app, &term, 1, 3), "·· ", "a blank line is all trailing");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn selection_draws_only_selected_whitespace_on_the_selection_background() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _, _) = open_app(&dir, "render_whitespace = \"selection\"\n", "", "a b c\nd e\n");
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 0, 5), "a b c", "nothing selected");
        // Select "a b" (Shift+Right × 3).
        for _ in 0..3 {
            app.press(K::Right, M::SHIFT);
        }
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 0, 5), "a·b c");
        assert_eq!(row(&app, &term, 1, 3), "d e");
        let cs = cells(&app, &term, 0, 2);
        let selection = app.theme.get("editor.selection").bg.unwrap();
        assert_eq!(
            (cs[1].fg, cs[1].bg),
            (dim(&app), selection),
            "glyph colour over the selection"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn select_all_keeps_the_glyphs_under_the_selection_background() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _, _) = open_app(&dir, "", "", TEXT);
        app.test_execute(Command::SelectAll);
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 0, 12), "→   ab··c·d·");
        let selection = app.theme.get("editor.selection").bg.unwrap();
        let cs = cells(&app, &term, 0, 12);
        for x in [0, 6, 11] {
            assert_eq!((cs[x].fg, cs[x].bg), (dim(&app), selection), "cell {x}");
        }
        for (x, c) in cs.iter().enumerate().take(4).skip(1) {
            assert_eq!(c.bg, selection, "the tab's cell {x} is selected too");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_whitespace_colour_wins_over_syntax_colours() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _, _) = open_file(&dir, "", "", "a.py", "x = \"a b\"\n");
        assert!(app.settle(|a| a.active_buffer().unwrap().syntax.tree().is_some()).await);
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 0, 9), "x·=·\"a·b\"");
        let cs = cells(&app, &term, 0, 9);
        let string = app.theme.get("string").fg.unwrap();
        assert_eq!(cs[5].fg, string, "the string is coloured");
        assert_eq!(cs[6].fg, dim(&app), "a space in the string in the whitespace colour");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cursors_on_a_space_stay_visible() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _, _) = open_app(&dir, "", "", "a b\na b\n");
        app.press(K::Right, M::NONE);
        app.test_execute(Command::AddCursorBelow);
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 0, 3), "a·b");
        assert_eq!(row(&app, &term, 1, 3), "a·b");
        let text = app.hits.groups[0].text;
        // The primary: the terminal's cursor on the `·`, not dimmed.
        let mut term = term;
        let at = term.get_cursor_position().unwrap();
        let (line, other) = if at == Position::new(text.x + 1, text.y) {
            (0, 1)
        } else {
            (1, 0)
        };
        assert_eq!(
            at,
            Position::new(text.x + 1, text.y + line),
            "the terminal cursor on a `·`"
        );
        let primary = &cells(&app, &term, line, 2)[1];
        assert_ne!(primary.fg, dim(&app), "the primary's cell isn't dimmed");
        // The secondary: an underlined cell (`cursor_style = "line"`), not in the dim colour
        // (under `block` it's reversed: the dim colour would be its background).
        let secondary = &cells(&app, &term, other, 2)[1];
        assert!(secondary.modifier.contains(Modifier::UNDERLINED));
        assert_ne!(secondary.fg, dim(&app), "the secondary cursor isn't dimmed");
        assert_eq!(secondary.sym, "·");

        // Unfocused, no terminal cursor marks the primary: its `·` is dimmed like the others.
        app.test_execute(Command::FocusExplorer);
        let term = draw(&mut app);
        assert_eq!(cells(&app, &term, line, 2)[1].fg, dim(&app));
        let secondary = &cells(&app, &term, other, 2)[1];
        assert!(secondary.modifier.contains(Modifier::UNDERLINED));
        assert_ne!(secondary.fg, dim(&app));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn toggle_flips_between_none_and_the_setting_for_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let user = "render_whitespace = \"boundary\"\n";
        let (mut app, root, user_file) = open_app(&dir, user, "", TEXT);
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        assert_eq!(drawn_line0(&mut app), "→   ab··c d·");
        run_command(&mut app, "View: Toggle Render Whitespace");
        assert_eq!(app.last_command, Some(Command::ToggleRenderWhitespace));
        assert_eq!(app.render_whitespace(), RenderWhitespace::None);
        assert_eq!(drawn_line0(&mut app), "    ab  c d ");
        assert_eq!(
            fs::read_to_string(&user_file).unwrap(),
            format!("[settings]\n{user}"),
            "never written to settings.toml"
        );
        assert_eq!(fs::read_to_string(root.join(".workspace")).unwrap(), "");

        // A `.workspace` reload changes the setting but keeps the toggle.
        fs::write(
            root.join(".workspace"),
            "[settings]\nrender_whitespace = \"trailing\"\n",
        )
        .unwrap();
        assert!(
            app.settle(|a| a.settings.render_whitespace == RenderWhitespace::Trailing)
                .await
        );
        assert_eq!(drawn_line0(&mut app), "    ab  c d ", "still toggled off");
        // Toggled back: the setting as it is now.
        app.test_execute(Command::ToggleRenderWhitespace);
        assert_eq!(drawn_line0(&mut app), "    ab  c d·");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn toggle_turns_all_on_when_the_setting_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _, _) = open_app(&dir, "render_whitespace = \"none\"\n", "", TEXT);
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        assert_eq!(drawn_line0(&mut app), "    ab  c d ");
        app.test_execute(Command::ToggleRenderWhitespace);
        assert_eq!(drawn_line0(&mut app), "→   ab··c·d·");
        app.test_execute(Command::ToggleRenderWhitespace);
        assert_eq!(drawn_line0(&mut app), "    ab  c d ");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn workspace_setting_wins_over_the_users() {
        let dir = tempfile::tempdir().unwrap();
        let ws = "[settings]\nrender_whitespace = \"trailing\"\n";
        let (mut app, _, _) = open_app(&dir, "render_whitespace = \"none\"\n", ws, TEXT);
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        assert_eq!(app.settings.render_whitespace, RenderWhitespace::Trailing);
        assert_eq!(drawn_line0(&mut app), "    ab  c d·");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_bad_value_is_reported() {
        // In settings.toml: reported and skipped, the other keys apply.
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root, _) = open_app(&dir, "render_whitespace = \"sometimes\"\ntab_width = 2\n", "", TEXT);
        let msg = app.message.as_ref().map(|m| m.text.clone()).unwrap_or_default();
        assert!(msg.contains("render_whitespace"), "{msg}");
        assert_eq!(
            app.settings.render_whitespace,
            RenderWhitespace::All,
            "the default stays"
        );
        assert_eq!(app.settings.tab_width, 2);

        // In `.workspace`: the file is rejected (as any bad `.workspace`), the last good one kept.
        fs::write(
            root.join(".workspace"),
            "[settings]\nrender_whitespace = \"sometimes\"\n",
        )
        .unwrap();
        assert!(app.settle(|a| a.workspace.config_error.is_some()).await);
        let error = app.workspace.config_error.clone().unwrap();
        assert!(
            error.contains("render_whitespace") || error.contains("sometimes"),
            "{error}"
        );
        assert_eq!(app.settings.render_whitespace, RenderWhitespace::All);
    }
}

mod scroll_bars {
    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind as Mouse};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Rect;
    use ratatui::style::Color;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::buffer::pos;
    use crate::command::Command;
    use crate::layout::GroupId;
    use crate::scrollbar::Scroll;
    use crate::selection::Selections;

    const DOWN: Mouse = Mouse::Down(MouseButton::Left);
    const DRAG: Mouse = Mouse::Drag(MouseButton::Left);
    const UP: Mouse = Mouse::Up(MouseButton::Left);

    fn numbered(lines: usize) -> String {
        (1..=lines).map(|i| format!("line {i}\n")).collect()
    }

    /// An app with `a.txt` holding `text` open, drawn once (80×24: 22 text rows).
    fn open_app(dir: &tempfile::TempDir, text: &str) -> (App, Terminal<TestBackend>) {
        let root = crate::workspace::normalize(dir.path());
        let path = root.join("a.txt");
        std::fs::write(&path, text).unwrap();
        let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&path).unwrap());
        app.enable_file_watching();
        app.test_start();
        let term = draw(&mut app);
        (app, term)
    }

    fn draw(app: &mut App) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    fn group(app: &App, g: GroupId) -> &crate::layout::GroupHit {
        app.hits.group(g).unwrap()
    }

    fn track(app: &App, g: GroupId) -> Rect {
        group(app, g).scrollbar.expect("a scroll bar").track
    }

    fn slider(app: &App, key: &str) -> Color {
        app.theme.get(key).bg.unwrap()
    }

    /// The track's rows (from its top) drawn in the slider colour `key`, as (start, len); also
    /// checks they are the rows the hit map says.
    fn drawn_thumb(app: &App, term: &Terminal<TestBackend>, g: GroupId, key: &str) -> Option<(u16, u16)> {
        let t = track(app, g);
        let colour = slider(app, key);
        let rows: Vec<u16> = (0..t.height)
            .filter(|&y| crate::scrollbar::lit(term, t.x, t.y + y, colour))
            .collect();
        let drawn = rows.first().map(|&s| (s, rows.len() as u16));
        if let Some((s, n)) = drawn {
            assert_eq!(rows, (s..s + n).collect::<Vec<_>>(), "one run");
        }
        let hit = group(app, g).scrollbar.unwrap().thumb.map(|t| (t.start, t.len));
        if drawn.is_some() || key == "scrollbarSlider.background" {
            assert_eq!(drawn, hit, "drawn where the hit map says");
        }
        drawn
    }

    fn thumb(app: &App, term: &Terminal<TestBackend>) -> Option<(u16, u16)> {
        drawn_thumb(app, term, app.groups.active, "scrollbarSlider.background")
    }

    fn top(app: &App) -> usize {
        app.group().active_tab().unwrap().view.top_line()
    }

    fn selections(app: &App) -> Selections {
        app.group().active_tab().unwrap().view.selections.clone()
    }

    /// The thumb the state says, for comparing with what's drawn.
    fn expected(app: &App) -> (u16, u16) {
        let tab = app.group().active_tab().unwrap();
        let lines = pos::line_count(&app.active_buffer().unwrap().rope);
        let t = Scroll::text(lines, tab.view.height, tab.view.top_line())
            .vthumb(track(app, app.groups.active).height)
            .unwrap();
        (t.start, t.len)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_thumb_has_half_row_resolution_with_half_blocks_at_its_ends() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, term) = open_app(&dir, &numbered(200));
        let t = track(&app, app.groups.active);
        let colour = slider(&app, "scrollbarSlider.background");
        let text = group(&app, app.groups.active).text;
        let glyph = |term: &Terminal<TestBackend>, y: u16| term.backend().buffer()[(t.x, t.y + y)].clone();
        // At the top the thumb starts on a cell boundary: no half block there.
        assert_ne!(glyph(&term, 0).symbol(), "▄");
        let mut seen = std::collections::BTreeSet::new();
        // Scrolling a few lines at a time walks the thumb through half-row positions, so the
        // blocks at its ends show up (and are the slider's colour on the track's background).
        for _ in 0..70 {
            app.mouse(Mouse::ScrollDown, text.x + 2, text.y + 2);
            let term = draw(&mut app);
            let halves = {
                let tab = app.group().active_tab().unwrap();
                let lines = pos::line_count(&app.active_buffer().unwrap().rope);
                Scroll::text(lines, tab.view.height, tab.view.top_line())
                    .vthumb_halves(t.height)
                    .unwrap()
            };
            for y in 0..t.height {
                let c = glyph(&term, y);
                let (top, bottom) = (
                    2 * y >= halves.start && 2 * y < halves.start + halves.len,
                    2 * y + 1 >= halves.start && 2 * y + 1 < halves.start + halves.len,
                );
                match (top, bottom) {
                    (true, true) => assert_eq!(c.bg, colour, "full cell {y}"),
                    (true, false) => assert_eq!((c.symbol(), c.fg), ("▀", colour), "upper half {y}"),
                    (false, true) => assert_eq!((c.symbol(), c.fg), ("▄", colour), "lower half {y}"),
                    (false, false) => assert_ne!(c.bg, colour, "track {y}"),
                }
                if top != bottom {
                    seen.insert(c.symbol().to_string());
                }
            }
            // The hit map covers every cell the thumb touches, half blocks included.
            let hit = group(&app, app.groups.active).scrollbar.unwrap().thumb.unwrap();
            assert_eq!(
                (hit.start, hit.start + hit.len),
                (halves.start / 2, (halves.start + halves.len).div_ceil(2))
            );
        }
        assert!(seen.contains("▀") && seen.contains("▄"), "{seen:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_long_text_shows_a_thumb_sized_to_the_screen_at_the_top_line() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, term) = open_app(&dir, &numbered(200));
        let group_hit = group(&app, app.groups.active);
        let editor = group_hit.editor;
        let marks = group_hit.marks.expect("a text tab has a marks column");
        let t = track(&app, app.groups.active);
        assert_eq!(
            (t.x, t.y, t.width),
            (marks.x + 1, marks.y, 1),
            "right of the marks column"
        );
        assert_eq!(
            (marks.x, marks.width),
            (editor.x + editor.width, 1),
            "beside the editor"
        );
        assert_eq!(t.height, 22);
        let text = group_hit.text;
        assert_eq!(text.x + text.width, marks.x, "the text ends before the marks column");
        assert_eq!(app.group().active_tab().unwrap().view.width, text.width as usize);
        // 201 lines (the last empty) on 22 rows, scrollable until the last is at the top:
        // 22 / (200 + 22) of the track.
        assert_eq!(thumb(&app, &term), Some((0, 2)));

        // Scrolled down: the thumb follows the top line.
        for delta in [3, 30, 120] {
            for _ in 0..delta / 3 {
                app.mouse(Mouse::ScrollDown, text.x + 2, text.y + 2);
            }
            let term = draw(&mut app);
            assert_eq!(thumb(&app, &term), Some(expected(&app)));
        }
        let term = draw(&mut app);
        assert!(thumb(&app, &term).unwrap().0 > 0);
        // At the end: the thumb at the end of the track.
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        let term = draw(&mut app);
        let (start, len) = thumb(&app, &term).unwrap();
        assert!(start + len < 22, "the last line isn't at the top yet");
        for _ in 0..100 {
            app.mouse(Mouse::ScrollDown, text.x + 2, text.y + 2);
        }
        assert_eq!(top(&app), 200, "the last line at the top");
        let term = draw(&mut app);
        assert_eq!(thumb(&app, &term), Some((20, 2)));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_text_that_fits_shows_no_thumb_and_the_bar_ignores_clicks() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, term) = open_app(&dir, &numbered(5));
        assert_eq!(thumb(&app, &term), None);
        let t = track(&app, app.groups.active);
        let before = selections(&app);
        app.mouse(DOWN, t.x, t.y + 10);
        app.mouse(DRAG, t.x, t.y + 15);
        app.mouse(UP, t.x, t.y + 15);
        assert_eq!((top(&app), selections(&app)), (0, before));
        // Scrolled with the wheel (the last line can go to the top): a thumb to drag back with.
        app.mouse(Mouse::ScrollDown, t.x - 5, t.y + 1);
        assert_eq!(top(&app), 3);
        let term = draw(&mut app);
        let (start, len) = thumb(&app, &term).unwrap();
        assert!(start > 0, "{start} {len}");
        app.mouse(DOWN, t.x, t.y + start);
        app.mouse(DRAG, t.x, 0);
        assert_eq!(top(&app), 0);
        // While held at the top the drag goes on (the thumb stays drawn, active).
        let term = draw(&mut app);
        assert_eq!(
            drawn_thumb(&app, &term, app.groups.active, "scrollbarSlider.activeBackground").map(|t| t.0),
            Some(0)
        );
        // Back to where it was grabbed: the first row the thumb is drawn there for (the thumb
        // moves in half rows, so the pointer's cell 2 is half row 4: row 3 is the first drawn there).
        app.mouse(DRAG, t.x, t.y + start);
        assert_eq!((start, top(&app)), (2, 3));
        app.mouse(DRAG, t.x, 0);
        app.mouse(UP, t.x, 0);
        let term = draw(&mut app);
        assert_eq!(thumb(&app, &term), None, "released at the top: hidden again");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn dragging_the_thumb_scrolls_and_moves_no_cursor() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, term) = open_app(&dir, &numbered(1000));
        app.press(K::Down, M::NONE);
        app.press(K::Down, M::SHIFT);
        let before = selections(&app);
        let t = track(&app, app.groups.active);
        let (start, len) = thumb(&app, &term).unwrap();
        assert_eq!((start, len), (0, 1));
        // Grab it (the pointer over it first, as a real press) and drag 10 rows down: the
        // thumb follows the pointer exactly.
        app.mouse(Mouse::Moved, t.x, t.y);
        app.mouse(DOWN, t.x, t.y);
        assert_eq!(top(&app), 0, "a press on the thumb doesn't scroll");
        app.mouse(DRAG, t.x, t.y + 10);
        let at_10 = top(&app);
        assert!(at_10 > 0);
        let term = draw(&mut app);
        assert_eq!(
            drawn_thumb(&app, &term, app.groups.active, "scrollbarSlider.activeBackground"),
            Some((10, 1))
        );
        // The pointer off the bar, even off the editor: the drag goes on by its row.
        app.mouse(DRAG, 2, t.y + 15);
        let at_15 = top(&app);
        assert!(at_15 > at_10);
        let term = draw(&mut app);
        assert_eq!(
            drawn_thumb(&app, &term, app.groups.active, "scrollbarSlider.activeBackground"),
            Some((15, 1))
        );
        // Past the bottom: the last line at the top.
        app.mouse(DRAG, 2, 23);
        assert_eq!(top(&app), 1000);
        app.mouse(UP, 2, 23);
        // Released: later drags do nothing.
        app.mouse(DRAG, t.x, t.y);
        assert_eq!(top(&app), 1000);
        assert_eq!(selections(&app), before, "selections untouched");
        let term = draw(&mut app);
        assert_eq!(
            thumb(&app, &term),
            Some((21, 1)),
            "released away from the pointer: the normal colour, not the hover from before the press"
        );
        assert_eq!(app.ui.focus, crate::app::Focus::Editor);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn grabbing_a_long_thumb_keeps_the_grabbed_cell_under_the_pointer() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, term) = open_app(&dir, &numbered(40));
        let t = track(&app, app.groups.active);
        let (start, len) = thumb(&app, &term).unwrap();
        assert_eq!((start, len), (0, 8), "22 rows of 62");
        // Grabbed by its 5th cell, moved 6 rows down.
        app.mouse(DOWN, t.x, t.y + 4);
        app.mouse(DRAG, t.x, t.y + 10);
        let term = draw(&mut app);
        assert_eq!(
            drawn_thumb(&app, &term, app.groups.active, "scrollbarSlider.activeBackground"),
            Some((6, 8))
        );
        // And back above its start: the top.
        app.mouse(DRAG, t.x, t.y + 1);
        assert_eq!(top(&app), 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_press_on_the_track_centres_the_thumb_there_and_grabs_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, &numbered(100));
        let before = selections(&app);
        let t = track(&app, app.groups.active);
        app.mouse(DOWN, t.x, t.y + 15);
        let term = draw(&mut app);
        let (start, len) = drawn_thumb(&app, &term, app.groups.active, "scrollbarSlider.activeBackground").unwrap();
        assert_eq!(len, 4, "22 rows of 121");
        assert_eq!(start, 15 - len / 2, "centred on the pointer");
        let at = top(&app);
        // Held: dragging moves it from there.
        app.mouse(DRAG, t.x, t.y + 16);
        assert!(top(&app) > at);
        app.mouse(UP, t.x, t.y + 16);
        // Above the thumb: back up.
        app.mouse(DOWN, t.x, t.y);
        app.mouse(UP, t.x, t.y);
        assert_eq!(top(&app), 0);
        assert_eq!(selections(&app), before);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_wheel_over_the_bar_scrolls_the_editor() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, &numbered(100));
        let t = track(&app, app.groups.active);
        app.mouse(Mouse::ScrollDown, t.x, t.y + 5);
        assert_eq!(top(&app), 3);
        app.mouse(Mouse::ScrollUp, t.x, t.y + 5);
        assert_eq!(top(&app), 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_pointer_over_the_thumb_draws_it_in_the_hover_colour() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, &numbered(100));
        let t = track(&app, app.groups.active);
        let hover = "scrollbarSlider.hoverBackground";
        app.mouse(Mouse::Moved, t.x, t.y + 1);
        let term = draw(&mut app);
        assert_eq!(drawn_thumb(&app, &term, app.groups.active, hover), Some((0, 4)));
        app.mouse(Mouse::Moved, t.x, t.y + 10);
        let term = draw(&mut app);
        assert_eq!(
            drawn_thumb(&app, &term, app.groups.active, hover),
            None,
            "on the track: not the thumb"
        );
        assert_eq!(thumb(&app, &term), Some((0, 4)));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_click_on_the_text_still_places_the_cursor() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, &numbered(100));
        let text = group(&app, app.groups.active).text;
        app.mouse(DOWN, text.x + 3, text.y + 4);
        app.mouse(UP, text.x + 3, text.y + 4);
        let buf = app.active_buffer().unwrap();
        let head = app.group().active_tab().unwrap().view.selections.primary().head;
        assert_eq!(pos::line_of(&buf.rope, head), 4);
        assert_eq!(head.0, pos::line_start(&buf.rope, 4).0 + 3);
        // The text area's last column, left of the bar: still text.
        app.mouse(DOWN, text.x + text.width - 1, text.y + 2);
        let head = app.group().active_tab().unwrap().view.selections.primary().head;
        assert_eq!(pos::line_of(&app.active_buffer().unwrap().rope, head), 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_bar_of_an_unfocused_group_scrolls_it_without_focusing_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, &numbered(300));
        let left = app.groups.active;
        app.test_execute(Command::SplitRight);
        let right = app.groups.active;
        assert_ne!(left, right);
        let term = draw(&mut app);
        let t = track(&app, left);
        assert!(t.x < track(&app, right).x);
        assert!(drawn_thumb(&app, &term, left, "scrollbarSlider.background").is_some());
        app.mouse(DOWN, t.x, t.y + 20);
        app.mouse(UP, t.x, t.y + 20);
        assert_eq!(app.groups.active, right, "focus stays");
        let view_top = |g| app.groups.get(g).unwrap().active_tab().unwrap().view.top_line();
        assert!(view_top(left) > 200);
        assert_eq!(view_top(right), 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_diff_tab_has_a_bar_over_its_rows() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, &numbered(200));
        // An unsaved change, compared with the file on disk.
        app.type_text("x");
        let path = app.active_buffer().unwrap().path.clone();
        app.open_diff(path, crate::diff_view::Pair::SAVED);
        assert!(
            app.settle(|a| a.group().active_diff().is_some_and(|d| d.doc.is_some()))
                .await
        );
        let term = draw(&mut app);
        let g = app.groups.active;
        let rows = group(&app, g).diff.as_ref().unwrap().rows;
        let marks = group(&app, g).marks.expect("a diff tab has a marks column");
        let t = track(&app, g);
        assert_eq!(
            (marks.x, marks.y, marks.height),
            (rows.x + rows.width, rows.y, rows.height),
            "beside the rows"
        );
        assert_eq!((t.x, t.y, t.height), (marks.x + 1, marks.y, marks.height), "the bar");
        let d = app.group().active_diff().unwrap();
        let n = d.rows().len();
        assert!(n > 100, "{n} rows");
        let drawn = drawn_thumb(&app, &term, g, "scrollbarSlider.background").unwrap();
        let expected = Scroll::rows(n, d.height, d.top).thumb(t.height).unwrap();
        assert_eq!(drawn, (expected.start, expected.len));
        assert!(drawn.0 <= 1, "at the first change, near the top");
        // A cursor move asks the next frame to reveal the cursor; dragged to the bottom before
        // that frame: the last page, the pointer deciding (not snapped back to the cursor).
        app.press(K::Down, M::NONE);
        app.mouse(Mouse::Moved, t.x, t.y + drawn.0);
        app.mouse(DOWN, t.x, t.y + drawn.0);
        app.mouse(DRAG, t.x, 23);
        app.mouse(UP, t.x, 23);
        let term = draw(&mut app);
        let d = app.group().active_diff().unwrap();
        assert_eq!(d.top, n - d.height);
        assert!(d.cursor < 10, "the cursor stays: {}", d.cursor);
        let (start, len) = drawn_thumb(&app, &term, g, "scrollbarSlider.background").unwrap();
        assert_eq!(start + len, t.height, "at the end of the track");
        // The header row's cell isn't part of the track.
        let header = term.backend().buffer()[(t.x, t.y - 1)].bg;
        assert_eq!(Some(header), app.theme.get("diffEditor.header").bg);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_banner_row_is_above_the_bar() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, &numbered(100));
        app.type_text("x");
        let path = app.active_buffer().unwrap().path.clone();
        std::fs::write(&path, numbered(120)).unwrap();
        assert!(app.settle(|a| a.active_buffer().unwrap().disk_conflict.is_some()).await);
        let term = draw(&mut app);
        let g = group(&app, app.groups.active);
        let banner = g.banner.as_ref().expect("the banner").row;
        let t = track(&app, app.groups.active);
        assert_eq!((t.y, t.height), (banner.y + 1, 21), "below the banner");
        assert_eq!((g.editor.y, g.editor.height), (t.y, t.height));
        assert_eq!(app.group().active_tab().unwrap().view.height, 21);
        assert_eq!(thumb(&app, &term), Some(expected(&app)));
        // The banner's row at the right edge is the banner's, not the bar's.
        assert!(matches!(app.hits.hit(t.x, banner.y), crate::layout::Hit::Banner(..)));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_group_without_tabs_has_no_bar() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, &numbered(100));
        let full = {
            let g = group(&app, app.groups.active);
            // The marks column and the scroll bar the tab takes; neither with no tab.
            g.editor.width + 2
        };
        app.test_execute(Command::CloseTab);
        assert!(app.group().tabs.is_empty());
        draw(&mut app);
        let g = group(&app, app.groups.active);
        assert!(g.scrollbar.is_none());
        assert!(g.marks.is_none(), "an empty group has no marks column");
        assert_eq!(g.editor.width, full, "the splash gets the whole width");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_find_widget_sits_left_of_the_bar() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, &numbered(100));
        app.test_execute(Command::OpenFind);
        let term = draw(&mut app);
        let find = app.hits.find.as_ref().expect("the find widget").area;
        let marks = group(&app, app.groups.active).marks.expect("a marks column");
        assert_eq!(find.x + find.width, marks.x, "left of the marks column");
        assert_eq!(thumb(&app, &term), Some((0, 4)), "the thumb not covered");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn tiny_editors_draw_and_take_clicks_without_panicking() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, &numbered(100));
        app.type_text("x");
        let path = app.active_buffer().unwrap().path.clone();
        app.open_diff(path, crate::diff_view::Pair::SAVED);
        assert!(
            app.settle(|a| a.group().active_diff().is_some_and(|d| d.doc.is_some()))
                .await
        );
        let diff = app.group().active;
        for tab in [diff, 0] {
            app.group_mut().active = tab;
            let mut thumbs = 0;
            for h in 4..10 {
                let mut term = Terminal::new(TestBackend::new(40, h)).unwrap();
                term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
                let Some(bar) = app.hits.group(app.groups.active).and_then(|g| g.scrollbar) else {
                    continue;
                };
                let t = bar.track;
                if let Some(th) = bar.thumb {
                    thumbs += 1;
                    assert!(th.len >= 1 && th.start + th.len <= t.height, "{h}: {th:?} on {t:?}");
                }
                for y in t.y..t.y + t.height {
                    app.mouse(DOWN, t.x, y);
                    app.mouse(DRAG, t.x, 0);
                    app.mouse(DRAG, t.x, h - 1);
                    app.mouse(UP, t.x, h - 1);
                    term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
                }
            }
            assert!(thumbs >= 4, "tab {tab}: {thumbs} thumbs drawn");
        }
    }

    /// Cursor to the document start.
    fn doc_start(app: &mut App) {
        app.test_execute(Command::Move {
            motion: crate::command::Motion::DocStart,
            select: false,
        });
    }

    /// The bar is the screen's last column, so the pointer easily overshoots it: a press the
    /// terminal reports past the right edge (in its padding) grabs the bar, as the edge's cell,
    /// and a drag past the edge keeps scrolling.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_press_past_the_right_edge_grabs_the_bar() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _term) = open_app(&dir, &numbered(8000));
        let t = track(&app, app.groups.active);
        assert_eq!(t.x, 79, "the bar is the last column");
        let mid = t.y + t.height / 2;

        // Reported one and more columns past the edge.
        for x in [80, 85] {
            doc_start(&mut app);
            draw(&mut app);
            assert_eq!(top(&app), 0);
            app.mouse(DOWN, x, mid);
            app.mouse(UP, x, mid);
            assert!(
                top(&app) > 3000,
                "a press at column {x} jumps the view: top {}",
                top(&app)
            );
            assert_eq!(selections(&app).primary().head.0, 0, "no cursor moved");
            draw(&mut app);
        }

        // Pressed past the edge, dragged down past it.
        doc_start(&mut app);
        draw(&mut app);
        app.mouse(DOWN, 82, mid);
        let at_mid = top(&app);
        app.mouse(DRAG, 85, mid + 3);
        assert!(top(&app) > at_mid, "the drag scrolls on: {at_mid} → {}", top(&app));
        app.mouse(UP, 85, mid + 3);
    }
}

pub(crate) mod side_scroll_bars {
    use std::fs;
    use std::path::{Path, PathBuf};

    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind as Mouse};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use serde_json::json;

    use crate::app::{App, Focus};
    use crate::buffer::Buffer;
    use crate::buffer::pos::{LspPos, PosEncoding};
    use crate::command::Command;
    use crate::grouped;
    use crate::layout::{PanelTab, ScrollBarHit, ScrollTarget, SidePanel};
    use crate::locations::{Location, Locations};
    use crate::lsp::ServerId;
    use crate::problems;
    use crate::scrollbar::Scroll;
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    const DOWN: Mouse = Mouse::Down(MouseButton::Left);
    const DRAG: Mouse = Mouse::Drag(MouseButton::Left);
    const UP: Mouse = Mouse::Up(MouseButton::Left);
    const NORMAL: &str = "scrollbarSlider.background";
    const HOVER: &str = "scrollbarSlider.hoverBackground";
    const ACTIVE: &str = "scrollbarSlider.activeBackground";

    /// A temp dir with `proj/` (the workspace) and `state/` (the trust store, outside the repo).
    fn dirs() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&state).unwrap();
        (dir, root, state)
    }

    /// `n` files `fNN.txt` in `root`, each holding `text`.
    fn files(root: &Path, n: usize, text: &str) {
        for i in 0..n {
            fs::write(root.join(format!("f{i:02}.txt")), text).unwrap();
        }
    }

    /// The app on `root` with `f00.txt` open (the editor focused), the explorer listed.
    async fn open_app(root: &Path, state: &Path) -> App {
        let ws = Workspace::load(root.to_path_buf());
        let trust = TrustStore::load(state.join("trust.toml"));
        let buffer = Buffer::open(&root.join("f00.txt")).unwrap();
        let initial = crate::app::InitialFile { buffer, goto: None };
        let mut app = App::new(ws, trust, Some(initial), true);
        app.test_start();
        app.test_plain_whitespace();
        assert!(app.settle(|a| a.explorer.row_count() > 0).await);
        app
    }

    fn draw(app: &mut App) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    fn bar(app: &App, t: ScrollTarget) -> ScrollBarHit {
        app.hits.scrollbar(t).expect("a scroll bar")
    }

    /// The track's rows drawn in the slider colour `key` as (start, len), checked to be one run
    /// and (in any colour but a missing one) where the hit map says.
    fn drawn_thumb(app: &App, term: &Terminal<TestBackend>, t: ScrollTarget, key: &str) -> Option<(u16, u16)> {
        let track = bar(app, t).track;
        let colour = app.theme.get(key).bg.unwrap();
        let rows: Vec<u16> = (0..track.height)
            .filter(|&y| crate::scrollbar::lit(term, track.x, track.y + y, colour))
            .collect();
        let drawn = rows.first().map(|&s| (s, rows.len() as u16));
        if let Some((s, n)) = drawn {
            assert_eq!(rows, (s..s + n).collect::<Vec<_>>(), "one run");
        }
        if drawn.is_some() || key == NORMAL {
            assert_eq!(
                drawn,
                bar(app, t).thumb.map(|t| (t.start, t.len)),
                "drawn where the hit map says"
            );
        }
        drawn
    }

    /// What a list's thumb should be: `rows` rows on a track as tall as the list, from `top`.
    fn expected(rows: usize, track: u16, top: usize) -> Option<(u16, u16)> {
        Scroll::rows(rows, track as usize, top)
            .vthumb(track)
            .map(|t| (t.start, t.len))
    }

    /// A list under test: its bar, its row count, its top row and what must not change
    /// (its selection, by key).
    pub(crate) struct List {
        pub(crate) target: ScrollTarget,
        pub(crate) rows: fn(&App) -> usize,
        pub(crate) top: fn(&App) -> usize,
        pub(crate) selection: fn(&App) -> String,
    }

    /// The shared checks: the drawn thumb follows the list's scroll; hover, press-and-drag
    /// (off the bar too, past the end: the wheel's end), a press on the track, the wheel over
    /// the bar; the list's selection and the focus never change.
    pub(crate) fn drag_the_bar(app: &mut App, l: &List) {
        let (t, rows) = (l.target, (l.rows)(app));
        let (focus, selection) = (app.ui.focus, (l.selection)(app));
        let term = draw(app);
        let track = bar(app, t).track;
        let h = track.height;
        assert!(rows > h as usize, "{rows} rows in {h}: the list must not fit");
        assert_eq!((l.top)(app), 0);
        assert_eq!(drawn_thumb(app, &term, t, NORMAL), expected(rows, h, 0));
        let (_, len) = drawn_thumb(app, &term, t, NORMAL).unwrap();
        assert!(len < h);

        // The pointer over the thumb: the hover colour.
        app.mouse(Mouse::Moved, track.x, track.y);
        let term = draw(app);
        assert_eq!(drawn_thumb(app, &term, t, HOVER), Some((0, len)));

        // Pressed and dragged 3 rows: the thumb follows the pointer.
        app.mouse(DOWN, track.x, track.y);
        assert_eq!((l.top)(app), 0, "a press on the thumb doesn't scroll");
        app.mouse(DRAG, track.x, track.y + 3);
        let mid = (l.top)(app);
        assert!(mid > 0);
        let term = draw(app);
        assert_eq!(drawn_thumb(app, &term, t, ACTIVE), Some((3, len)));
        assert_eq!(expected(rows, h, mid), Some((3, len)));

        // Off the bar and past the bottom: the list's end, as the wheel's.
        app.mouse(DRAG, 0, 23);
        let end = rows - h as usize;
        assert_eq!((l.top)(app), end, "the last row at the bottom");
        app.mouse(UP, 0, 23);
        app.mouse(DRAG, track.x, track.y);
        assert_eq!((l.top)(app), end, "released: drags do nothing");
        let term = draw(app);
        assert_eq!(
            drawn_thumb(app, &term, t, NORMAL),
            Some((h - len, len)),
            "at the track's end"
        );

        // A press on the track above it: the thumb centres there (and is held until release).
        app.mouse(DOWN, track.x, track.y + 1);
        app.mouse(UP, track.x, track.y + 1);
        let at = (l.top)(app);
        assert!(at < mid, "{at} {mid}");
        let term = draw(app);
        assert_eq!(drawn_thumb(app, &term, t, NORMAL), expected(rows, h, at));
        assert_eq!(at, 0, "1 - len / 2 is above the track: the top");

        // The wheel over the bar scrolls the list as the wheel over it, to the same end.
        app.mouse(Mouse::ScrollDown, track.x, track.y + 2);
        assert_eq!((l.top)(app), 3.min(end));
        for _ in 0..rows {
            app.mouse(Mouse::ScrollDown, track.x, track.y + 2);
        }
        assert_eq!((l.top)(app), end);
        app.mouse(Mouse::ScrollUp, track.x, track.y + 2);
        assert_eq!((l.top)(app), end - 3);

        assert_eq!(app.ui.focus, focus, "the focus stays");
        assert_eq!((l.selection)(app), selection, "the list's selection stays");
    }

    fn explorer_list() -> List {
        List {
            target: ScrollTarget::Side(SidePanel::Explorer),
            rows: |a| a.explorer.row_count(),
            top: |a| a.explorer.scroll,
            selection: |a| format!("{:?}", a.explorer.selected),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_explorer_tree_has_a_bar_that_scrolls_it_without_selecting() {
        let (_dir, root, state) = dirs();
        files(&root, 60, "x\n");
        let mut app = open_app(&root, &state).await;
        assert!(app.settle(|a| a.explorer.row_count() == 60).await);
        app.explorer.selected = Some(root.join("f02.txt"));
        // The sections under the tree would leave it three rows: collapse them.
        app.file_history_view.toggle_collapsed();
        app.git_history.toggle_collapsed();
        let _ = draw(&mut app);
        let side = app.hits.regions.side.unwrap();
        let track = bar(&app, explorer_list().target).track;
        // The rows' last column (left of the side bar's border), from the first row down.
        assert_eq!(track.x, side.x + side.width - 2);
        assert_eq!(
            (track.y, track.height),
            (app.hits.explorer_rows.y, app.hits.explorer_rows.height)
        );
        assert_eq!(
            app.hits.explorer_rows.x + app.hits.explorer_rows.width,
            track.x,
            "rows left of it"
        );
        drag_the_bar(&mut app, &explorer_list());
        assert_eq!(app.ui.focus, Focus::Editor);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_explorer_that_fits_shows_no_thumb_and_its_bar_ignores_clicks() {
        let (_dir, root, state) = dirs();
        files(&root, 5, "x\n");
        let mut app = open_app(&root, &state).await;
        assert!(app.settle(|a| a.explorer.row_count() == 5).await);
        let term = draw(&mut app);
        let t = explorer_list().target;
        assert_eq!(drawn_thumb(&app, &term, t, NORMAL), None);
        let track = bar(&app, t).track;
        // A press on the bar beside a row: the selection (the open file) stays, no focus, no
        // scroll.
        assert_eq!(app.explorer.selected, Some(root.join("f00.txt")));
        let row_y = app.hits.explorer_rows.y + 1;
        app.mouse(DOWN, track.x, row_y);
        app.mouse(DRAG, track.x, row_y + 3);
        app.mouse(UP, track.x, row_y + 3);
        assert_eq!(app.explorer.selected, Some(root.join("f00.txt")));
        assert_eq!(app.ui.focus, Focus::Editor);
        assert_eq!(app.explorer.scroll, 0);
        // A click on the row itself, left of the bar, still selects it.
        app.mouse(DOWN, track.x - 1, row_y);
        app.mouse(UP, track.x - 1, row_y);
        assert_eq!(app.explorer.selected, Some(root.join("f01.txt")));
        assert_eq!(app.ui.focus, Focus::SidePanel);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_search_views_results_have_a_bar_below_the_query() {
        let (_dir, root, state) = dirs();
        files(&root, 10, &"a needle here\n".repeat(5));
        let mut app = open_app(&root, &state).await;
        app.test_execute(Command::FindInFiles);
        app.type_text("needle");
        app.search_tick(std::time::Instant::now() + crate::search_view::DEBOUNCE);
        assert!(
            app.settle(|a| a.search.as_ref().is_some_and(|r| r.done && r.files.len() == 10))
                .await
        );
        // The results take the keys, their first row selected.
        app.press(K::Down, M::NONE);
        assert!(app.search_view.list_focused);
        let list = List {
            target: ScrollTarget::Side(SidePanel::Search),
            rows: |a| grouped::row_count(&a.search.as_ref().unwrap().files),
            top: |a| a.search_view.scroll(a.search.as_ref().unwrap()),
            selection: |a| format!("{:?} {}", a.search_view.list.selected(), a.search_view.list_focused),
        };
        let term = draw(&mut app);
        let hit = app.hits.search.clone().unwrap();
        let track = bar(&app, list.target).track;
        assert_eq!(
            (track.y, track.height),
            (hit.list.y, hit.list.height),
            "beside the results only"
        );
        assert_eq!(hit.list.x + hit.list.width, track.x);
        // The bar in the column left of the side bar's border; the query row keeps the full
        // width: its toggles end where they did without a bar (one cell from the border).
        let side = app.hits.regions.side.unwrap();
        assert_eq!(track.x, side.x + side.width - 2);
        assert_eq!(hit.details.x + hit.details.width, side.x + side.width - 2);
        // The file rows' counts end left of the bar (one cell between).
        let buf = term.backend().buffer();
        let row = hit.rows.iter().position(|k| k.1 == 0).unwrap() as u16 + hit.list.y;
        assert_eq!(
            buf[(track.x - 3, row)].symbol(),
            "5",
            "the count right-aligned left of the bar"
        );
        drag_the_bar(&mut app, &list);
        assert_eq!(app.ui.focus, Focus::SidePanel);
    }

    /// A repository with `n` untracked files.
    async fn scm_app(n: usize) -> (tempfile::TempDir, App) {
        let (dir, root, state) = dirs();
        crate::git::test_repo::init(&root);
        files(&root, n, "x\n");
        let mut app = open_app(&root, &state).await;
        assert!(
            app.settle(|a| !a.git.running() && a.git.status.as_ref().is_some_and(|s| s.entries.len() == n))
                .await
        );
        app.test_execute(Command::FocusScm);
        (dir, app)
    }

    fn scm_list() -> List {
        List {
            target: ScrollTarget::Side(SidePanel::SourceControl),
            rows: |a| a.scm.rows(a.git.status.as_ref().unwrap()).len(),
            top: |a| a.scm.scroll(&a.scm.rows(a.git.status.as_ref().unwrap())),
            selection: |a| {
                let rows = a.scm.rows(a.git.status.as_ref().unwrap());
                format!("{:?}", a.scm.selected(&rows).map(|r| r.key()))
            },
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_source_control_list_has_a_bar_left_of_which_letters_and_buttons_go() {
        let (_dir, mut app) = scm_app(40).await;
        assert_eq!(app.ui.focus, Focus::SidePanel);
        let list = scm_list();
        assert!((list.selection)(&app).contains("f00.txt"), "the first file selected");
        // (Selected before the view's first frame, so scrolled below its header: back up.)
        let _ = draw(&mut app);
        let track = bar(&app, list.target).track;
        app.mouse(Mouse::ScrollUp, track.x - 5, track.y);
        let term = draw(&mut app);
        let hit = app.hits.scm.clone().unwrap();
        assert_eq!((track.y, track.height), (hit.list.y, hit.list.height));
        assert_eq!(hit.list.x + hit.list.width, track.x);
        // The selected file's letter and its stage button left of the bar.
        let buf = term.backend().buffer();
        let y = hit.list.y + 1;
        assert_eq!(buf[(track.x - 2, y)].symbol(), "U");
        let (button, ..) = hit.buttons.iter().find(|(r, ..)| r.y == y).unwrap();
        assert_eq!(button.x, track.x - 4);
        assert_eq!(buf[(track.x, y)].symbol(), " ", "nothing drawn on the bar");
        drag_the_bar(&mut app, &list);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_source_control_list_that_fits_shows_no_thumb() {
        let (_dir, mut app) = scm_app(3).await;
        let term = draw(&mut app);
        let t = scm_list().target;
        assert_eq!(drawn_thumb(&app, &term, t, NORMAL), None);
        let before = (scm_list().selection)(&app);
        let track = bar(&app, t).track;
        // The keys back in the editor; a press on the bar beside a file row: no selection
        // change, no diff opened, the focus stays.
        app.press(K::Esc, M::NONE);
        assert_eq!(app.ui.focus, Focus::Editor);
        app.mouse(DOWN, track.x, track.y + 2);
        app.mouse(UP, track.x, track.y + 2);
        assert_eq!((scm_list().selection)(&app), before);
        assert!(app.group().active_diff().is_none());
        assert_eq!(app.ui.focus, Focus::Editor);
    }

    /// `n` files with 5 problems each in the language server store (files not open: their
    /// LSP positions).
    fn plant_problems(app: &mut App, root: &Path, n: usize) {
        for i in 0..n {
            let path = root.join(format!("p{i:02}.cpp"));
            let diagnostics: Vec<_> = (0..5)
                .map(|l| {
                    json!({
                        "range": { "start": { "line": l, "character": 0 }, "end": { "line": l, "character": 1 } },
                        "severity": 1,
                        "message": format!("problem {l}"),
                    })
                })
                .collect();
            let params = json!({ "uri": crate::lsp::uri::from_path(&path).as_str(), "diagnostics": diagnostics });
            let published = crate::lsp::diagnostics::parse(params).unwrap();
            app.lsp
                .diagnostics
                .publish(ServerId::test(1), PosEncoding::Utf8, published);
        }
    }

    fn problems_list() -> List {
        List {
            target: ScrollTarget::Panel(PanelTab::Problems),
            rows: |a| grouped::row_count(&problems::files(&a.lsp.diagnostics, &a.buffers)),
            top: |a| a.problems.list.scroll(&problems::files(&a.lsp.diagnostics, &a.buffers)),
            selection: |a| format!("{:?}", a.problems.list.selected()),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_problems_list_has_a_bar_at_the_panels_right_edge() {
        let (_dir, root, state) = dirs();
        files(&root, 1, "x\n");
        let mut app = open_app(&root, &state).await;
        plant_problems(&mut app, &root, 6);
        app.test_execute(Command::ToggleProblems);
        assert_eq!(app.ui.focus, Focus::Panel);
        let list = problems_list();
        assert!(app.problems.list.selected().is_some(), "the first row selected");
        let term = draw(&mut app);
        let panel = app.hits.regions.panel.unwrap();
        let hit = app.hits.panel_list.clone().unwrap();
        let track = bar(&app, list.target).track;
        assert_eq!(track.x, panel.x + panel.width - 1, "the panel's last column");
        assert_eq!(
            (track.y, track.height),
            (hit.list.y, hit.list.height),
            "below the tab strip"
        );
        assert_eq!(hit.list.x + hit.list.width, track.x);
        // A file row's count left of the bar.
        let buf = term.backend().buffer();
        assert_eq!(buf[(track.x - 3, hit.list.y)].symbol(), "5");
        drag_the_bar(&mut app, &list);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_empty_problems_list_has_no_bar() {
        let (_dir, root, state) = dirs();
        files(&root, 1, "x\n");
        let mut app = open_app(&root, &state).await;
        app.test_execute(Command::ToggleProblems);
        let _ = draw(&mut app);
        assert!(app.hits.scrollbar(ScrollTarget::Panel(PanelTab::Problems)).is_none());
        // A list that fits: a bar without a thumb.
        plant_problems(&mut app, &root, 1);
        let term = draw(&mut app);
        assert_eq!(drawn_thumb(&app, &term, problems_list().target, NORMAL), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_locations_list_has_a_bar_too() {
        let (_dir, root, state) = dirs();
        files(&root, 1, "x\n");
        let mut app = open_app(&root, &state).await;
        let places = (0..4)
            .flat_map(|f| {
                let path = root.join(format!("l{f}.rs"));
                (0..6).map(move |line| {
                    let at = LspPos { line, character: 0 };
                    Location {
                        path: path.clone(),
                        start: at,
                        end: at,
                    }
                })
            })
            .collect();
        app.locations = Some(Locations::new("References to 'x'".into(), PosEncoding::Utf8, places, 1));
        app.ui.panel_visible = true;
        app.ui.panel_tab = PanelTab::Locations;
        // A row on screen selected (once drawn, so it doesn't scroll).
        let _ = draw(&mut app);
        let l = app.locations.as_mut().unwrap();
        l.list.select(&l.files, 2);
        let term = draw(&mut app);
        let panel = app.hits.regions.panel.unwrap();
        let hit = app.hits.panel_list.clone().unwrap();
        let track = bar(&app, ScrollTarget::Panel(PanelTab::Locations)).track;
        assert_eq!(track.x, panel.x + panel.width - 1, "the panel's last column");
        assert_eq!((track.y, track.height), (hit.list.y, hit.list.height));
        assert_eq!(hit.list.x + hit.list.width, track.x);
        // A file row's count left of the bar.
        assert_eq!(term.backend().buffer()[(track.x - 3, hit.list.y)].symbol(), "6");
        let list = List {
            target: ScrollTarget::Panel(PanelTab::Locations),
            rows: |a| grouped::row_count(&a.locations.as_ref().unwrap().files),
            top: |a| {
                let l = a.locations.as_ref().unwrap();
                l.list.scroll(&l.files)
            },
            selection: |a| format!("{:?}", a.locations.as_ref().unwrap().list.selected()),
        };
        drag_the_bar(&mut app, &list);
        assert_eq!(app.ui.focus, Focus::Editor);
        // Another tab shown: its bar is gone, and the Locations target scrolls nothing.
        app.ui.panel_tab = PanelTab::Problems;
        let _ = draw(&mut app);
        assert!(app.hits.scrollbar(list.target).is_none());
    }
    /// A drag whose list goes away (another side bar view, the panel hidden, another panel
    /// tab) scrolls nothing, even before a frame redraws the bars.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_drag_whose_list_goes_away_scrolls_nothing() {
        let (_dir, root, state) = dirs();
        files(&root, 60, "x\n");
        let mut app = open_app(&root, &state).await;
        assert!(app.settle(|a| a.explorer.row_count() == 60).await);
        let _ = draw(&mut app);
        let track = bar(&app, explorer_list().target).track;
        app.mouse(DOWN, track.x, track.y);
        // The Search view instead (nothing searched yet).
        app.test_execute(Command::FindInFiles);
        app.mouse(DRAG, track.x, track.y + 5);
        assert_eq!(app.explorer.scroll, 0, "the hidden explorer stays");
        app.mouse(UP, track.x, track.y + 5);

        plant_problems(&mut app, &root, 6);
        app.test_execute(Command::ToggleProblems);
        let _ = draw(&mut app);
        let list = problems_list();
        let track = bar(&app, list.target).track;
        app.mouse(DOWN, track.x, track.y);
        app.test_execute(Command::TogglePanel);
        assert!(!app.ui.panel_visible);
        app.mouse(DRAG, track.x, track.y + 3);
        assert_eq!((list.top)(&app), 0, "the hidden panel's list stays");
        app.mouse(UP, track.x, track.y + 3);

        // Another tab mid-drag (the Locations list shown instead).
        app.test_execute(Command::TogglePanel);
        let _ = draw(&mut app);
        app.mouse(DOWN, track.x, track.y);
        let at = LspPos { line: 0, character: 0 };
        let place = Location {
            path: root.join("f00.txt"),
            start: at,
            end: at,
        };
        app.locations = Some(Locations::new("x".into(), PosEncoding::Utf8, vec![place], 1));
        app.ui.panel_tab = PanelTab::Locations;
        app.mouse(DRAG, track.x, track.y + 3);
        assert_eq!((list.top)(&app), 0, "the Problems list, no longer shown, stays");
    }
}

mod inline_blame {
    use std::fs;
    use std::path::Path;

    use crossterm::event::{KeyCode as K, KeyModifiers as M};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::Color;

    use crate::app::App;
    use crate::blame::Want;
    use crate::command::Command;
    use crate::git::test_repo::{git, init};
    use crate::milestone10_tests::{dirs, open_file_app, settle_git};

    /// 2020-01-01T00:00:00Z and 2021-06-01T12:00:00Z.
    const ANN: (&str, u64) = ("2020-01-01T00:00:00Z", 1_577_836_800);
    const BOB: (&str, u64) = ("2021-06-01T12:00:00Z", 1_622_548_800);

    /// The width of the text area `draw` gives (the explorer and the scroll bar left out).
    pub(super) const WIDTH: usize = 60;

    /// Commits everything as `who` (`<who>@example.com`), authored at `date`.
    fn commit_as(root: &Path, who: &str, date: &str, message: &str) {
        git(root, &["add", "-A"]);
        let author = format!("{who} <{}@example.com>", who.to_lowercase());
        git(
            root,
            &["commit", "-q", "--author", &author, "--date", date, "-m", message],
        );
    }

    /// Line 0 by Ann; lines 1–6 by Bob: a short one, one long enough to cut the blame, one
    /// filling the width, one past it, one leaving `MIN_WIDTH` cells after the gap, one less.
    fn text() -> String {
        let gap = crate::blame::GAP;
        let min = crate::blame::MIN_WIDTH;
        format!(
            "alpha\nbeta\n{}\n{}\n{}\n{}\n{}\n",
            "c".repeat(WIDTH - 20),
            "d".repeat(WIDTH),
            "e".repeat(WIDTH + 5),
            "f".repeat(WIDTH - gap - min),
            "g".repeat(WIDTH - gap - min + 1)
        )
    }

    /// A repository with `a.txt` committed by Ann, then changed by Bob, and the app on it with the
    /// status read.
    pub(super) async fn blamed_project() -> (tempfile::TempDir, std::path::PathBuf, App) {
        let (dir, root, state) = dirs();
        init(&root);
        fs::write(root.join("a.txt"), "alpha\nold\n").unwrap();
        commit_as(&root, "Ann", ANN.0, "First commit\n\nWith a body");
        fs::write(root.join("a.txt"), text()).unwrap();
        commit_as(&root, "Bob", BOB.0, "Second change");
        let mut app = open_file_app(&root, &state, "a.txt");
        assert!(settle_git(&mut app, |_| true).await);
        (dir, root, app)
    }

    pub(super) async fn settle_blame(app: &mut App) -> bool {
        app.settle(|a| {
            let b = a.active_buffer().unwrap();
            !b.blame.running() && !b.blame.walking() && b.blame.want(b.revision()) == Want::Nothing
        })
        .await
    }

    pub(super) fn draw(app: &mut App) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(100, 20)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        assert_eq!(app.hits.groups[0].text.width as usize, WIDTH);
        term
    }

    /// Buffer line `line` as drawn across the text area (no scrolling), trailing blanks dropped.
    pub(super) fn row(app: &App, term: &Terminal<TestBackend>, line: u16) -> String {
        let text = app.hits.groups[0].text;
        let buf = term.backend().buffer();
        let s: String = (0..text.width)
            .map(|x| buf[(text.x + x, text.y + line)].symbol())
            .collect();
        s.trim_end().to_string()
    }

    /// The foreground of the cell at column `col` of buffer line `line`.
    fn fg(app: &App, term: &Terminal<TestBackend>, line: u16, col: u16) -> Color {
        let text = app.hits.groups[0].text;
        term.backend().buffer()[(text.x + col, text.y + line)].fg
    }

    fn blame_colour(app: &App) -> Color {
        app.theme.get("git.blame.editorDecorationForeground").fg.unwrap()
    }

    /// The 7-character hash of the commit whose subject is `summary`.
    pub(super) fn hash_of(root: &Path, summary: &str) -> String {
        let out = std::process::Command::new("git")
            .current_dir(root)
            .args(["log", "--all", "-1", "--format=%h", "--grep", summary])
            .output()
            .unwrap();
        let full = std::process::Command::new("git")
            .current_dir(root)
            .args(["rev-parse", String::from_utf8_lossy(&out.stdout).trim()])
            .output()
            .unwrap();
        String::from_utf8_lossy(&full.stdout).trim()[..7].to_string()
    }

    fn label(root: &Path, who: &str, secs: u64, summary: &str) -> String {
        let when = crate::history::ago(secs * 1000, crate::history::now_ms());
        format!("{} {who}, {when} • {summary}", hash_of(root, summary))
    }

    pub(super) fn go_to_line(app: &mut App, line: usize) {
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocStart,
            select: false,
        });
        for _ in 0..line {
            app.press(K::Down, M::NONE);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_cursor_lines_blame_follows_the_cursor_and_edits() {
        let (_d, root, mut app) = blamed_project().await;
        // Off by default: nothing drawn, nothing computed.
        app.pump();
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 0), "alpha");
        let b = &app.active_buffer().unwrap().blame;
        assert!(!b.running() && b.hunks().is_empty());

        app.test_execute(Command::ToggleBlame);
        assert!(settle_blame(&mut app).await);
        let term = draw(&mut app);
        let ann = label(&root, "Ann", ANN.1, "First commit");
        assert_eq!(row(&app, &term, 0), format!("alpha   {ann}"));
        assert_eq!(fg(&app, &term, 0, 8), app.theme.get("git.blame.hash").fg.unwrap());
        assert_eq!(fg(&app, &term, 0, 17), blame_colour(&app));
        assert_eq!(row(&app, &term, 1), "beta", "only the cursor line");

        // Another commit's line: drawn at once, nothing recomputed.
        go_to_line(&mut app, 1);
        app.pump();
        assert!(!app.active_buffer().unwrap().blame.running());
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 0), "alpha");
        assert_eq!(
            row(&app, &term, 1),
            format!("beta   {}", label(&root, "Bob", BOB.1, "Second change"))
        );

        // A selection over two lines hides it; within one line it stays.
        app.press(K::Up, M::SHIFT);
        let term = draw(&mut app);
        assert_eq!(
            (row(&app, &term, 0), row(&app, &term, 1)),
            ("alpha".into(), "beta".into())
        );
        app.press(K::Down, M::NONE);
        app.press(K::End, M::SHIFT);
        let term = draw(&mut app);
        assert!(row(&app, &term, 1).starts_with(&format!("beta   {} Bob, ", hash_of(&root, "Second change"))));

        // An unsaved edit: uncommitted once recomputed (after the delay); other lines keep theirs.
        // Until then the hunks follow the edit: Bob's still, no computation before the delay.
        app.press(K::End, M::NONE);
        app.type_text("!");
        app.pump();
        assert!(!app.active_buffer().unwrap().blame.running());
        assert!(app.blame.deadline().is_some());
        let term = draw(&mut app);
        assert!(row(&app, &term, 1).starts_with(&format!("beta!   {} Bob, ", hash_of(&root, "Second change"))));
        assert!(settle_blame(&mut app).await);
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 1), "beta!   Uncommitted changes");
        go_to_line(&mut app, 0);
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 0), format!("alpha   {ann}"));

        // Undone: Bob's again.
        app.test_execute(Command::Undo);
        assert!(settle_blame(&mut app).await);
        go_to_line(&mut app, 1);
        let term = draw(&mut app);
        assert!(row(&app, &term, 1).starts_with(&format!("beta   {} Bob, ", hash_of(&root, "Second change"))));

        // Turned off: nothing.
        app.test_execute(Command::ToggleBlame);
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 1), "beta");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn long_lines_cut_the_blame_at_the_edge_and_full_ones_draw_none() {
        let (_d, root, mut app) = blamed_project().await;
        app.test_execute(Command::ToggleBlame);
        assert!(settle_blame(&mut app).await);
        let bob = label(&root, "Bob", BOB.1, "Second change");

        // 17 cells after the line's end: cut with "…" in the text area's last cell, never on
        // the scroll bar.
        go_to_line(&mut app, 2);
        let term = draw(&mut app);
        let line = "c".repeat(WIDTH - 20);
        let room = 20 - crate::blame::GAP;
        let cut: String = bob.chars().take(room - 1).collect();
        assert_eq!(row(&app, &term, 2), format!("{line}   {cut}…"));
        assert_eq!(fg(&app, &term, 2, WIDTH as u16 - 1), blame_colour(&app));

        // Filling the width, or past it: no blame, the text unchanged.
        for (l, c) in [(3, 'd'), (4, 'e')] {
            go_to_line(&mut app, l);
            let term = draw(&mut app);
            assert_eq!(row(&app, &term, l as u16), c.to_string().repeat(WIDTH));
        }

        // `MIN_WIDTH` cells left after the gap: cut to them; one fewer: none.
        let min = crate::blame::MIN_WIDTH;
        go_to_line(&mut app, 5);
        let term = draw(&mut app);
        let line = "f".repeat(WIDTH - crate::blame::GAP - min);
        let cut: String = bob.chars().take(min - 1).collect();
        assert_eq!(row(&app, &term, 5), format!("{line}   {cut}…"));
        go_to_line(&mut app, 6);
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 6), "g".repeat(WIDTH - crate::blame::GAP - min + 1));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_new_commit_updates_it() {
        let (_d, root, mut app) = blamed_project().await;
        // From the palette.
        app.test_execute(Command::ShowCommands);
        app.type_text("Git: Toggle Inline Blame");
        let p = app.palette.as_ref().unwrap();
        assert_eq!(p.rows[p.selected].label, "Git: Toggle Inline Blame");
        app.press(K::Enter, M::NONE);
        assert!(app.blame.on);
        assert!(settle_blame(&mut app).await);
        go_to_line(&mut app, 1);
        app.press(K::End, M::NONE);
        app.type_text("!");
        app.test_execute(Command::Save);
        assert!(app.settle(|a| !a.active_buffer().unwrap().is_dirty()).await);
        assert!(settle_blame(&mut app).await);
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 1), "beta!   Uncommitted changes");

        // Staged, not committed: still uncommitted.
        git(&root, &["add", "a.txt"]);
        assert!(settle_git(&mut app, |s| s.entries.iter().any(|e| e.staged.is_some())).await);
        assert!(settle_blame(&mut app).await);
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 1), "beta!   Uncommitted changes");

        commit_as(&root, "Cy", "2022-01-01T00:00:00Z", "Third");
        assert!(settle_git(&mut app, |s| s.entries.is_empty()).await);
        assert!(settle_blame(&mut app).await);
        let term = draw(&mut app);
        assert_eq!(
            row(&app, &term, 1),
            format!("beta!   {}", label(&root, "Cy", 1_640_995_200, "Third"))
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn untracked_files_and_files_outside_a_repository_have_none() {
        // Untracked.
        let (_d, root, state) = dirs();
        init(&root);
        fs::write(root.join("a.txt"), "alpha\n").unwrap();
        commit_as(&root, "Ann", ANN.0, "First");
        fs::write(root.join("new.txt"), "fresh\n").unwrap();
        let mut app = open_file_app(&root, &state, "new.txt");
        assert!(settle_git(&mut app, |s| !s.entries.is_empty()).await);
        app.test_execute(Command::ToggleBlame);
        assert!(settle_blame(&mut app).await);
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 0), "fresh");
        assert!(app.active_buffer().unwrap().blame.hunks().is_empty());

        // No repository.
        let (_d, root, state) = dirs();
        fs::write(root.join("a.txt"), "alpha\n").unwrap();
        let mut app = open_file_app(&root, &state, "a.txt");
        app.test_execute(Command::ToggleBlame);
        assert!(app.settle(|a| !a.git.running()).await);
        assert!(settle_blame(&mut app).await);
        let term = draw(&mut app);
        assert_eq!(row(&app, &term, 0), "alpha");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn only_shown_buffers_are_blamed_and_turning_it_off_forgets() {
        let (_d, root, mut app) = blamed_project().await;
        fs::write(root.join("b.txt"), "bee\n").unwrap();
        commit_as(&root, "Cy", "2022-01-01T00:00:00Z", "Third");
        assert!(settle_git(&mut app, |s| s.entries.is_empty()).await);
        let a = app.active_buffer().unwrap().path.clone();
        app.test_open(crate::buffer::Buffer::open(&root.join("b.txt")).unwrap());
        app.test_execute(Command::ToggleBlame);
        assert!(settle_blame(&mut app).await);
        let term = draw(&mut app);
        assert_eq!(
            row(&app, &term, 0),
            format!("bee   {}", label(&root, "Cy", 1_640_995_200, "Third"))
        );
        // a.txt, in a background tab: not blamed until shown.
        let buf = app.buffers.iter().map(|(_, b)| b).find(|b| b.path == a).unwrap();
        assert!(buf.blame.hunks().is_empty() && buf.blame.want(buf.revision()) == Want::Now);
        app.test_execute(Command::NextTab);
        assert_eq!(app.active_buffer().unwrap().path, a);
        assert!(settle_blame(&mut app).await);
        go_to_line(&mut app, 1);
        let term = draw(&mut app);
        assert_eq!(
            row(&app, &term, 1),
            format!("beta   {}", label(&root, "Bob", BOB.1, "Second change"))
        );

        // Back on b.txt: turned off, HEAD's commit rewritten (b.txt's text unchanged), turned on:
        // blamed afresh at once, not the blame from before.
        app.test_execute(Command::NextTab);
        assert_ne!(app.active_buffer().unwrap().path, a);
        app.test_execute(Command::ToggleBlame);
        git(
            &root,
            &[
                "commit",
                "-q",
                "--amend",
                "--author",
                "Eve <eve@example.com>",
                "-m",
                "Amended",
            ],
        );
        assert!(settle_git(&mut app, |_| true).await);
        app.test_execute(Command::ToggleBlame);
        assert!(app.active_buffer().unwrap().blame.running(), "computed at once");
        assert!(settle_blame(&mut app).await);
        let term = draw(&mut app);
        let row0 = row(&app, &term, 0);
        assert!(
            row0.starts_with("bee   ")
                && row0[6..]
                    .split_once(" ")
                    .is_some_and(|(h, r)| h.len() == 7 && r.starts_with("Eve, "))
                && row0.ends_with(" • Amended"),
            "{row0}"
        );
    }
}

mod folder_filter {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    use crossterm::event::{Event, KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind as Mouse};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::{App, Focus};
    use crate::buffer::Buffer;
    use crate::command::{Command, ExplorerCommand};
    use crate::layout::SidePanel;
    use crate::search::Options;
    use crate::search_view::{DEBOUNCE, Input};
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};
    use crate::workspace_search::reference;

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
    }

    /// A temp dir with `proj/` (the workspace: needles in several folders, `docs/` excluded by
    /// `.workspace`) and `state/` (the trust store).
    fn project() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&state).unwrap();
        for (rel, text) in [
            ("README.md", "a needle in the readme\n"),
            ("src/main.rs", "fn main() { needle(); }\n"),
            ("src/app/mod.rs", "// needle\nneedle needle\n"),
            ("src/app/notes.md", "needle notes\n"),
            ("src/gen/out.rs", "needle gen\n"),
            ("lib/src/x.rs", "a needle\n"),
            ("tests/t.rs", "needle test\n"),
            ("docs/d.md", "needle docs\n"),
            (".workspace", "[files]\nexclude = [\"docs/\"]\n"),
        ] {
            write(&root, rel, text);
        }
        (dir, root, state)
    }

    /// The app on `root` with `README.md` open (the editor focused), the explorer listed.
    async fn open_app(root: &Path, state: &Path) -> App {
        let ws = Workspace::load(root.to_path_buf());
        let trust = TrustStore::load(state.join("trust.toml"));
        let buffer = Buffer::open(&root.join("README.md")).unwrap();
        let initial = crate::app::InitialFile { buffer, goto: None };
        let mut app = App::new(ws, trust, Some(initial), true);
        app.enable_file_watching();
        app.test_start();
        app.test_plain_whitespace();
        assert!(app.settle(|a| a.explorer.row_count() > 0).await);
        app
    }

    fn draw(app: &mut App) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    /// The drawn text of row `y` between columns `x` and `x + width`.
    fn text_at(term: &Terminal<TestBackend>, x: u16, y: u16, width: u16) -> String {
        let buf = term.backend().buffer();
        (x..x + width).map(|x| buf[(x, y)].symbol()).collect()
    }

    /// The reference search (every file, then this test's own idea of the filter: `keep` on the
    /// relative path; `docs/` is `.workspace`'s exclude) as `path:line:start-end`.
    fn expected(root: &Path, keep: impl Fn(&str) -> bool) -> Vec<String> {
        reference::reference(root, "needle", Options::default())
            .into_iter()
            .filter(|h| {
                let path = h.split(':').next().unwrap();
                !path.starts_with("docs/") && keep(path)
            })
            .collect()
    }

    /// Gives `input` the keys with Tab (showing the details first when it's one of theirs) and
    /// replaces its text by typing.
    fn set_field(app: &mut App, input: Input, text: &str) {
        if input != Input::Query && !app.search_view.details {
            app.test_execute(Command::Search(crate::command::SearchCommand::ToggleDetails));
        }
        for _ in 0..4 {
            if !app.search_view.list_focused && app.search_view.input == input {
                break;
            }
            app.press(K::Tab, M::NONE);
        }
        assert!(!app.search_view.list_focused && app.search_view.input == input);
        app.press(K::End, M::NONE);
        for _ in 0..app.search_view.input_mut().text.chars().count() {
            app.press(K::Backspace, M::NONE);
        }
        app.type_text(text);
    }

    /// Runs a palette command by its title.
    fn run_command(app: &mut App, title: &str) {
        app.test_execute(Command::ShowCommands);
        app.type_text(title);
        let p = app.palette.as_ref().unwrap();
        assert_eq!(p.rows[p.selected].label, title);
        app.press(K::Enter, M::NONE);
    }

    /// Waits for the debounced search of the view's current fields to finish.
    async fn finish(app: &mut App) -> Vec<String> {
        app.search_tick(Instant::now() + DEBOUNCE);
        let want = app.search_view.query();
        assert!(
            app.settle(|a| a.search.as_ref().is_some_and(|r| r.done && r.query == want))
                .await,
            "the search of {want:?}"
        );
        reference::hits(app.search.as_ref().unwrap())
    }

    /// Searches for "needle" through the Search view's inputs, typed.
    async fn search(app: &mut App, include: &str, exclude: &str) -> Vec<String> {
        app.test_execute(Command::FindInFiles);
        set_field(app, Input::Query, "needle");
        set_field(app, Input::Include, include);
        set_field(app, Input::Exclude, exclude);
        finish(app).await
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn include_and_exclude_narrow_the_search_like_the_reference() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state).await;
        type Keep = fn(&str) -> bool;
        let cases: [(&str, &str, Keep); 10] = [
            ("", "", |_| true),
            // A bare folder name: that folder anywhere, everything under it.
            ("src", "", |p| p.starts_with("src/") || p.contains("/src/")),
            // A path: relative to the root.
            ("./src", "", |p| p.starts_with("src/")),
            ("src/app", "", |p| p.starts_with("src/app/")),
            ("src/**/*.rs", "", |p| p.starts_with("src/") && p.ends_with(".rs")),
            // `*.md` at any depth; a list.
            ("*.md", "", |p| p.ends_with(".md")),
            ("tests, README.md", "", |p| p.starts_with("tests/") || p == "README.md"),
            ("", "*.rs", |p| !p.ends_with(".rs")),
            ("", "gen, tests/", |p| {
                !p.starts_with("src/gen/") && !p.starts_with("tests/")
            }),
            // On top of `.workspace`'s excludes: `docs` stays out even when included.
            ("docs", "", |_| false),
        ];
        for (include, exclude, keep) in cases {
            let got = search(&mut app, include, exclude).await;
            let want = expected(&root, keep);
            assert_eq!(got, want, "include {include:?}, exclude {exclude:?}");
            if include.is_empty() && exclude.is_empty() {
                assert_eq!(want.len(), 9, "every needle outside docs/");
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn exclude_beats_include() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state).await;
        assert!(search(&mut app, "src", "src").await.is_empty());
        let draw_term = draw(&mut app);
        let side = app.hits.regions.side.unwrap();
        let text: String = (side.y..side.y + side.height)
            .map(|y| text_at(&draw_term, side.x, y, side.width))
            .collect();
        assert!(text.contains("No results found"), "{text}");
        let got = search(&mut app, "*.rs", "app").await;
        assert_eq!(got, expected(&root, |p| p.ends_with(".rs") && !p.contains("app/")));
        assert!(!got.is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn negation_takes_matches_back_within_a_field() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state).await;
        // Include: `!` takes paths out of the field's others.
        let got = search(&mut app, "./src, !gen, !*.md", "").await;
        let want = expected(&root, |p| {
            p.starts_with("src/") && !p.starts_with("src/gen/") && !p.ends_with(".md")
        });
        assert_eq!(got, want);
        assert_eq!(want.len(), 4);
        // Exclude: `!` takes paths back.
        let got = search(&mut app, "", "src, !src/app").await;
        assert_eq!(
            got,
            expected(&root, |p| !(p.starts_with("src/") || p.contains("/src/"))
                || p.starts_with("src/app/"))
        );
        // Only negations in include: everything else.
        let got = search(&mut app, "!src", "").await;
        assert_eq!(
            got,
            expected(&root, |p| !(p.starts_with("src/") || p.contains("/src/")))
        );
    }

    /// Dirty buffers are searched from their text and filtered by the same rules, also ones
    /// whose file is gone from disk.
    #[tokio::test(flavor = "multi_thread")]
    async fn dirty_buffers_are_filtered_the_same_way() {
        let (_dir, root, state) = project();
        write(&root, "src/new.rs", "\n");
        write(&root, "lib/new.rs", "\n");
        let mut app = open_app(&root, &state).await;
        for rel in ["src/main.rs", "src/new.rs", "lib/new.rs"] {
            app.test_open(Buffer::open(&root.join(rel)).unwrap());
            app.type_text("needle ");
        }
        fs::remove_file(root.join("src/new.rs")).unwrap();
        fs::remove_file(root.join("lib/new.rs")).unwrap();
        assert!(
            app.settle(|a| a.buffers.iter().filter(|(_, b)| b.deleted).count() == 2)
                .await
        );
        assert_eq!(app.buffers.iter().filter(|(_, b)| b.is_dirty()).count(), 3);

        let dirty = |p: &str| match p {
            "src/main.rs" => vec!["src/main.rs:1:0-6".to_string(), "src/main.rs:1:19-25".into()],
            "src/new.rs" => vec!["src/new.rs:1:0-6".into()],
            "lib/new.rs" => vec!["lib/new.rs:1:0-6".into()],
            _ => unreachable!(),
        };
        // The reference reads the disk: swap in the buffers' matches (main.rs's moved over).
        let with_dirty = |keep: fn(&str) -> bool| {
            let mut want: Vec<String> = expected(&root, keep)
                .into_iter()
                .filter(|h| !h.starts_with("src/main.rs:"))
                .collect();
            for p in ["src/main.rs", "src/new.rs", "lib/new.rs"] {
                if keep(p) {
                    want.extend(dirty(p));
                }
            }
            want.sort_by(|a, b| a.split(':').next().cmp(&b.split(':').next()).then(a.cmp(b)));
            want
        };
        let mut got = search(&mut app, "./src", "").await;
        got.sort_by(|a, b| a.split(':').next().cmp(&b.split(':').next()).then(a.cmp(b)));
        assert_eq!(got, with_dirty(|p| p.starts_with("src/")));
        assert!(got.iter().any(|h| h.starts_with("src/new.rs:")));
        assert!(!got.iter().any(|h| h.starts_with("lib/")));

        // An include prunes no folder: the walk reaches the dirty `src/main.rs`, which the
        // filter must still refuse.
        let mut got = search(&mut app, "lib", "").await;
        got.sort_by(|a, b| a.split(':').next().cmp(&b.split(':').next()).then(a.cmp(b)));
        assert_eq!(got, with_dirty(|p| p.starts_with("lib/")));
        assert!(got.iter().any(|h| h.starts_with("lib/new.rs:")));

        let mut got = search(&mut app, "", "src").await;
        got.sort_by(|a, b| a.split(':').next().cmp(&b.split(':').next()).then(a.cmp(b)));
        assert_eq!(got, with_dirty(|p| !(p.starts_with("src/") || p.contains("/src/"))));
        assert!(got.iter().any(|h| h.starts_with("lib/new.rs:")));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_invalid_glob_shows_an_error_and_runs_nothing() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state).await;
        assert!(!search(&mut app, "", "").await.is_empty());
        set_field(&mut app, Input::Include, "src, {a");
        app.search_tick(Instant::now() + DEBOUNCE);
        let error = app
            .search_view
            .error
            .as_ref()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(error.starts_with("files to include: {a: "), "{error}");
        assert!(app.search.is_none(), "nothing runs");
        let term = draw(&mut app);
        let hit = app.hits.search.clone().unwrap();
        let y = hit.inputs[2].y + 1;
        let side = app.hits.regions.side.unwrap();
        assert!(text_at(&term, side.x, y, side.width).contains("files to include: {a"));

        set_field(&mut app, Input::Exclude, "[z-a]");
        app.search_tick(Instant::now() + DEBOUNCE);
        assert!(app.search_view.error.is_some());
        set_field(&mut app, Input::Include, "src");
        set_field(&mut app, Input::Exclude, "");
        let got = finish(&mut app).await;
        assert!(app.search_view.error.is_none());
        assert_eq!(got, expected(&root, |p| p.starts_with("src/") || p.contains("/src/")));
    }

    /// Hidden, the include / exclude fields still apply (as VS Code); the `…` button stays lit
    /// while they do, and a click on it shows them again.
    #[tokio::test(flavor = "multi_thread")]
    async fn hidden_fields_still_apply() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state).await;
        search(&mut app, "tests", "").await;
        let term = draw(&mut app);
        let hit = app.hits.search.clone().unwrap();
        let off = app.theme.get("sideBar").patch(app.theme.get("find.option"));
        let lit = app.theme.get("sideBar").patch(app.theme.get("find.option.active"));
        let style = |term: &Terminal<TestBackend>, r: ratatui::layout::Rect| term.backend().buffer()[(r.x, r.y)].fg;
        let (off, lit) = (off.fg.unwrap(), lit.fg.unwrap());
        assert_eq!(style(&term, hit.details), lit, "shown");

        app.test_execute(Command::Search(crate::command::SearchCommand::ToggleDetails));
        assert!(!app.search_view.details);
        assert_eq!(app.search_view.input, Input::Query, "the query gets the keys back");
        set_field(&mut app, Input::Query, "NEEDLE");
        let got = finish(&mut app).await;
        assert_eq!(got, expected(&root, |p| p.starts_with("tests/")));
        let term = draw(&mut app);
        let hit = app.hits.search.clone().unwrap();
        assert_eq!(hit.inputs[1], ratatui::layout::Rect::default(), "not drawn");
        assert_eq!(hit.list.y, hit.inputs[0].y + 3, "the summary, a blank row, the list");
        assert_eq!(style(&term, hit.details), lit, "lit: a hidden filter applies");

        app.mouse(Mouse::Down(MouseButton::Left), hit.details.x, hit.details.y);
        assert!(app.search_view.details);
        assert_eq!(app.search_view.input, Input::Include);
        app.press(K::End, M::NONE);
        for _ in 0..5 {
            app.press(K::Backspace, M::NONE);
        }
        assert!(app.search_view.include.text.is_empty());
        app.test_execute(Command::Search(crate::command::SearchCommand::ToggleDetails));
        let term = draw(&mut app);
        let hit = app.hits.search.clone().unwrap();
        assert_ne!(off, lit);
        assert_eq!(style(&term, hit.details), off, "hidden and empty");
        let got = finish(&mut app).await;
        assert_eq!(got, expected(&root, |_| true));
    }

    /// The inputs are drawn under the query, take the keys by Tab / Shift+Tab, a click or the
    /// list's typing, and get pastes; their edits wait for the debounce; the results list and its
    /// scroll bar start below them.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_details_inputs_take_keys_clicks_and_pastes() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state).await;
        app.test_execute(Command::FindInFiles);
        app.type_text("needle");
        finish(&mut app).await;
        app.test_execute(Command::Search(crate::command::SearchCommand::ToggleDetails));
        let mut term = draw(&mut app);
        let hit = app.hits.search.clone().unwrap();
        let [q, inc, exc] = hit.inputs;
        assert_eq!((inc.y, exc.y), (q.y + 1, q.y + 2));
        assert_eq!(text_at(&term, inc.x, inc.y, 16), "files to include");
        assert_eq!(text_at(&term, exc.x, exc.y, 16), "files to exclude");
        assert_eq!(text_at(&term, hit.details.x, hit.details.y, 1), "…");
        assert!(hit.list.y > exc.y);
        let track = app
            .hits
            .scrollbar(crate::layout::ScrollTarget::Side(SidePanel::Search))
            .unwrap()
            .track;
        assert_eq!(
            (track.y, track.height),
            (hit.list.y, hit.list.height),
            "beside the list only"
        );
        assert_eq!(
            term.get_cursor_position().unwrap(),
            ratatui::layout::Position { x: inc.x, y: inc.y },
            "the cursor in the include input"
        );

        // A paste goes to the focused input and waits for the debounce.
        let generation = app.search.as_ref().unwrap().generation;
        app.handle_test_event(Event::Paste("tests\n".into()));
        assert_eq!(app.search_view.include.text, "tests");
        assert_eq!(app.search_view.query.text, "needle");
        assert!(app.search_view.deadline().is_some());
        assert_eq!(app.search.as_ref().unwrap().generation, generation);
        assert_eq!(finish(&mut app).await, expected(&root, |p| p.starts_with("tests/")));

        // Tab: exclude, the list, the query; Shift+Tab back.
        app.press(K::Tab, M::NONE);
        assert_eq!(app.search_view.input, Input::Exclude);
        app.press(K::Tab, M::NONE);
        assert!(app.search_view.list_focused);
        app.press(K::Tab, M::NONE);
        assert_eq!(
            (app.search_view.list_focused, app.search_view.input),
            (false, Input::Query)
        );
        app.press(K::Tab, M::SHIFT);
        assert!(app.search_view.list_focused);
        // Typing in the list goes to the input that last had the keys.
        app.press(K::Tab, M::SHIFT);
        assert_eq!(app.search_view.input, Input::Exclude);
        app.press(K::Down, M::NONE);
        assert!(app.search_view.list_focused, "Down: the list");
        app.type_text("x");
        assert_eq!(app.search_view.exclude.text, "x");
        // A click on an input gives it the keys, the cursor where clicked.
        draw(&mut app);
        app.mouse(Mouse::Down(MouseButton::Left), q.x + 6, q.y);
        assert_eq!((app.ui.focus, app.search_view.input), (Focus::SidePanel, Input::Query));
        assert_eq!(app.search_view.query.cursor, 6);
        app.handle_test_event(Event::Paste("!".into()));
        assert_eq!(app.search_view.query.text, "needle!");
    }

    /// "Find in Folder…": a right-click on an explorer folder (a file's still shows its history)
    /// or the command on the selected folder: the Search view, its details shown, the folder as
    /// the files to include, the query focused, searched now.
    #[tokio::test(flavor = "multi_thread")]
    async fn find_in_folder_from_the_explorer() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state).await;
        app.test_execute(Command::FindInFiles);
        app.type_text("needle");
        finish(&mut app).await;
        assert!(!app.search_view.details);

        let explorer = |app: &mut App| {
            app.test_execute(Command::FocusExplorer);
            draw(app);
        };
        let row_of = |app: &App, rel: &str| -> u16 {
            let i = app
                .explorer
                .rows()
                .iter()
                .position(|r| r.entry.path == root.join(rel))
                .unwrap();
            app.hits.explorer_rows.y + (i - app.explorer.scroll) as u16
        };
        // A file's row: its menu has its history, not Find in Folder; the Search view untouched.
        explorer(&mut app);
        let y = row_of(&app, "README.md");
        app.mouse(Mouse::Down(MouseButton::Right), app.hits.explorer_rows.x + 2, y);
        let menu = app.context_menu.as_ref().expect("the row's menu");
        assert!(
            !menu
                .items
                .iter()
                .any(|i| i.runnable() == Some(Command::Explorer(ExplorerCommand::FindInFolder)))
        );
        app.test_pick_menu(Command::Explorer(ExplorerCommand::ShowHistory));
        assert_eq!(app.ui.side_panel, SidePanel::Explorer);
        assert!(app.search_view.include.text.is_empty());

        let y = row_of(&app, "src");
        app.mouse(Mouse::Down(MouseButton::Right), app.hits.explorer_rows.x + 2, y);
        app.test_pick_menu(Command::Explorer(ExplorerCommand::FindInFolder));
        assert_eq!((app.ui.focus, app.ui.side_panel), (Focus::SidePanel, SidePanel::Search));
        assert_eq!(app.search_view.include.text, "./src");
        assert!(app.search_view.details && !app.search_view.list_focused);
        assert_eq!(app.search_view.input, Input::Query);
        assert!(app.search_view.query.selection().is_some(), "typing replaces the query");
        assert!(app.search_view.deadline().is_none(), "searched at once");
        let want = app.search_view.query();
        assert!(
            app.settle(|a| a.search.as_ref().is_some_and(|r| r.done && r.query == want))
                .await
        );
        let got = reference::hits(app.search.as_ref().unwrap());
        assert_eq!(got, expected(&root, |p| p.starts_with("src/")));

        // The command, on a folder deeper down (expanded first) and on a file.
        explorer(&mut app);
        let y = row_of(&app, "lib");
        app.mouse(Mouse::Down(MouseButton::Left), app.hits.explorer_rows.x + 2, y);
        assert!(
            app.settle(|a| a.explorer.rows().iter().any(|r| r.entry.path.ends_with("lib/src")))
                .await
        );
        app.explorer.selected = Some(root.join("lib/src"));
        run_command(&mut app, "Explorer: Find in Folder…");
        assert_eq!(app.search_view.include.text, "./lib/src");
        let want = app.search_view.query();
        assert!(
            app.settle(|a| a.search.as_ref().is_some_and(|r| r.done && r.query == want))
                .await
        );
        let got = reference::hits(app.search.as_ref().unwrap());
        assert_eq!(got, expected(&root, |p| p.starts_with("lib/src/")));

        explorer(&mut app);
        app.explorer.selected = Some(root.join("README.md"));
        run_command(&mut app, "Explorer: Find in Folder…");
        assert_eq!(app.search_view.include.text, "./lib/src", "a file: unchanged");
        assert!(app.message.as_ref().is_some_and(|m| m.text.contains("is a file")));
    }
}

mod rust_language_server {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use crossterm::event::{KeyCode as K, KeyModifiers as M};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use serde_json::{Value, json};

    use crate::app::{App, Prompt};
    use crate::buffer::Buffer;
    use crate::buffer::pos::{self, ByteIdx, PosEncoding};
    use crate::command::Command;
    use crate::diagnostics::Severity;
    use crate::lsp::fake::{FakeLauncher, FakeOptions};
    use crate::lsp::rpc::CONTENT_MODIFIED;
    use crate::lsp::{Launcher, ProcessLauncher, State};
    use crate::milestone9_tests::{children_settled, real_server_lock, settle_for};
    use crate::selection::{Selection, Selections};
    use crate::syntax::Language;
    use crate::workspace::trust::{Trust, TrustStore};
    use crate::workspace::{self, Workspace};

    /// A workspace `<dir>/proj` with `files` (folders made as needed), its trust store in
    /// `<dir>/state`.
    fn project(dir: &Path, files: &[(&str, &str)]) -> PathBuf {
        let root = workspace::normalize(dir).join("proj");
        for (name, text) in files {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        root
    }

    /// The app on `root` with servers started by `launcher`, no file open yet.
    fn open_app(root: &Path, launcher: Arc<dyn Launcher>) -> App {
        let trust = TrustStore::load(root.parent().unwrap().join("state/trust.toml"));
        let mut app = App::new(Workspace::load(root.to_path_buf()), trust, None, true);
        app.lsp.set_launcher(launcher);
        app.test_start();
        app.test_plain_whitespace();
        app
    }

    fn open(app: &mut App, path: &Path) {
        app.test_open(Buffer::open(path).unwrap());
    }

    fn encoding(app: &App) -> Option<PosEncoding> {
        app.lsp.server_for(Language::Rust).and_then(|s| s.encoding())
    }

    fn message(app: &App) -> Option<String> {
        app.message.as_ref().map(|m| m.text.clone())
    }

    fn text(app: &App) -> String {
        app.active_buffer().unwrap().rope.to_string()
    }

    fn put_cursor(app: &mut App, at: usize) {
        let (_, view) = app.active_mut().unwrap();
        view.selections = Selections::single(Selection::cursor(ByteIdx(at)));
    }

    fn cursor_line(app: &App) -> usize {
        let buf = app.active_buffer().unwrap();
        let at = app.group().active_tab().unwrap().view.selections.primary().head;
        pos::line_of(&buf.rope, at)
    }

    fn active_path(app: &App) -> Option<PathBuf> {
        app.active_buffer().map(|b| b.path.clone())
    }

    fn format_document(app: &mut App) {
        app.test_execute(Command::FormatDocument);
    }

    fn show_hover(app: &mut App) {
        app.test_execute(Command::ShowHover);
    }

    fn terminal() -> Terminal<TestBackend> {
        Terminal::new(TestBackend::new(120, 16)).unwrap()
    }

    fn draw(term: &mut Terminal<TestBackend>, app: &mut App) {
        term.draw(|f| crate::ui::render(f, app)).unwrap();
    }

    fn status(term: &Terminal<TestBackend>) -> String {
        let buf = term.backend().buffer();
        let y = buf.area.height - 1;
        (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
    }

    const MAIN: &str = "fn helper() -> i32 {\n    1\n}\n\nfn main() {\n    let _ = helper();\n}\n";

    /// A crate with `src/main.rs` open and its fake server (UTF-8) running.
    async fn fake_project(dir: &Path, workspace: Option<&str>) -> (App, Arc<FakeLauncher>, PathBuf) {
        let mut files = vec![("Cargo.toml", "[package]\nname = \"tiny\"\n"), ("src/main.rs", MAIN)];
        if let Some(ws) = workspace {
            files.push((".workspace", ws));
        }
        let root = project(dir, &files);
        let fake = FakeLauncher::new(FakeOptions {
            utf8: true,
            ..Default::default()
        });
        let mut app = open_app(&root, fake.clone());
        open(&mut app, &root.join("src/main.rs"));
        (app, fake, root)
    }

    /// A Rust file starts the built-in `rust-analyzer` (no arguments, no
    /// `initializationOptions`) with the workspace root as its root; the document goes out as
    /// `rust`. Starting is quiet.
    #[tokio::test(flavor = "multi_thread")]
    async fn rust_files_start_rust_analyzer_without_configuration() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, fake, root) = fake_project(dir.path(), None).await;
        assert!(app.settle(|a| encoding(a).is_some()).await);
        assert_eq!(fake.launches(), ["rust-analyzer"]);
        let s = app.lsp.server_for(Language::Rust).unwrap();
        assert_eq!((s.config.command.as_str(), s.config.args.len()), ("rust-analyzer", 0));
        assert!(!s.config.from_workspace);
        let init = fake.first("initialize").unwrap();
        assert_eq!(init["params"]["rootUri"], crate::lsp::uri::from_path(&root).as_str());
        assert!(
            init["params"].get("initializationOptions").is_none_or(Value::is_null),
            "{init}"
        );
        assert!(app.settle(|_| fake.first("textDocument/didOpen").is_some()).await);
        let open = fake.first("textDocument/didOpen").unwrap();
        assert_eq!(open["params"]["textDocument"]["languageId"], "rust");
        assert_eq!(encoding(&app), Some(PosEncoding::Utf8));
        assert_eq!(message(&app), None, "starting is quiet");
        app.shutdown_servers().await;
    }

    /// `.workspace` `[lsp.rust]` replaces the built-in once the workspace is trusted (its
    /// `init_options` go out as `initializationOptions`); restricted, the built-in runs.
    #[tokio::test(flavor = "multi_thread")]
    async fn workspace_lsp_rust_overrides_the_built_in() {
        let ws =
            "[lsp.rust]\ncommand = \"/opt/ra/rust-analyzer\"\ninit_options = { check = { command = \"clippy\" } }\n";
        let dir = tempfile::tempdir().unwrap();
        let (mut app, fake, _) = fake_project(dir.path(), Some(ws)).await;
        assert!(matches!(app.prompt, Some(Prompt::Trust { .. })));
        app.press(K::Char('t'), M::NONE);
        assert_eq!(app.trust, Trust::Trusted);
        assert!(app.settle(|a| encoding(a).is_some()).await);
        assert_eq!(fake.launches(), ["rust-analyzer"], "named after the command's file");
        let s = app.lsp.server_for(Language::Rust).unwrap();
        assert_eq!(s.config.command, "/opt/ra/rust-analyzer");
        assert!(s.config.from_workspace);
        let init = fake.first("initialize").unwrap();
        assert_eq!(
            init["params"]["initializationOptions"],
            json!({ "check": { "command": "clippy" } })
        );
        app.shutdown_servers().await;

        let dir = tempfile::tempdir().unwrap();
        let (mut app, fake, _) = fake_project(dir.path(), Some(ws)).await;
        app.press(K::Esc, M::NONE);
        assert_eq!(app.trust, Trust::Restricted);
        assert!(app.settle(|a| encoding(a).is_some()).await);
        let s = app.lsp.server_for(Language::Rust).unwrap();
        assert_eq!(s.config.command, "rust-analyzer", "restricted: the built-in");
        assert!(
            fake.first("initialize").unwrap()["params"]
                .get("initializationOptions")
                .is_none_or(Value::is_null)
        );
        app.shutdown_servers().await;
    }

    fn progress(token: &str, value: Value) -> Value {
        json!({ "token": token, "value": value })
    }

    /// `window/workDoneProgress/create` is answered; `$/progress` begin / report / end show the
    /// latest unfinished work in the status bar after the problem counts ("rust-analyzer:
    /// Indexing 40% 3/25 (core)"), gone once it ends; a server that dies takes its progress along.
    #[tokio::test(flavor = "multi_thread")]
    async fn progress_shows_in_the_status_bar_until_it_ends() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, fake, _) = fake_project(dir.path(), None).await;
        assert!(app.settle(|a| encoding(a).is_some()).await);
        // The fake asks during `initialize`; its answer is recorded when the fake reads it.
        assert!(
            app.settle(|_| fake.answers().get("progress") == Some(&Value::Null))
                .await,
            "create answered"
        );
        let mut term = terminal();
        let notify = |app: &App, params: Value| {
            app.lsp
                .server_for(Language::Rust)
                .unwrap()
                .notify("test/progress", params);
        };
        let shows = |app: &App, want: Option<&str>| {
            let want = want.map(String::from);
            app.lsp.progress() == want
        };

        notify(
            &app,
            progress(
                "rustAnalyzer/Indexing",
                json!({ "kind": "begin", "title": "Indexing", "percentage": 0, "cancellable": false }),
            ),
        );
        assert!(app.settle(|a| shows(a, Some("rust-analyzer: Indexing 0%"))).await);
        notify(
            &app,
            progress(
                "rustAnalyzer/Indexing",
                json!({ "kind": "report", "message": "3/25 (core)", "percentage": 40 }),
            ),
        );
        let indexing = "rust-analyzer: Indexing 40% 3/25 (core)";
        assert!(app.settle(|a| shows(a, Some(indexing))).await);
        draw(&mut term, &mut app);
        let bar = status(&term);
        let counts = bar.find("⊗ 0").expect("problem counts");
        let at = bar.find(indexing).unwrap_or_else(|| panic!("{bar}"));
        assert!(counts < at, "after the counts: {bar}");

        // A second piece of work shows while it runs, then the first again.
        notify(
            &app,
            progress(
                "rustAnalyzer/flycheck/0",
                json!({ "kind": "begin", "title": "cargo check" }),
            ),
        );
        assert!(app.settle(|a| shows(a, Some("rust-analyzer: cargo check"))).await);
        draw(&mut term, &mut app);
        assert!(status(&term).contains("rust-analyzer: cargo check"));
        notify(&app, progress("rustAnalyzer/flycheck/0", json!({ "kind": "end" })));
        assert!(app.settle(|a| shows(a, Some(indexing))).await);

        // A message shows after the progress.
        app.test_execute(Command::Save);
        assert!(app.settle(|a| message(a).is_some_and(|m| m.starts_with("Saved"))).await);
        draw(&mut term, &mut app);
        let bar = status(&term);
        assert!(bar.find(indexing).unwrap() < bar.find("Saved").unwrap(), "{bar}");

        notify(&app, progress("rustAnalyzer/Indexing", json!({ "kind": "end" })));
        assert!(app.settle(|a| shows(a, None)).await);
        draw(&mut term, &mut app);
        assert!(!status(&term).contains("rust-analyzer:"), "{}", status(&term));

        // Unfinished work goes with a crashed server.
        notify(&app, progress("t", json!({ "kind": "begin", "title": "Loading" })));
        assert!(app.settle(|a| shows(a, Some("rust-analyzer: Loading"))).await);
        app.lsp
            .server_for(Language::Rust)
            .unwrap()
            .notify("test/crash", Value::Null);
        assert!(
            app.settle(|a| matches!(a.lsp.server_for(Language::Rust).unwrap().state, State::Failed))
                .await
        );
        assert_eq!(app.lsp.progress(), None);
        let s = app.lsp.server_for(Language::Rust).unwrap();
        assert_eq!(s.progress.latest(), None, "dropped, not just hidden");
        draw(&mut term, &mut app);
        assert!(!status(&term).contains("Loading"), "{}", status(&term));
        app.shutdown_servers().await;
    }

    /// Answers of ContentModified (-32801: rust-analyzer before its workspace is loaded, or
    /// mid-edit) are dropped quietly: no "not found", "failed" or "No suggestions." message.
    /// Other errors are still reported.
    #[tokio::test(flavor = "multi_thread")]
    async fn content_modified_answers_are_dropped_quietly() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, fake, _) = fake_project(dir.path(), None).await;
        assert!(app.settle(|a| encoding(a).is_some()).await);
        for method in [
            "textDocument/definition",
            "textDocument/references",
            "textDocument/hover",
            "textDocument/completion",
            "textDocument/formatting",
            "textDocument/prepareRename",
        ] {
            fake.fail(method, CONTENT_MODIFIED, "content modified");
        }
        put_cursor(&mut app, MAIN.rfind("helper").unwrap() + 1);
        // Each request's trigger: a plain key, or its command.
        enum Via {
            Key(K),
            ShiftKey(K),
            Run(Command),
        }
        let keys = [
            ("textDocument/definition", Via::Key(K::F(12))),
            ("textDocument/references", Via::ShiftKey(K::F(12))),
            ("textDocument/hover", Via::Run(Command::ShowHover)),
            ("textDocument/completion", Via::Run(Command::TriggerSuggest)),
            ("textDocument/prepareRename", Via::Key(K::F(2))),
            ("textDocument/formatting", Via::Run(Command::FormatDocument)),
        ];
        for (method, via) in keys {
            match via {
                Via::Key(key) => app.press(key, M::NONE),
                Via::ShiftKey(key) => app.press(key, M::SHIFT),
                Via::Run(cmd) => app.test_execute(cmd),
            }
            assert!(
                app.settle(|a| fake.requests(method).len() == 1 && a.pending_requests().is_empty())
                    .await,
                "{method} answered"
            );
            app.pump();
            assert_eq!(message(&app), None, "{method}");
            assert!(app.prompt.is_none(), "{method}");
        }
        assert!(app.hover.popup.is_none());
        assert!(app.completion.ask.is_none());
        assert!(app.locations.is_none());

        // Any other error is still an error.
        fake.fail("textDocument/formatting", -32603, "rustfmt failed");
        format_document(&mut app);
        assert!(
            app.settle(|a| message(a).as_deref() == Some("Format Document failed: rustfmt failed"))
                .await,
            "{:?}",
            message(&app)
        );
        app.shutdown_servers().await;
    }

    /// A server that dies before answering `initialize` (a rustup proxy whose toolchain lacks the
    /// component) says why in the error message: the last non-blank line of its stderr, written
    /// after it closed its output.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_startup_crash_quotes_the_servers_last_words() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &[("src/main.rs", MAIN)]);
        let mut app = open_app(&root, Arc::new(ProcessLauncher));
        let script = "exec 1>&-; echo 'info: syncing' >&2; \
                      echo \"error: Unknown binary 'rust-analyzer' in official toolchain\" >&2; echo >&2; exit 1";
        app.lsp.builtins.rust_analyzer = crate::lsp::ServerConfig::new("sh", &["-c", script]);
        open(&mut app, &root.join("src/main.rs"));
        let failed = |a: &App| {
            a.lsp
                .server_for(Language::Rust)
                .is_some_and(|s| matches!(s.state, State::Failed))
        };
        assert!(app.settle(failed).await, "{:?}", message(&app));
        let text = message(&app).unwrap_or_default();
        assert!(
            text.contains("exited during initialize: error: Unknown binary 'rust-analyzer' in official toolchain"),
            "{text}"
        );
        assert!(!text.contains("syncing"), "only the last line: {text}");
        app.shutdown_servers().await;
    }

    // ---- the real rust-analyzer ----

    const CARGO_TOML: &str = "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n";
    const RA_MAIN: &str = "mod util;\n\nuse util::Point;\n\nfn   helper_fmt( )->i32{0}\n\nfn main() {\n    let pt = Point { xcoord: 1, ycoord: 2 };\n    let t = util::total(&pt) + helper_fmt();\n    let _ = t;\n}\n";
    const RA_MAIN_FORMATTED: &str = "mod util;\n\nuse util::Point;\n\nfn helper_fmt() -> i32 {\n    0\n}\n\nfn main() {\n    let pt = Point {\n        xcoord: 1,\n        ycoord: 2,\n    };\n    let t = util::total(&pt) + helper_fmt();\n    let _ = t;\n}\n";
    const RA_UTIL: &str = "/// A point.\npub struct Point {\n    pub xcoord: i32,\n    pub ycoord: i32,\n}\n\n/// Adds the coordinates.\npub fn total(p: &Point) -> i32 {\n    p.xcoord + p.ycoord\n}\n";

    /// FLAKE debugging for `real_rust_analyzer_on_a_cargo_crate`: every diagnostic the buffer
    /// holds (any severity or source, with its range and the text it covers), the buffer's
    /// revision and dirtiness, and the last lines of rust-analyzer's log.
    fn flake_dump(app: &App, path: &Path) -> String {
        let Some(id) = app.buffers.find_path(path) else {
            return "buffer not open".into();
        };
        let buf = app.buffers.get(id).unwrap();
        let text = buf.rope.to_string();
        let diags: Vec<String> = buf
            .diagnostics
            .all()
            .iter()
            .map(|m| {
                format!(
                    "{:?}/{:?} {}..{} {:?}: {:?}",
                    m.diag.severity,
                    m.diag.source,
                    m.start.0,
                    m.end.0,
                    text.get(m.start.0..m.end.0),
                    m.diag.message
                )
            })
            .collect();
        let log = app.logs.texts(&crate::logs::Tool::Server("rust-analyzer".into()));
        let tail = &log[log.len().saturating_sub(40)..];
        format!(
            "revision {} dirty {} diagnostics {:#?}\nrust-analyzer log tail ({} of {} lines): {:#?}",
            buf.revision(),
            buf.is_dirty(),
            diags,
            tail.len(),
            log.len(),
            tail
        )
    }

    fn rustc_errors(app: &App, path: &Path) -> Vec<String> {
        let Some(id) = app.buffers.find_path(path) else {
            return Vec::new();
        };
        let buf = app.buffers.get(id).unwrap();
        let text = buf.rope.to_string();
        buf.diagnostics
            .all()
            .iter()
            .filter(|m| m.diag.severity == Severity::Error && m.diag.source.as_deref() == Some("rustc"))
            .map(|m| text[m.start.0..m.end.0].to_string())
            .collect()
    }

    /// Cmd+Z until the active buffer is `want` again (at most `steps` times).
    fn undo_to(app: &mut App, want: &str, steps: usize) {
        for _ in 0..steps {
            if text(app) == want {
                return;
            }
            app.test_execute(Command::Undo);
        }
        assert_eq!(text(app), want, "undone");
    }

    async fn save(app: &mut App) {
        app.test_execute(Command::Save);
        assert!(
            app.settle(|a| !a.active_buffer().unwrap().is_dirty()).await,
            "saved; {:?}",
            message(app)
        );
    }

    /// Saves, then waits up to `secs` for `done` (rust-analyzer's `cargo check` on save),
    /// saving again whenever 3 s pass with no answer and no work in progress: rust-analyzer
    /// sometimes runs no check for a `didSave` (seen under load, right after a check that
    /// followed a workspace reload: the `didSave` went out, then no `flycheck` progress and no
    /// publish, ever). A user would save again; so does this.
    async fn save_until_checked(app: &mut App, secs: u64, done: impl Fn(&App) -> bool) -> bool {
        let t = Instant::now();
        loop {
            save(app).await;
            let saved = Instant::now();
            while saved.elapsed() < Duration::from_secs(3) || app.lsp.progress().is_some() {
                if settle_for(app, 1, &done).await {
                    return true;
                }
                if t.elapsed() >= Duration::from_secs(secs) {
                    return false;
                }
            }
        }
    }

    /// The v1 features against the real `rust-analyzer` (the built-in command, run through the
    /// rustup proxy: the crate pins the repo's toolchain, which has the component) on a tiny
    /// crate with no dependencies: work-done progress while it loads, hover, go to definition,
    /// references, completion, `cargo check` errors on save (source `rustc`, pushed) and gone
    /// after the fix is saved, rename across files and format document (rustfmt). Requests
    /// answered before it's ready (nothing, ContentModified) are retried. Skipped with a note
    /// when `rust-analyzer` doesn't run there.
    // FLAKE (fixed 2026-11-03): "cleared after the fix" timed out in about one full run in
    // two, never alone. A protocol trace showed rust-analyzer reloading the workspace
    // (`cargo metadata`, re-indexing) after the first save, then running its check; the fix's
    // `didChange` + `didSave` went out right after that check ended and rust-analyzer started
    // no check for it (no `flycheck` progress, no publish, for 180 s). The stale `[""]` was
    // the old error with its range collapsed by the undo. `save_until_checked` saves again
    // when nothing came back. `flake_dump` still prints the state and the server log's tail
    // if a wait times out.
    #[tokio::test(flavor = "multi_thread")]
    async fn real_rust_analyzer_on_a_cargo_crate() {
        let _one_at_a_time = real_server_lock("rust-analyzer").await;
        let dir = tempfile::tempdir().unwrap();
        let toolchain = fs::read_to_string(crate::test_util::repo_root().join("rust-toolchain.toml")).unwrap();
        let root = project(
            dir.path(),
            &[
                ("Cargo.toml", CARGO_TOML),
                ("rust-toolchain.toml", &toolchain),
                ("src/main.rs", RA_MAIN),
                ("src/util.rs", RA_UTIL),
            ],
        );
        let runs = std::process::Command::new("rust-analyzer")
            .arg("--version")
            .current_dir(&root)
            .output()
            .is_ok_and(|o| o.status.success());
        if !runs {
            eprintln!(
                "real_rust_analyzer_on_a_cargo_crate: skipped, rust-analyzer doesn't run (`rustup component add rust-analyzer`)"
            );
            return;
        }
        let mut app = open_app(&root, Arc::new(ProcessLauncher));
        // Its own target directory: its `cargo check` never waits on (or for) another build.
        let target = workspace::normalize(dir.path()).join("target");
        app.lsp.builtins.rust_analyzer.init_options = Some(json!({ "cargo": { "targetDir": target } }));
        let main = root.join("src/main.rs");
        let util = root.join("src/util.rs");
        open(&mut app, &main);
        assert!(
            settle_for(&mut app, 60, |a| encoding(a).is_some()).await,
            "rust-analyzer initialized; message {:?}",
            message(&app)
        );
        assert_eq!(encoding(&app), Some(PosEncoding::Utf8));
        if let Some(n) = children_settled("rust-analyzer", 1) {
            assert_eq!(n, 1, "rust-analyzer running");
        }
        let begun = |a: &App| a.lsp.server_for(Language::Rust).is_some_and(|s| s.progress.begun() > 0);
        assert!(settle_for(&mut app, 120, begun).await, "rust-analyzer reports progress");

        // Hover (asked until it has loaded the crate).
        let at = RA_MAIN.find("total").unwrap() + 1;
        put_cursor(&mut app, at);
        let hover = "pub fn total(p: &Point) -> i32";
        let hovered = |a: &App| {
            a.hover
                .popup
                .as_ref()
                .is_some_and(|p| p.lines.iter().any(|l| l.text.contains(hover)))
        };
        let t = Instant::now();
        while !hovered(&app) && t.elapsed() < Duration::from_secs(180) {
            show_hover(&mut app);
            settle_for(&mut app, 3, hovered).await;
        }
        assert!(
            hovered(&app),
            "rust-analyzer hover: {:?}; message {:?}",
            app.hover.popup.as_ref().map(|p| &p.lines),
            message(&app)
        );
        app.press(K::Esc, M::NONE);

        // Go to definition (asked again while it answers nothing or ContentModified), and back.
        let went = |a: &App| active_path(a).as_deref() == Some(util.as_path());
        let t = Instant::now();
        while !went(&app) && t.elapsed() < Duration::from_secs(60) {
            put_cursor(&mut app, at);
            app.press(K::F(12), M::NONE);
            settle_for(&mut app, 3, went).await;
        }
        assert!(went(&app), "went to the definition; message {:?}", message(&app));
        assert_eq!(cursor_line(&app), 7);
        while active_path(&app).as_deref() != Some(main.as_path()) {
            app.test_execute(Command::PrevTab);
        }

        // References: the call and the definition, in two files.
        let both = |a: &App| a.locations.as_ref().is_some_and(|l| l.files.len() == 2);
        let t = Instant::now();
        while !both(&app) && t.elapsed() < Duration::from_secs(60) {
            put_cursor(&mut app, at);
            app.press(K::F(12), M::SHIFT);
            settle_for(&mut app, 3, both).await;
            app.test_execute(Command::FocusGroup(1));
        }
        assert!(
            both(&app),
            "references: {:?}; message {:?}",
            app.locations.as_ref().map(|l| &l.files),
            message(&app)
        );

        // Completion after `pt.`: the field, inserted with Enter.
        let after = RA_MAIN.find("(&pt").unwrap() + 4;
        let listed = |a: &App| {
            a.completion
                .popup
                .as_ref()
                .is_some_and(|p| p.shown.iter().any(|&i| p.items[i].label.trim() == "ycoord"))
        };
        let t = Instant::now();
        while !listed(&app) && t.elapsed() < Duration::from_secs(60) {
            app.press(K::Esc, M::NONE);
            undo_to(&mut app, RA_MAIN, 4);
            put_cursor(&mut app, after);
            app.type_text(".");
            settle_for(&mut app, 5, listed).await;
        }
        assert!(listed(&app), "completion; message {:?}", message(&app));
        let p = app.completion.popup.as_mut().unwrap();
        p.selected = p
            .shown
            .iter()
            .position(|&i| p.items[i].label.trim() == "ycoord")
            .unwrap();
        app.press(K::Enter, M::NONE);
        assert!(text(&app).contains("(&pt.ycoord)"), "{}", text(&app));
        undo_to(&mut app, RA_MAIN, 4);

        // `cargo check` on save: a type error, reported by rustc; gone once the fix is saved.
        let line = RA_MAIN.find("    let _ = t;").unwrap();
        put_cursor(&mut app, line);
        app.type_text("let bad: u32 = \"s\";\n    ");
        assert!(
            save_until_checked(&mut app, 180, |a| rustc_errors(a, &main).iter().any(|e| e == "\"s\"")).await,
            "cargo check's error: {:?}; message {:?}",
            app.active_buffer().unwrap().diagnostics.all(),
            message(&app)
        );
        assert!(target.join("debug").is_dir(), "checked in its own target directory");
        // The check's progress ends (and the status bar clears) before the fix is saved: a save
        // during a check restarts it, which may keep its stale errors.
        assert!(
            settle_for(&mut app, 120, |a| a.lsp.progress().is_none()).await,
            "work done: {:?}",
            app.lsp.progress()
        );
        undo_to(&mut app, RA_MAIN, 4);
        let fix_saved = Instant::now();
        assert!(
            save_until_checked(&mut app, 180, |a| rustc_errors(a, &main).is_empty()).await,
            "FLAKE(real_rust_analyzer): cleared after the fix: {:?}; progress {:?}; message {:?}; text {:?}\nsince_fix_save {:?}\n{}",
            rustc_errors(&app, &main),
            app.lsp.progress(),
            message(&app),
            text(&app),
            fix_saved.elapsed(),
            flake_dump(&app, &main)
        );

        // Rename across both files (asked again while it answers ContentModified, which is
        // dropped quietly: rust-analyzer re-analysing after the save).
        let renamed = |a: &App| {
            [&main, &util].iter().all(|p| {
                a.buffers.find_path(p).is_some_and(|id| {
                    let t = a.buffers.get(id).unwrap().rope.to_string();
                    t.contains("sum_of") && !t.contains("total")
                })
            })
        };
        let t = Instant::now();
        while !renamed(&app) && t.elapsed() < Duration::from_secs(90) {
            put_cursor(&mut app, at);
            app.press(K::F(2), M::NONE);
            if !settle_for(&mut app, 3, |a| a.prompt.is_some()).await {
                continue;
            }
            app.type_text("sum_of");
            app.press(K::Enter, M::NONE);
            settle_for(&mut app, 5, renamed).await;
        }
        assert!(renamed(&app), "renamed; message {:?}", message(&app));
        assert_eq!(active_path(&app).as_deref(), Some(main.as_path()));
        let renamed_text = text(&app);

        // Format document (rustfmt): one undo step.
        let want = RA_MAIN_FORMATTED.replace("total", "sum_of");
        let t = Instant::now();
        while text(&app) != want && t.elapsed() < Duration::from_secs(60) {
            format_document(&mut app);
            settle_for(&mut app, 5, |a| text(a) == want).await;
        }
        assert_eq!(text(&app), want, "formatted; message {:?}", message(&app));
        app.test_execute(Command::Undo);
        assert_eq!(text(&app), renamed_text, "one undo step");

        assert!(matches!(
            app.lsp.server_for(Language::Rust).unwrap().state,
            State::Running { .. }
        ));
        app.test_execute(Command::Quit);
        app.shutdown_servers().await;
        if let Some(n) = children_settled("rust-analyzer", 0) {
            assert_eq!(n, 0, "no rust-analyzer left");
        }
    }
}

mod revert_hunks {
    use std::fs;
    use std::path::{Path, PathBuf};

    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind as Mouse};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::layout::Rect;

    use crate::app::{App, InitialFile};
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::diff_view::Pair;
    use crate::git::test_repo::{commit_all, git, git_with_input, init};
    use crate::history;
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    const DOWN: Mouse = Mouse::Down(MouseButton::Left);

    /// A temp dir with `proj/` (the workspace, a repository with `f.txt` = `original`
    /// committed, then `changed` on disk) and `state/` (the trust store, outside the repo).
    pub(super) fn project(original: &str, changed: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&state).unwrap();
        init(&root);
        fs::write(root.join("f.txt"), original).unwrap();
        commit_all(&root, "one");
        fs::write(root.join("f.txt"), changed).unwrap();
        (dir, root, state)
    }

    fn numbered(n: usize) -> String {
        (0..n).map(|i| format!("line {i}\n")).collect()
    }

    /// Lines 0..40 with line 2 changed, a line added after line 20 and line 35 deleted.
    pub(super) fn three_changes() -> (String, String) {
        let original = numbered(40);
        let changed = original
            .replace("line 2\n", "two\n")
            .replace("line 20\n", "twenty\nmore\n")
            .replace("line 35\n", "");
        (original, changed)
    }

    /// The app on `root`, with `file` open in the editor if given.
    pub(super) async fn open_app(root: &Path, state: &Path, file: Option<&str>) -> App {
        let ws = Workspace::load(root.to_path_buf());
        let trust = TrustStore::load(state.join("trust.toml"));
        let initial = file.map(|f| InitialFile {
            buffer: Buffer::open(&root.join(f)).unwrap(),
            goto: None,
        });
        let mut app = App::new(ws, trust, initial, true);
        app.test_start();
        app.test_plain_whitespace();
        assert!(
            app.settle(|a| !a.git.running() && a.git.status.as_ref().is_some_and(|s| !s.entries.is_empty()))
                .await
        );
        app
    }

    /// Waits until every diff tab is loaded and current and the git status read.
    pub(super) async fn settle_diffs(app: &mut App) -> bool {
        app.settle(|a| a.diffs_settled() && a.git.status.is_some()).await
    }

    fn draw(app: &mut App, w: u16, h: u16) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    pub(super) fn diff_hit(app: &App) -> crate::layout::DiffHit {
        app.hits.group(app.groups.active).unwrap().diff.clone().unwrap()
    }

    fn revert_button(app: &App, k: usize) -> Rect {
        diff_hit(app)
            .reverts
            .iter()
            .find(|(_, h)| *h == k)
            .map(|(r, _)| Rect::from(*r))
            .expect("its Revert button")
    }

    fn cell_text(term: &Terminal<TestBackend>, r: Rect) -> String {
        let buf = term.backend().buffer();
        (r.x..r.x + r.width).map(|x| buf[(x, r.y)].symbol()).collect()
    }

    /// What `git checkout -p` leaves in a copy of the repository answering `answers`, and the
    /// copy's index.
    fn checkout_p(root: &Path, answers: &str) -> (String, String) {
        let to = crate::test_util::copy_repo(root, &format!("ref-{}", answers.replace('\n', "")));
        git_with_input(&to, &["checkout", "-p", "--", "f.txt"], Some(answers));
        (fs::read_to_string(to.join("f.txt")).unwrap(), index(&to))
    }

    fn index(root: &Path) -> String {
        git(root, &["ls-files", "-s"]) + &git(root, &["diff", "--cached"])
    }

    fn buffer_text(app: &App) -> String {
        app.buffers.iter().next().unwrap().1.rope.to_string()
    }

    fn message(app: &App) -> String {
        app.message.as_ref().map(|m| m.text.clone()).unwrap_or_default()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn revert_hunks_in_an_open_buffer() {
        let (original, changed) = three_changes();
        let (_d, root, state) = project(&original, &changed);
        let (want, want_index) = checkout_p(&root, "n\ny\nn\n");
        let index_before = index(&root);
        assert_eq!(want_index, index_before);
        let mut app = open_app(&root, &state, Some("f.txt")).await;
        app.test_execute(Command::OpenChange);
        assert!(settle_diffs(&mut app).await);

        // Side by side: Revert at the right end of the left (index) column, on each change's
        // first row, red; Stage at the right end of the row.
        let term = draw(&mut app, 150, 60);
        let hit = diff_hit(&app);
        assert_eq!(hit.reverts.len(), 3);
        assert_eq!(hit.buttons.len(), 3);
        let middle = hit.rows.x + hit.rows.width / 2;
        for ((r, k), (s, sk)) in hit.reverts.iter().zip(&hit.buttons) {
            assert_eq!((k, r.y), (sk, s.y), "the same row as Stage");
            assert_eq!(cell_text(&term, (*r).into()), " Revert ");
            assert!(
                r.x + r.width <= middle + 1 && r.x + r.width >= middle - 1,
                "{r:?} {middle}"
            );
            assert!(s.x > middle);
            let cell = &term.backend().buffer()[(r.x + 1, r.y)];
            let style = app.theme.get("diffEditor.revertAction");
            assert_eq!((Some(cell.fg), Some(cell.bg)), (style.fg, style.bg));
        }

        // Its middle change: the buffer, as `git checkout -p` leaves the file; nothing else.
        let r = revert_button(&app, 1);
        app.mouse(DOWN, r.x + 1, r.y);
        assert_eq!(buffer_text(&app), want);
        assert_eq!(message(&app), "Reverted the change at line 21 of f.txt (not saved)");
        let buf = app.buffers.iter().next().unwrap().1;
        assert!(buf.is_dirty(), "not saved");
        assert_eq!(
            fs::read_to_string(root.join("f.txt")).unwrap(),
            changed,
            "disk untouched"
        );
        assert_eq!(index(&root), index_before, "index untouched");
        assert!(
            app.settle(|a| a.diffs_settled() && a.group().active_diff().unwrap().doc.as_ref().unwrap().hunks.len() == 2)
                .await,
            "the diff follows the buffer"
        );
        assert!(app.group().active_diff().is_some(), "the diff tab stays active");

        // The command, at the cursor (the next change: the deletion), in the one-column layout.
        app.press(K::F(7), M::NONE);
        let k = app.group().active_diff().unwrap().hunk_at_cursor();
        assert_eq!(k, Some(1));
        draw(&mut app, 80, 60);
        assert!(app.group().active_diff().unwrap().inline);
        let hit = diff_hit(&app);
        let (r, s) = (
            revert_button(&app, 1),
            hit.buttons.iter().find(|(_, h)| *h == 1).unwrap().0,
        );
        assert!(r.y == s.y && r.x + r.width < s.x, "inline: left of Stage");
        app.test_execute(Command::RevertHunk);
        assert_eq!(buffer_text(&app), want.replace("line 34\n", "line 34\nline 35\n"));

        // One undo step each, in the file's text tab.
        app.test_execute(Command::PrevTab);
        assert!(app.group().active_tab().is_some());
        app.test_execute(Command::Undo);
        assert_eq!(buffer_text(&app), want);
        app.test_execute(Command::Undo);
        assert_eq!(buffer_text(&app), changed);
        assert!(!app.buffers.iter().next().unwrap().1.is_dirty());

        // Edited since the diff was taken: refused until it reads the buffer again.
        app.test_execute(Command::NextTab);
        assert!(settle_diffs(&mut app).await);
        app.press(K::F(7), M::NONE);
        assert!(app.group().active_diff().unwrap().hunk_at_cursor().is_some());
        app.test_execute(Command::PrevTab);
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocStart,
            select: false,
        });
        app.type_text("x");
        app.test_execute(Command::NextTab);
        assert!(app.group().active_diff().is_some());
        app.test_execute(Command::RevertHunk);
        assert_eq!(
            message(&app),
            "Can't revert the change in f.txt: the file changed, try again"
        );
        assert_eq!(buffer_text(&app), format!("x{changed}"));
        assert!(
            app.settle(|a| a.diffs_settled() && a.group().active_diff().unwrap().doc.as_ref().unwrap().hunks.len() == 4)
                .await
        );
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocStart,
            select: false,
        });
        app.test_execute(Command::RevertHunk);
        assert_eq!(buffer_text(&app), changed, "line 0 back");
        assert_eq!(message(&app), "Reverted the change at line 1 of f.txt (not saved)");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn revert_hunks_of_a_file_not_open() {
        let (original, changed) = three_changes();
        let (_d, root, state) = project(&original, &changed);
        let (want, _) = checkout_p(&root, "y\nn\nn\n");
        let index_before = index(&root);
        let mut app = open_app(&root, &state, None).await;
        app.open_diff(root.join("f.txt"), Pair::UNSTAGED);
        assert!(settle_diffs(&mut app).await);

        // The file moved on since the diff was read: refused, nothing written.
        let moved_on = changed.replace("line 10\n", "ten\n");
        fs::write(root.join("f.txt"), &moved_on).unwrap();
        draw(&mut app, 150, 60);
        let r = revert_button(&app, 0);
        app.mouse(DOWN, r.x + 1, r.y);
        assert!(app.settle(|a| a.diffs.staging == 0 && a.message.is_some()).await);
        assert_eq!(
            message(&app),
            "Can't revert the change in f.txt: the file changed, try again"
        );
        assert_eq!(fs::read_to_string(root.join("f.txt")).unwrap(), moved_on);
        fs::write(root.join("f.txt"), &changed).unwrap();
        assert!(
            app.settle(|a| a.diffs_settled() && a.group().active_diff().unwrap().doc.as_ref().unwrap().hunks.len() == 3)
                .await
        );

        // The first change: the file on disk as `git checkout -p` leaves it, the index as it was,
        // not opened; the text before kept in the file history.
        draw(&mut app, 150, 60);
        let r = revert_button(&app, 0);
        app.mouse(DOWN, r.x + 1, r.y);
        assert!(
            app.settle(|a| a.diffs.staging == 0 && a.file_history.running() == 0)
                .await
        );
        assert_eq!(message(&app), "Reverted the change at line 3 of f.txt");
        assert_eq!(fs::read_to_string(root.join("f.txt")).unwrap(), want);
        assert_eq!(index(&root), index_before);
        assert_eq!(app.buffers.iter().count(), 0, "not opened");
        let entries = history::entries(&root, Path::new("f.txt")).unwrap();
        assert_eq!(entries.len(), 1);
        let kept = history::read(&root, Path::new("f.txt"), &entries[0].id).unwrap();
        assert_eq!(String::from_utf8(kept).unwrap(), changed);
        assert!(
            app.settle(|a| a.diffs_settled() && a.group().active_diff().unwrap().doc.as_ref().unwrap().hunks.len() == 2)
                .await,
            "the diff reads the file again"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn no_revert_on_other_diffs_or_untracked_files() {
        let (original, changed) = three_changes();
        let (_d, root, state) = project(&original, &changed);
        git(&root, &["add", "f.txt"]);
        fs::write(root.join("new.txt"), "new\n").unwrap();
        let mut app = open_app(&root, &state, Some("f.txt")).await;

        // Staged changes (HEAD ↔ Index): Unstage buttons, no Revert; the command says why.
        app.open_diff(root.join("f.txt"), Pair::STAGED);
        assert!(settle_diffs(&mut app).await);
        let term = draw(&mut app, 150, 60);
        let hit = diff_hit(&app);
        assert_eq!(hit.buttons.len(), 3);
        assert!(hit.reverts.is_empty());
        let screen: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(!screen.contains("Revert"));
        app.test_execute(Command::RevertHunk);
        assert!(message(&app).starts_with("Only working tree changes can be reverted"));

        // The buffer against the disk (Compare with Disk): none either.
        app.test_execute(Command::CompareWithSaved);
        assert!(settle_diffs(&mut app).await);
        draw(&mut app, 150, 60);
        assert!(diff_hit(&app).reverts.is_empty());

        // An untracked file: nothing in the index to go back to.
        app.open_diff(root.join("new.txt"), Pair::UNSTAGED);
        assert!(settle_diffs(&mut app).await);
        draw(&mut app, 150, 60);
        let r = revert_button(&app, 0);
        app.mouse(DOWN, r.x + 1, r.y);
        assert_eq!(
            message(&app),
            "Can't revert the change in new.txt: it isn't in the index"
        );
        assert_eq!(fs::read_to_string(root.join("new.txt")).unwrap(), "new\n");

        // In a text tab: where to do it.
        app.test_execute(Command::PrevTab);
        while app.group().active_tab().is_none() {
            app.test_execute(Command::PrevTab);
        }
        app.test_execute(Command::RevertHunk);
        assert!(message(&app).contains("Git: Open Changes"));
        assert_eq!(buffer_text(&app), changed);
    }

    /// The text of the open buffer of `path`.
    fn text_of(app: &App, path: &Path) -> String {
        app.buffers.get(id_of(app, path)).unwrap().rope.to_string()
    }

    fn id_of(app: &App, path: &Path) -> crate::buffer::BufferId {
        app.buffers.iter().find(|(_, b)| b.path == path).unwrap().0
    }

    /// Open buffers that can't be reverted: read-only, untracked (its whole text would go),
    /// with merge conflicts. Each is left as it was, with a message.
    #[tokio::test(flavor = "multi_thread")]
    async fn no_revert_in_read_only_untracked_or_conflicted_buffers() {
        let (original, changed) = three_changes();
        let (_d, root, state) = project(&original, &changed);
        fs::write(root.join("new.txt"), "new\n").unwrap();
        // `c.txt` unmerged: conflict stages in the index, markers on disk.
        const MARKERS: &str = concat!("", "<<<<<<", "<\nours\n", "======", "=\ntheirs\n", ">>>>>>", ">\n");
        fs::write(root.join("c.txt"), MARKERS).unwrap();
        let blob = |text: &str| git_with_input(&root, &["hash-object", "-w", "--stdin"], Some(text));
        let (base, ours, theirs) = (blob("base\n"), blob("ours\n"), blob("theirs\n"));
        let info = format!(
            "100644 {} 1\tc.txt\n100644 {} 2\tc.txt\n100644 {} 3\tc.txt\n",
            base.trim(),
            ours.trim(),
            theirs.trim()
        );
        git_with_input(&root, &["update-index", "--index-info"], Some(&info));
        let mut app = open_app(&root, &state, Some("f.txt")).await;
        app.test_open(Buffer::open(&root.join("new.txt")).unwrap());
        app.test_open(Buffer::open(&root.join("c.txt")).unwrap());
        assert!(
            app.settle(|a| a.git.status.as_ref().is_some_and(|s| s.entries.len() == 3))
                .await
        );

        // Read-only: refused with its reason.
        let f = root.join("f.txt");
        let id = id_of(&app, &f);
        app.buffers.get_mut(id).unwrap().read_only = Some("locked".into());
        app.open_diff(f.clone(), Pair::UNSTAGED);
        assert!(settle_diffs(&mut app).await);
        app.test_execute(Command::RevertHunk);
        assert_eq!(message(&app), "Read-only: locked");
        assert_eq!(text_of(&app, &f), changed);
        assert!(!app.buffers.get(id).unwrap().is_dirty());

        // Untracked and conflicted, though open: their buttons refuse.
        for (name, why, text) in [
            ("new.txt", "it isn't in the index", "new\n"),
            ("c.txt", "it has merge conflicts", MARKERS),
        ] {
            let path = root.join(name);
            app.open_diff(path.clone(), Pair::UNSTAGED);
            assert!(settle_diffs(&mut app).await);
            draw(&mut app, 150, 60);
            let r = revert_button(&app, 0);
            app.mouse(DOWN, r.x + 1, r.y);
            assert_eq!(message(&app), format!("Can't revert the change in {name}: {why}"));
            assert_eq!(text_of(&app, &path), text, "{name}");
        }
    }
}

mod back_forward {
    use std::fs;
    use std::path::{Path, PathBuf};

    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use serde_json::{Value, json};

    use crate::app::{App, InitialFile};
    use crate::buffer::Buffer;
    use crate::buffer::pos;
    use crate::command::Command;
    use crate::lsp::fake::{FakeLauncher, FakeOptions};
    use crate::navigation::MAX;
    use crate::syntax::Language;
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    fn back(app: &mut App) {
        app.test_execute(Command::NavBack);
    }

    fn forward(app: &mut App) {
        app.test_execute(Command::NavForward);
    }

    pub(super) fn numbered(name: &str, lines: usize) -> String {
        (1..=lines).map(|i| format!("{name} {i}\n")).collect()
    }

    /// A workspace `<dir>/proj` with `files`, its trust store in `<dir>/state`.
    pub(super) fn project(dir: &Path, files: &[(&str, String)]) -> PathBuf {
        let root = workspace::normalize(dir).join("proj");
        fs::create_dir_all(&root).unwrap();
        for (name, text) in files {
            fs::write(root.join(name), text).unwrap();
        }
        root
    }

    pub(super) fn trust(root: &Path) -> TrustStore {
        TrustStore::load(root.parent().unwrap().join("state/trust.toml"))
    }

    /// The app on `root` with `first` open, drawn once.
    pub(super) fn open_app(root: &Path, first: &str) -> App {
        let initial = InitialFile {
            buffer: Buffer::open(&root.join(first)).unwrap(),
            goto: None,
        };
        let mut app = App::new(Workspace::load(root.to_path_buf()), trust(root), Some(initial), true);
        app.enable_file_watching();
        app.test_start();
        draw(&mut app);
        app
    }

    pub(super) fn draw(app: &mut App) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    /// The active editor: its file's name, the primary head's 0-based line and byte column.
    pub(super) fn place(app: &App) -> (String, usize, usize) {
        let buf = app.active_buffer().expect("a text tab");
        let head = app.group().active_tab().unwrap().view.selections.primary().head;
        let line = pos::line_of(&buf.rope, head);
        (buf.name(), line, head.0 - pos::line_start(&buf.rope, line).0)
    }

    pub(super) fn at(name: &str, line: usize) -> (String, usize, usize) {
        (name.to_string(), line, 0)
    }

    fn top(app: &App) -> usize {
        app.group().active_tab().unwrap().view.top_line()
    }

    /// The history's entries as (file name, line of the head): `usize::MAX` for a diff tab's or
    /// a file not open.
    fn entries(app: &App) -> Vec<(String, usize)> {
        app.nav
            .history
            .entries()
            .iter()
            .map(|e| {
                let name = e.path.file_name().unwrap().to_string_lossy().into_owned();
                let line = match (e.pos(), app.buffers.find_path(&e.path)) {
                    (Some(p), Some(id)) => pos::line_of(&app.buffers.get(id).unwrap().rope, p.head),
                    _ => usize::MAX,
                };
                (name, line)
            })
            .collect()
    }

    fn e(name: &str, line: usize) -> (String, usize) {
        (name.to_string(), line)
    }

    /// Ctrl+G, the 1-based line, Enter.
    pub(super) fn go_to_line(app: &mut App, line: usize) {
        app.test_execute(Command::GoToLine);
        app.type_text(&line.to_string());
        app.press(K::Enter, M::NONE);
    }

    /// Cmd+P, the file's name, Enter once it's listed; waits until it's the active tab.
    pub(super) async fn quick_open(app: &mut App, name: &str) {
        app.test_execute(Command::QuickOpen);
        app.type_text(name);
        let listed = app
            .settle(|a| {
                a.palette
                    .as_ref()
                    .is_some_and(|p| p.rows.first().is_some_and(|r| r.label == name))
            })
            .await;
        assert!(listed, "quick open lists {name}");
        app.press(K::Enter, M::NONE);
        let opened = app
            .settle(|a| a.active_buffer().is_some_and(|b| b.name() == name))
            .await;
        assert!(opened, "{name} opened");
    }

    fn has_tab(app: &App, name: &str) -> bool {
        app.group().tabs.iter().any(|t| {
            t.buffer()
                .and_then(|b| app.buffers.get(b))
                .is_some_and(|b| b.name() == name)
        })
    }

    fn is_active(app: &App, name: &str) -> bool {
        app.active_buffer().is_some_and(|b| b.name() == name)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn quick_open_and_go_to_line_go_back_and_forward_with_selection_and_scroll() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(
            dir.path(),
            &[("a.txt", numbered("a", 100)), ("b.txt", numbered("b", 100))],
        );
        let mut app = open_app(&root, "a.txt");
        go_to_line(&mut app, 50);
        draw(&mut app);
        let top_a = top(&app);
        assert!(top_a > 0, "scrolled to line 50");
        assert_eq!(place(&app), at("a.txt", 49));
        quick_open(&mut app, "b.txt").await;
        assert_eq!(entries(&app), [e("a.txt", 0), e("a.txt", 49)]);

        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 49));
        assert_eq!(top(&app), top_a, "the scroll comes back");
        assert_eq!(app.ui.focus, crate::app::Focus::Editor);
        back(&mut app);
        assert_eq!((place(&app), top(&app)), (at("a.txt", 0), 0));
        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 0), "nothing further back");

        forward(&mut app);
        assert_eq!((place(&app), top(&app)), (at("a.txt", 49), top_a));
        forward(&mut app);
        assert_eq!(place(&app), at("b.txt", 0));
        forward(&mut app);
        assert_eq!(place(&app), at("b.txt", 0), "nothing further forward");
        assert_eq!(app.group().tabs.len(), 2, "no tab opened twice");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_new_jump_after_going_back_drops_the_forward_entries() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &[("a.txt", numbered("a", 100))]);
        let mut app = open_app(&root, "a.txt");
        go_to_line(&mut app, 30);
        go_to_line(&mut app, 60);
        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 29));
        go_to_line(&mut app, 80);
        assert_eq!(entries(&app), [e("a.txt", 0), e("a.txt", 29)], "60 dropped");
        forward(&mut app);
        assert_eq!(place(&app), at("a.txt", 79), "nothing forward");
        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 29));
        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 0));
        forward(&mut app);
        forward(&mut app);
        assert_eq!(place(&app), at("a.txt", 79));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn moves_of_ten_lines_or_more_in_one_step_are_recorded_shorter_ones_and_edits_are_not() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &[("a.txt", numbered("a", 200))]);
        let mut app = open_app(&root, "a.txt");
        for _ in 0..12 {
            app.press(K::Down, M::NONE);
        }
        assert_eq!(place(&app), at("a.txt", 12));
        assert!(entries(&app).is_empty(), "{:?}", entries(&app));
        app.press(K::PageDown, M::NONE);
        let paged = place(&app).1;
        assert!(paged >= 22, "a page down: {paged}");
        assert_eq!(entries(&app), [e("a.txt", 12)]);
        // A click far away (scrolled down with the wheel first) is a move too.
        draw(&mut app);
        let text = app.hits.groups[0].text;
        for _ in 0..5 {
            app.mouse(MouseEventKind::ScrollDown, text.x, text.y);
        }
        assert!(entries(&app).len() == 1, "scrolling isn't a move");
        draw(&mut app);
        let y = text.y + text.height - 1;
        app.mouse(MouseEventKind::Down(MouseButton::Left), text.x, y);
        app.mouse(MouseEventKind::Up(MouseButton::Left), text.x, y);
        let clicked = place(&app).1;
        assert!(clicked >= paged + 10, "{clicked}");
        assert_eq!(entries(&app), [e("a.txt", 12), e("a.txt", paged)]);
        back(&mut app);
        assert_eq!(place(&app).1, paged);
        forward(&mut app);
        assert_eq!(place(&app).1, clicked);

        // Edits moving the cursor far in one step (a 12-line paste, its undo) record nothing:
        // checked while live (after a jump), where a record would append.
        go_to_line(&mut app, 150);
        let (before, index) = (entries(&app), app.nav.history.index());
        assert_eq!(index, before.len(), "live");
        app.handle_test_event(crossterm::event::Event::Paste("x\n".repeat(12)));
        assert_eq!(place(&app).1, 161);
        app.test_execute(Command::Undo);
        assert_eq!(place(&app).1, 149);
        assert_eq!((entries(&app), app.nav.history.index()), (before, index));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_move_of_nine_lines_is_not_recorded_one_of_ten_is() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &[("a.txt", numbered("a", 100))]);
        let mut app = open_app(&root, "a.txt");
        let text = app.hits.groups[0].text;
        let click = |app: &mut App, row: u16| {
            app.mouse(MouseEventKind::Down(MouseButton::Left), text.x, text.y + row);
            app.mouse(MouseEventKind::Up(MouseButton::Left), text.x, text.y + row);
        };
        click(&mut app, 9);
        assert_eq!(place(&app), at("a.txt", 9));
        assert!(entries(&app).is_empty(), "{:?}", entries(&app));
        click(&mut app, 19);
        assert_eq!(place(&app), at("a.txt", 19));
        assert_eq!(entries(&app), [e("a.txt", 9)]);
        // Up again by exactly ten.
        click(&mut app, 9);
        assert_eq!(entries(&app), [e("a.txt", 9), e("a.txt", 19)]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn quick_open_go_to_line_and_a_file_position_in_the_same_file_are_jumps() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &[("a.txt", numbered("a", 30))]);
        let mut app = open_app(&root, "a.txt");
        // `:3` in quick open: two lines down.
        app.test_execute(Command::QuickOpen);
        app.type_text(":3");
        app.press(K::Enter, M::NONE);
        assert_eq!(place(&app), at("a.txt", 2));
        assert_eq!(entries(&app), [e("a.txt", 0)]);
        // `a.txt:5`, the file already open and active.
        app.test_execute(Command::QuickOpen);
        app.type_text("a.txt:5");
        let listed = app
            .settle(|a| {
                a.palette
                    .as_ref()
                    .is_some_and(|p| p.rows.first().is_some_and(|r| r.label == "a.txt"))
            })
            .await;
        let rows = app
            .palette
            .as_ref()
            .map(|p| p.rows.iter().map(|r| r.label.clone()).collect::<Vec<_>>());
        assert!(listed, "quick open lists a.txt: {rows:?}");
        app.press(K::Enter, M::NONE);
        assert_eq!(place(&app), at("a.txt", 4));
        assert_eq!(entries(&app), [e("a.txt", 0), e("a.txt", 2)]);
        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 2));
        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 0));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_reload_from_disk_moves_the_entries_of_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &[("a.txt", numbered("a", 100))]);
        let mut app = open_app(&root, "a.txt");
        go_to_line(&mut app, 30);
        go_to_line(&mut app, 60);
        assert_eq!(entries(&app), [e("a.txt", 0), e("a.txt", 29)]);
        // Five lines added at the top on disk; the clean buffer reloads.
        fs::write(
            root.join("a.txt"),
            format!("{}{}", numbered("new", 5), numbered("a", 100)),
        )
        .unwrap();
        let reloaded = app
            .settle(|a| a.active_buffer().unwrap().rope.to_string().starts_with("new 1\n"))
            .await;
        assert!(reloaded);
        assert_eq!(entries(&app), [e("a.txt", 0), e("a.txt", 34)]);
        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 34));
        let buf = app.active_buffer().unwrap();
        assert_eq!(
            buf.rope
                .slice(pos::line_start(&buf.rope, 34).0..)
                .to_string()
                .lines()
                .next(),
            Some("a 30")
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cmd_home_and_end_are_jumps_even_in_a_short_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &[("a.txt", numbered("a", 4))]);
        let mut app = open_app(&root, "a.txt");
        app.press(K::Down, M::NONE);
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        assert_eq!(place(&app), at("a.txt", 4));
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocStart,
            select: false,
        });
        assert_eq!(entries(&app), [e("a.txt", 1), e("a.txt", 4)]);
        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 4));
        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 1));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn switching_tabs_records_the_place_left() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(
            dir.path(),
            &[("a.txt", numbered("a", 50)), ("b.txt", numbered("b", 50))],
        );
        let mut app = open_app(&root, "a.txt");
        quick_open(&mut app, "b.txt").await;
        go_to_line(&mut app, 7);
        app.test_execute(Command::PrevTab);
        assert_eq!(place(&app), at("a.txt", 0));
        assert_eq!(entries(&app), [e("a.txt", 0), e("b.txt", 0), e("b.txt", 6)]);
        back(&mut app);
        assert_eq!(place(&app), at("b.txt", 6));
        back(&mut app);
        assert_eq!(place(&app), at("b.txt", 0));
        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 0));
        forward(&mut app);
        forward(&mut app);
        assert_eq!(place(&app), at("b.txt", 6));
        forward(&mut app);
        assert_eq!(place(&app), at("a.txt", 0));
        assert_eq!(app.group().tabs.len(), 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn edits_before_an_entry_move_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &[("a.txt", numbered("a", 100))]);
        let mut app = open_app(&root, "a.txt");
        go_to_line(&mut app, 50);
        app.press(K::Right, M::NONE);
        app.press(K::Right, M::NONE);
        go_to_line(&mut app, 1);
        // Three lines typed above line 50: two here, one in another view of the buffer (a
        // split, which records the place left in the first group, at line 2).
        app.type_text("new\n\n");
        app.test_execute(Command::SplitRight);
        app.press(K::Enter, M::NONE);
        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 2));
        back(&mut app);
        assert_eq!(place(&app), ("a.txt".to_string(), 52, 2));
        let buf = app.active_buffer().unwrap();
        let head = app.group().active_tab().unwrap().view.selections.primary().head;
        assert!(buf.rope.slice(head.0..).to_string().starts_with("50\n"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn going_back_to_a_closed_tab_reopens_its_file_at_its_place() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(
            dir.path(),
            &[("a.txt", numbered("a", 100)), ("b.txt", numbered("b", 100))],
        );
        let mut app = open_app(&root, "a.txt");
        quick_open(&mut app, "b.txt").await;
        go_to_line(&mut app, 70);
        draw(&mut app);
        let top_b = top(&app);
        app.test_execute(Command::CloseTab);
        assert_eq!(place(&app), at("a.txt", 0));
        assert!(!has_tab(&app, "b.txt") && app.buffers.find_path(&root.join("b.txt")).is_none());

        back(&mut app);
        assert!(app.settle(|a| is_active(a, "b.txt")).await);
        assert_eq!((place(&app), top(&app)), (at("b.txt", 69), top_b));
        assert_eq!(app.ui.focus, crate::app::Focus::Editor);
        // Its arrival is no jump of its own.
        assert_eq!(
            entries(&app),
            [e("a.txt", 0), e("b.txt", 0), e("b.txt", 69), e("a.txt", 0)]
        );
        forward(&mut app);
        assert_eq!(place(&app), at("a.txt", 0));
        back(&mut app);
        assert_eq!(place(&app), at("b.txt", 69));
        assert_eq!(app.group().tabs.len(), 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_file_deleted_from_disk_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            ("a.txt", numbered("a", 50)),
            ("b.txt", numbered("b", 50)),
            ("c.txt", numbered("c", 50)),
        ];
        let root = project(dir.path(), &files);
        let mut app = open_app(&root, "a.txt");
        quick_open(&mut app, "b.txt").await;
        go_to_line(&mut app, 20);
        quick_open(&mut app, "c.txt").await;
        // b's tab closed with a middle click (c stays active), then b deleted.
        draw(&mut app);
        let t = app.hits.groups[0].tabs.iter().find(|t| t.index == 1).copied().unwrap();
        let y = app.hits.groups[0].tab_bar.y;
        app.mouse(MouseEventKind::Down(MouseButton::Middle), t.x0 + 1, y);
        assert!(!has_tab(&app, "b.txt"));
        assert_eq!(place(&app), at("c.txt", 0));
        fs::remove_file(root.join("b.txt")).unwrap();
        assert_eq!(entries(&app).len(), 3);

        back(&mut app);
        assert!(app.settle(|a| is_active(a, "a.txt")).await);
        assert_eq!(place(&app), at("a.txt", 0));
        assert!(
            app.buffers.find_path(&root.join("b.txt")).is_none(),
            "no empty buffer for it"
        );
        assert!(!has_tab(&app, "b.txt"));
        assert_eq!(entries(&app), [e("a.txt", 0), e("c.txt", 0)]);
        forward(&mut app);
        assert_eq!(place(&app), at("c.txt", 0));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_diff_tab_counts_as_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(
            dir.path(),
            &[("a.txt", numbered("a", 10)), ("b.txt", numbered("b", 10))],
        );
        let mut app = open_app(&root, "a.txt");
        // Switching between a file and its diff tab is no jump.
        app.test_execute(Command::ShowCommands);
        app.type_text("File: Compare with Disk");
        app.press(K::Enter, M::NONE);
        assert!(app.group().active_diff().is_some());
        app.test_execute(Command::PrevTab);
        app.test_execute(Command::NextTab);
        assert!(app.group().active_diff().is_some());
        assert!(entries(&app).is_empty(), "{:?}", entries(&app));
        quick_open(&mut app, "b.txt").await;
        assert_eq!(entries(&app), [e("a.txt", usize::MAX)]);
        back(&mut app);
        let diff = app.group().active_diff().expect("the diff tab");
        assert_eq!(diff.path, root.join("a.txt"));
        forward(&mut app);
        assert_eq!(place(&app), at("b.txt", 0));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_place_in_a_closed_group_opens_in_the_active_group() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &[("a.txt", numbered("a", 100))]);
        let mut app = open_app(&root, "a.txt");
        app.test_execute(Command::SplitRight);
        let second = app.groups.active;
        go_to_line(&mut app, 30);
        // Closing the second group's only tab closes the group.
        app.test_execute(Command::CloseTab);
        assert_eq!(app.groups.len(), 1);
        assert_ne!(app.groups.active, second);
        assert_eq!(place(&app), at("a.txt", 0));
        back(&mut app);
        assert_eq!(app.groups.len(), 1);
        assert_eq!(place(&app), at("a.txt", 29));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_history_keeps_the_last_fifty_places() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &[("a.txt", numbered("a", 200))]);
        let mut app = open_app(&root, "a.txt");
        for i in 1..=60 {
            go_to_line(&mut app, i * 3);
        }
        assert_eq!(entries(&app).len(), MAX);
        // The oldest kept: the place before the 11th jump (line 30).
        assert_eq!(entries(&app)[0], e("a.txt", 29));
        let mut steps = 0;
        loop {
            let before = place(&app);
            back(&mut app);
            if place(&app) == before {
                break;
            }
            steps += 1;
        }
        // Going back stored the current place too, dropping the oldest once more.
        assert_eq!(steps, MAX - 1);
        assert_eq!(place(&app), at("a.txt", 32));
    }

    /// A C++ project's app with the fake server, `a.cpp` open.
    async fn lsp_app(root: &Path) -> (App, std::sync::Arc<FakeLauncher>) {
        let fake = FakeLauncher::new(FakeOptions {
            utf8: true,
            ..Default::default()
        });
        let mut app = App::new(Workspace::load(root.to_path_buf()), trust(root), None, true);
        app.lsp.set_launcher(fake.clone());
        app.test_start();
        app.test_open(Buffer::open(&root.join("a.cpp")).unwrap());
        draw(&mut app);
        let ready = app
            .settle(|a| a.lsp.server_for(Language::Cpp).and_then(|s| s.encoding()).is_some())
            .await;
        assert!(ready, "the fake server started");
        (app, fake)
    }

    fn uri(path: &Path) -> String {
        crate::lsp::uri::from_path(path).as_str().to_string()
    }

    fn range(line: u32, from: u32, to: u32) -> Value {
        json!({ "start": { "line": line, "character": from }, "end": { "line": line, "character": to } })
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn f8_and_go_to_definition_go_back_and_forward() {
        let dir = tempfile::tempdir().unwrap();
        let a_text = format!(
            "int target = 1;\nint use = target;\nint x = 0;\n{}",
            numbered("// a", 40)
        );
        let root = project(dir.path(), &[("a.cpp", a_text), ("b.cpp", numbered("// b", 40))]);
        let (mut app, fake) = lsp_app(&root).await;
        let (a, b) = (root.join("a.cpp"), root.join("b.cpp"));

        // F8 to a problem two lines down: a jump, though a short one.
        let params = json!({
            "uri": uri(&a),
            "diagnostics": [{ "range": range(2, 4, 5), "severity": 1, "message": "bad x" }],
        });
        app.lsp
            .server_for(Language::Cpp)
            .unwrap()
            .notify("test/publish", params);
        assert!(
            app.settle(|a| a.active_buffer().unwrap().diagnostics.all().len() == 1)
                .await
        );
        app.press(K::F(8), M::NONE);
        assert_eq!(place(&app), ("a.cpp".to_string(), 2, 4));
        back(&mut app);
        assert_eq!(place(&app), at("a.cpp", 0));
        forward(&mut app);
        assert_eq!(place(&app), ("a.cpp".to_string(), 2, 4));

        // Go to definition in the same file.
        app.press(K::Up, M::NONE);
        app.press(K::End, M::NONE);
        let use_at = place(&app);
        assert_eq!(use_at.1, 1);
        fake.respond(
            "textDocument/definition",
            json!({ "uri": uri(&a), "range": range(0, 4, 10) }),
        );
        app.press(K::F(12), M::NONE);
        assert!(app.settle(|a| place(a) == ("a.cpp".to_string(), 0, 4)).await);
        back(&mut app);
        assert_eq!(place(&app), use_at);

        // In a file not open.
        fake.respond(
            "textDocument/definition",
            json!({ "uri": uri(&b), "range": range(30, 3, 4) }),
        );
        app.press(K::F(12), M::NONE);
        assert!(app.settle(|a| a.active_buffer().is_some_and(|x| x.path == b)).await);
        assert_eq!(place(&app), ("b.cpp".to_string(), 30, 3));
        back(&mut app);
        assert_eq!(place(&app), use_at);
        forward(&mut app);
        assert_eq!(place(&app), ("b.cpp".to_string(), 30, 3));
        app.shutdown_servers().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn opening_a_problem_or_a_reference_from_their_lists_is_a_jump() {
        let dir = tempfile::tempdir().unwrap();
        let a_text = format!(
            "int target = 1;\nint use = target;\nint x = 0;\n{}",
            numbered("// a", 40)
        );
        let root = project(dir.path(), &[("a.cpp", a_text)]);
        let (mut app, fake) = lsp_app(&root).await;
        let a = root.join("a.cpp");
        let params = json!({
            "uri": uri(&a),
            "diagnostics": [{ "range": range(2, 4, 5), "severity": 1, "message": "bad x" }],
        });
        app.lsp
            .server_for(Language::Cpp)
            .unwrap()
            .notify("test/publish", params);
        assert!(
            app.settle(|a| a.active_buffer().unwrap().diagnostics.all().len() == 1)
                .await
        );
        // The Problems list (Cmd+Shift+M, its file row selected): Enter opens the first problem.
        app.press(K::Down, M::NONE);
        app.test_execute(Command::ToggleProblems);
        assert_eq!(app.ui.focus, crate::app::Focus::Panel);
        app.press(K::Enter, M::NONE);
        assert_eq!(place(&app), ("a.cpp".to_string(), 2, 5));
        assert_eq!(entries(&app), [e("a.cpp", 1)]);
        back(&mut app);
        assert_eq!(place(&app), at("a.cpp", 1));

        // The Locations list of references: Enter opens the selected one.
        app.press(K::End, M::NONE);
        let use_at = place(&app);
        fake.respond(
            "textDocument/references",
            json!([
                { "uri": uri(&a), "range": range(0, 4, 10) },
                { "uri": uri(&a), "range": range(1, 10, 16) },
            ]),
        );
        app.press(K::F(12), M::SHIFT);
        assert!(app.settle(|a| a.locations.is_some()).await);
        assert_eq!(app.ui.focus, crate::app::Focus::Panel);
        app.press(K::Home, M::NONE);
        app.press(K::Down, M::NONE);
        app.press(K::Enter, M::NONE);
        assert_eq!(place(&app), ("a.cpp".to_string(), 0, 4));
        back(&mut app);
        assert_eq!(place(&app), use_at);
        app.shutdown_servers().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn opening_a_search_result_goes_back_to_where_it_was_opened_from() {
        let dir = tempfile::tempdir().unwrap();
        let mut b_text = numbered("b", 60);
        b_text.push_str("the needle\n");
        let root = project(dir.path(), &[("a.txt", numbered("a", 60)), ("b.txt", b_text)]);
        let mut app = open_app(&root, "a.txt");
        go_to_line(&mut app, 5);
        app.test_execute(Command::FindInFiles);
        app.type_text("needle");
        assert!(
            app.settle(|a| a.search.as_ref().is_some_and(|r| r.done && r.total == 1))
                .await
        );
        app.press(K::F(4), M::NONE);
        assert!(app.settle(|a| is_active(a, "b.txt")).await);
        assert_eq!(place(&app).1, 60);
        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 4));
        assert_eq!(app.ui.focus, crate::app::Focus::Editor);
        forward(&mut app);
        assert_eq!(place(&app).1, 60);
    }
}

mod diff_syntax {
    use std::fs;
    use std::path::{Path, PathBuf};

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::Color;

    use crate::app::{App, InitialFile};
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::diff_view::Pair;
    use crate::git::test_repo::{commit_all, init};
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    const ORIGINAL: &str = "fn one() {}\n/* alpha\nbeta\ngamma */\nfn main() {}\n";
    const CHANGED: &str = "fn two() {}\n/* alpha\nBETA\ngamma */\nfn main() {}\n";

    /// A temp dir with `proj/` (a repository with `file` = `ORIGINAL` committed, `CHANGED` on
    /// disk, and `workspace` as `.workspace` when given) and `state/` (outside the repo).
    fn project(file: &str, workspace: Option<&str>) -> (tempfile::TempDir, PathBuf, PathBuf) {
        project_with(file, workspace, ORIGINAL, CHANGED)
    }

    /// `project` with `original` committed and `changed` on disk.
    fn project_with(
        file: &str,
        workspace: Option<&str>,
        original: &str,
        changed: &str,
    ) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&state).unwrap();
        init(&root);
        if let Some(w) = workspace {
            fs::write(root.join(".workspace"), w).unwrap();
        }
        fs::write(root.join(file), original).unwrap();
        commit_all(&root, "one");
        fs::write(root.join(file), changed).unwrap();
        (dir, root, state)
    }

    /// The app on `root` (with `file` open if given), its unstaged diff of `diffed` open and
    /// loaded.
    async fn open_diff(root: &Path, state: &Path, file: Option<&str>, diffed: &str) -> App {
        let ws = Workspace::load(root.to_path_buf());
        let trust = TrustStore::load(state.join("trust.toml"));
        let initial = file.map(|f| InitialFile {
            buffer: Buffer::open(&root.join(f)).unwrap(),
            goto: None,
        });
        let mut app = App::new(ws, trust, initial, true);
        app.test_start();
        app.test_plain_whitespace();
        assert!(
            app.settle(|a| !a.git.running() && a.git.status.as_ref().is_some_and(|s| !s.entries.is_empty()))
                .await
        );
        app.open_diff(root.join(diffed), Pair::UNSTAGED);
        assert!(settle_diffs(&mut app).await);
        app
    }

    async fn settle_diffs(app: &mut App) -> bool {
        app.settle(|a| a.diffs_settled() && a.git.status.is_some()).await
    }

    fn draw(app: &mut App, w: u16, h: u16) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    /// Where `needle` starts on screen: exactly one place.
    fn at(term: &Terminal<TestBackend>, needle: &str) -> (u16, u16) {
        let found = every(term, needle);
        assert_eq!(found.len(), 1, "{needle:?} at {found:?}");
        found[0]
    }

    /// Every place `needle` starts on screen.
    fn every(term: &Terminal<TestBackend>, needle: &str) -> Vec<(u16, u16)> {
        let found = every_or_none(term, needle);
        assert!(!found.is_empty(), "{needle:?} not drawn");
        found
    }

    /// Every place `needle` starts on screen, maybe none.
    fn every_or_none(term: &Terminal<TestBackend>, needle: &str) -> Vec<(u16, u16)> {
        let buf = term.backend().buffer();
        let mut found = Vec::new();
        for y in 0..buf.area.height {
            let row: Vec<&str> = (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
            let n: Vec<String> = needle.chars().map(String::from).collect();
            for x in 0..row.len().saturating_sub(n.len() - 1) {
                if row[x..x + n.len()].iter().zip(&n).all(|(a, b)| a == b) {
                    found.push((x as u16, y));
                }
            }
        }
        found
    }

    fn fg(term: &Terminal<TestBackend>, (x, y): (u16, u16)) -> Color {
        term.backend().buffer()[(x, y)].fg
    }

    fn bg(term: &Terminal<TestBackend>, (x, y): (u16, u16)) -> Color {
        term.backend().buffer()[(x, y)].bg
    }

    fn key_fg(app: &App, key: &str) -> Color {
        app.theme.get(key).fg.unwrap()
    }

    fn key_bg(app: &App, key: &str) -> Color {
        app.theme.get(key).bg.unwrap()
    }

    fn right(at: (u16, u16), n: u16) -> (u16, u16) {
        (at.0 + n, at.1)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn both_sides_coloured_side_by_side_and_inline_under_the_diff_backgrounds() {
        let (_d, root, state) = project("a.rs", None);
        let mut app = open_diff(&root, &state, None, "a.rs").await;
        let (keyword, comment, function) = (
            key_fg(&app, "keyword"),
            key_fg(&app, "comment"),
            key_fg(&app, "function"),
        );
        let (removed, inserted) = (
            key_bg(&app, "diffEditor.removedLineBackground"),
            key_bg(&app, "diffEditor.insertedLineBackground"),
        );
        let (removed_text, inserted_text) = (
            key_bg(&app, "diffEditor.removedTextBackground"),
            key_bg(&app, "diffEditor.insertedTextBackground"),
        );
        let editor = key_bg(&app, "editor");
        for (w, inline) in [(150, false), (80, true)] {
            let term = draw(&mut app, w, 24);
            assert_eq!(app.group().active_diff().unwrap().inline, inline);
            let (old, new) = (at(&term, "fn one"), at(&term, "fn two"));
            if inline {
                assert_eq!(old.0, new.0);
                assert!(old.1 < new.1, "the old line above the new one");
            } else {
                assert!(old.0 < new.0, "the old line on the left");
            }
            // The keyword in its colour on the line's background; the changed part (the name)
            // in its token colour on the changed-text background.
            assert_eq!((fg(&term, old), bg(&term, old)), (keyword, removed), "inline {inline}");
            assert_eq!((fg(&term, new), bg(&term, new)), (keyword, inserted), "inline {inline}");
            // (Inline draws no changed parts: the line's background.)
            let (removed_text, inserted_text) = if inline {
                (removed, inserted)
            } else {
                (removed_text, inserted_text)
            };
            let (name_old, name_new) = (right(old, 3), right(new, 3));
            assert_eq!((fg(&term, name_old), bg(&term, name_old)), (function, removed_text));
            assert_eq!((fg(&term, name_new), bg(&term, name_new)), (function, inserted_text));
            // A comment's middle line changed alone is still a comment: both sides parsed whole.
            let (beta, big) = (at(&term, "beta"), at(&term, "BETA"));
            assert_eq!((fg(&term, beta), bg(&term, beta)), (comment, removed_text));
            assert_eq!((fg(&term, big), bg(&term, big)), (comment, inserted_text));
            // Unchanged lines (on both sides, or once inline): token colours on the editor's
            // background.
            let shown = if inline { 1 } else { 2 };
            let gamma = every(&term, "gamma");
            assert_eq!(gamma.len(), shown);
            assert!(gamma.iter().all(|&c| fg(&term, c) == comment));
            let main = every(&term, "fn main");
            assert_eq!(main.len(), shown);
            for c in main {
                assert_eq!((fg(&term, c), bg(&term, c)), (keyword, editor), "inline {inline}");
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn plain_over_the_size_limit() {
        let (_d, root, state) = project("a.rs", Some("[settings]\nsyntax_max_bytes = 20\n"));
        let mut app = open_diff(&root, &state, None, "a.rs").await;
        assert_eq!(app.settings.syntax_max_bytes, 20);
        let term = draw(&mut app, 150, 24);
        let plain = key_fg(&app, "editor");
        for text in ["fn one", "fn two", "beta", "BETA", "fn main"] {
            for c in every(&term, text) {
                assert_eq!(fg(&term, c), plain, "{text}");
            }
        }
        assert_eq!(
            bg(&term, at(&term, "fn one")),
            key_bg(&app, "diffEditor.removedLineBackground")
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn plain_for_an_unknown_extension() {
        let (_d, root, state) = project("a.zzz", None);
        let mut app = open_diff(&root, &state, None, "a.zzz").await;
        let term = draw(&mut app, 150, 24);
        let plain = key_fg(&app, "editor");
        for text in ["fn one", "fn two", "beta", "BETA", "fn main"] {
            for c in every(&term, text) {
                assert_eq!(fg(&term, c), plain, "{text}");
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_edit_of_the_open_buffer_is_recoloured_after_the_reload() {
        let (_d, root, state) = project("a.rs", None);
        let mut app = open_diff(&root, &state, Some("a.rs"), "a.rs").await;
        let term = draw(&mut app, 150, 24);
        assert_eq!(fg(&term, at(&term, "fn two")), key_fg(&app, "keyword"));
        // Comment out the changed line in the buffer, unsaved.
        app.test_execute(Command::PrevTab);
        assert_eq!(app.active_buffer().unwrap().path, root.join("a.rs"));
        app.type_text("// ");
        app.pump();
        assert!(app.diffs.deadline().is_some());
        assert!(settle_diffs(&mut app).await);
        app.test_execute(Command::NextTab);
        assert!(app.group().active_diff().is_some());
        let term = draw(&mut app, 150, 24);
        let new = at(&term, "// fn two");
        assert_eq!(fg(&term, right(new, 3)), key_fg(&app, "comment"));
        // The left side (the index) is unchanged.
        assert_eq!(fg(&term, at(&term, "fn one")), key_fg(&app, "keyword"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn workspace_associations_pick_the_language() {
        let ws = "[files]\nassociations = { \"*.zzz\" = \"rust\" }\n";
        let (_d, root, state) = project("a.zzz", Some(ws));
        let mut app = open_diff(&root, &state, None, "a.zzz").await;
        let term = draw(&mut app, 150, 24);
        let (keyword, comment) = (key_fg(&app, "keyword"), key_fg(&app, "comment"));
        assert_eq!(fg(&term, at(&term, "fn one")), keyword);
        assert_eq!(fg(&term, at(&term, "BETA")), comment);
    }

    // FLAKE: 2026-11-03, `left: 3 right: 2` in a full parallel `scripts/check` (passes alone 7 of 7):
    // probably the cell-count assertion below. The messages dump the cells and the diff's scroll.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_comment_opened_above_a_scrolled_view_is_coloured() {
        // Line 1 opens a comment closed 40 lines on; only the line after it changes.
        let comment_lines: String = (0..40).map(|i| format!("c{i:02}\n")).collect();
        let text = |name: &str| format!("fn f() {{}}\n/*\n{comment_lines}*/\nfn {name}() {{}}\nfn main() {{}}\n");
        let (_d, root, state) = project_with("a.rs", None, &text("g"), &text("h"));
        let mut app = open_diff(&root, &state, None, "a.rs").await;
        let (keyword, comment, editor) = (key_fg(&app, "keyword"), key_fg(&app, "comment"), key_fg(&app, "editor"));
        for (w, inline) in [(150, false), (80, true)] {
            draw(&mut app, w, 40);
            let d = app.group_mut().active_diff_mut().unwrap();
            assert_eq!(d.inline, inline);
            // Scrolled to the end: the last page, starting inside the comment.
            d.top = 0;
            d.scroll_by(1000);
            assert!((4..20).contains(&d.top), "top {} inline {inline}", d.top);
            let term = draw(&mut app, w, 40);
            // Neither the comment's opening line nor the code before it is on screen.
            assert!(every_or_none(&term, "/*").is_empty() && every_or_none(&term, "fn f").is_empty());
            let shown = if inline { 1 } else { 2 };
            for line in ["c20", "c30", "c39"] {
                let cells = every(&term, line);
                if cells.len() != shown {
                    eprintln!(
                        "FLAKE a_comment_opened_above_a_scrolled_view: {line} cells {cells:?} inline {inline} w {w}"
                    );
                }
                assert_eq!(cells.len(), shown, "FLAKE {line} cells {cells:?} inline {inline} w {w}");
                assert!(
                    cells.iter().all(|&c| fg(&term, c) == comment),
                    "FLAKE {line} inline {inline} w {w}: fg {:?} want {comment:?}",
                    cells.iter().map(|&c| fg(&term, c)).collect::<Vec<_>>()
                );
            }
            // The digits of the line numbers stay plain gutter text, not comment-coloured.
            let (x, y) = every(&term, "c20")[0];
            assert_ne!(fg(&term, (x - 2, y)), comment);
            // After the comment: code again, on both sides.
            for c in every(&term, "fn main") {
                assert_eq!(fg(&term, c), keyword, "inline {inline}");
            }
            assert_eq!(fg(&term, at(&term, "fn g")), keyword);
            assert_eq!(fg(&term, at(&term, "fn h")), keyword);
            assert_ne!(keyword, editor);
        }
    }
}

mod indent_lines {
    use std::time::{Duration, Instant};

    use crossterm::event::{KeyCode as K, KeyModifiers as M};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::buffer::pos::ByteIdx;
    use crate::command::Command;
    use crate::milestone_tests::test_app;
    use crate::pairs::tests::show;
    use crate::selection::{Selection, Selections};
    use crate::syntax::Language;

    /// A line command at 60k selections plus a frame, as milestone 6's line commands.
    const BUDGET: Duration = Duration::from_millis(80);
    /// The same in debug builds: only catches going quadratic.
    const DEBUG_BOUND: Duration = Duration::from_secs(5);

    /// The app on `marked`'s text (`|` cursors, `«…»` selections, as `pairs::tests::setup`).
    fn open(dir: &tempfile::TempDir, marked: &str) -> App {
        let (mut text, mut list, mut anchor) = (String::new(), Vec::new(), None);
        for c in marked.chars() {
            match c {
                '|' => list.push(Selection::cursor(ByteIdx(text.len()))),
                '«' => anchor = Some(text.len()),
                '»' => list.push(Selection::new(ByteIdx(anchor.take().unwrap()), ByteIdx(text.len()))),
                c => text.push(c),
            }
        }
        let mut app = test_app(dir.path(), Buffer::from_str(&text));
        app.active_mut().unwrap().1.selections = Selections::new(list, 0);
        app
    }

    fn shown(app: &mut App) -> String {
        let (buf, view) = app.active_mut().unwrap();
        show(buf, view)
    }

    fn tab(app: &mut App) {
        app.press(K::Tab, M::NONE);
    }

    /// Shift+Tab as terminals report it.
    fn shift_tab(app: &mut App) {
        app.press(K::BackTab, M::SHIFT);
    }

    fn indent(app: &mut App) {
        app.test_execute(Command::IndentLines);
    }

    fn outdent(app: &mut App) {
        app.test_execute(Command::OutdentLines);
    }

    fn undo(app: &mut App) {
        app.test_execute(Command::Undo);
    }

    #[test]
    fn tab_over_lines_indents_every_touched_line_but_empty_ones() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "fn f() {\n«a();\n\n  b();\nc»();\n}\n");
        tab(&mut app);
        assert_eq!(shown(&mut app), "fn f() {\n«    a();\n\n    b();\n    c»();\n}\n");
        tab(&mut app);
        assert_eq!(
            shown(&mut app),
            "fn f() {\n«        a();\n\n        b();\n        c»();\n}\n"
        );
        // A selection ending at a line's start doesn't take that line.
        let mut app = open(&dir, "«a\nb\n»c\n");
        tab(&mut app);
        assert_eq!(shown(&mut app), "«    a\n    b\n»c\n");
        // A whole single line is indented too (VS Code).
        let mut app = open(&dir, "«ab»\ncd");
        tab(&mut app);
        assert_eq!(shown(&mut app), "«    ab»\ncd");
    }

    #[test]
    fn tab_at_a_cursor_or_part_of_a_line_still_inserts() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "ab|c\n«de»f");
        tab(&mut app);
        assert_eq!(shown(&mut app), "ab  |c\n    |f");
        // Typing after it joins its undo step (an insert, as before).
        app.type_text("x");
        undo(&mut app);
        assert_eq!(shown(&mut app), "ab|c\n«de»f");
    }

    #[test]
    fn shift_tab_outdents_also_at_an_empty_cursor() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "        a|b\n");
        shift_tab(&mut app);
        assert_eq!(shown(&mut app), "    a|b\n");
        shift_tab(&mut app);
        assert_eq!(shown(&mut app), "a|b\n");
        shift_tab(&mut app);
        assert_eq!(shown(&mut app), "a|b\n", "nothing left to remove");
        // That last one made no undo step: two undos are back at the start.
        undo(&mut app);
        undo(&mut app);
        assert_eq!(shown(&mut app), "        a|b\n");
        assert!(!app.active_buffer().unwrap().is_dirty());
    }

    #[test]
    fn cmd_brackets_indent_and_outdent_regardless_of_selection() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "x = |1\n");
        indent(&mut app);
        assert_eq!(shown(&mut app), "    x = |1\n");
        indent(&mut app);
        assert_eq!(shown(&mut app), "        x = |1\n");
        outdent(&mut app);
        assert_eq!(shown(&mut app), "    x = |1\n");
        // Part of a line: its line, the selection kept.
        let mut app = open(&dir, "a«b»c\n");
        indent(&mut app);
        assert_eq!(shown(&mut app), "    a«b»c\n");
        outdent(&mut app);
        assert_eq!(shown(&mut app), "a«b»c\n");
        // A cursor alone on an empty line indents it.
        let mut app = open(&dir, "a\n|\nb");
        indent(&mut app);
        assert_eq!(shown(&mut app), "a\n    |\nb");
    }

    #[test]
    fn partial_levels_go_to_the_next_or_previous_stop() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "«  a\n      b\n   c»");
        shift_tab(&mut app);
        assert_eq!(shown(&mut app), "«a\n    b\nc»");
        let mut app = open(&dir, "«  a\n      b»");
        indent(&mut app);
        assert_eq!(shown(&mut app), "«    a\n        b»");
    }

    #[test]
    fn tabs_when_the_settings_or_the_language_say_so() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".workspace"), "[settings]\ninsert_spaces = false\n").unwrap();
        let mut app = open(&dir, "«a\n\tb»");
        assert!(!app.settings.insert_spaces);
        tab(&mut app);
        assert_eq!(shown(&mut app), "«\ta\n\t\tb»");
        shift_tab(&mut app);
        shift_tab(&mut app);
        assert_eq!(shown(&mut app), "«a\nb»");

        // A Makefile indents with tabs whatever the settings.
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "«all:\ncc»");
        assert!(app.settings.insert_spaces);
        app.active_mut().unwrap().0.syntax.set_language(Language::Makefile);
        indent(&mut app);
        assert_eq!(shown(&mut app), "«\tall:\n\tcc»");
        // Spaces there are normalised to tabs.
        let mut app = open(&dir, "        |x");
        app.active_mut().unwrap().0.syntax.set_language(Language::Makefile);
        outdent(&mut app);
        assert_eq!(shown(&mut app), "\t|x");
    }

    #[test]
    fn selections_keep_their_text_and_direction() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "  «ab\ncd»\n");
        tab(&mut app);
        assert_eq!(
            shown(&mut app),
            "  «  ab\n    cd»\n",
            "a start in the indentation stays put"
        );
        shift_tab(&mut app);
        assert_eq!(shown(&mut app), "«ab\ncd»\n");
        let mut app = open(&dir, "|ab\ncd\n");
        app.active_mut().unwrap().1.selections = Selections::single(Selection::new(ByteIdx(4), ByteIdx(1)));
        indent(&mut app);
        let s = *app.group().active_tab().unwrap().view.selections.primary();
        assert_eq!((s.anchor.0, s.head.0), (12, 5), "backwards, on the same text");
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "    ab\n    cd\n");
    }

    #[test]
    fn every_selection_shifts_its_own_lines_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "a|b|\n  c\n|d\n\n«e\nf»");
        indent(&mut app);
        assert_eq!(shown(&mut app), "    a|b|\n  c\n    |d\n\n«    e\n    f»");
        shift_tab(&mut app);
        assert_eq!(shown(&mut app), "a|b|\n  c\n|d\n\n«e\nf»");
        // Tab: lines for the selection over lines, a tab at the cursor, in one step.
        let mut app = open(&dir, "x|y\n«a\nb»");
        tab(&mut app);
        assert_eq!(shown(&mut app), "x   |y\n«    a\n    b»");
        undo(&mut app);
        assert_eq!(shown(&mut app), "x|y\n«a\nb»");
    }

    #[test]
    fn one_undo_step_restores_text_and_selections() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "«a\n  b»\nc|\n");
        indent(&mut app);
        indent(&mut app);
        shift_tab(&mut app);
        assert_eq!(shown(&mut app), "«    a\n    b»\n    c|\n");
        undo(&mut app);
        assert_eq!(shown(&mut app), "«        a\n        b»\n        c|\n");
        undo(&mut app);
        assert_eq!(shown(&mut app), "«    a\n    b»\n    c|\n");
        undo(&mut app);
        assert_eq!(shown(&mut app), "«a\n  b»\nc|\n");
        assert!(!app.active_buffer().unwrap().is_dirty());
        app.test_execute(Command::Redo);
        assert_eq!(shown(&mut app), "«    a\n    b»\n    c|\n");
    }

    #[test]
    fn shift_tab_in_the_find_widget_is_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "    a|b\n");
        app.test_execute(crate::command::Command::OpenReplace);
        assert_eq!(app.ui.focus, crate::app::Focus::Find);
        let field = app.find.field;
        shift_tab(&mut app);
        assert_ne!(app.find.field, field, "Shift+Tab switches the find widget's input");
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "    ab\n");
    }

    #[test]
    fn a_read_only_buffer_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "«a\nb»");
        app.active_mut().unwrap().0.read_only = Some("test".into());
        tab(&mut app);
        indent(&mut app);
        outdent(&mut app);
        shift_tab(&mut app);
        assert_eq!(shown(&mut app), "«a\nb»");
        assert!(!app.active_buffer().unwrap().is_dirty());
    }

    /// Indent, outdent and undo at the 1 MB file's 61k selections (31k lines), Tab and
    /// Shift+Tab at 31k selections over lines, each with a frame, within milestone 6's line-command budget (release only).
    #[test]
    fn milestone_indent_lines_budget_at_61k_selections() {
        let mut original = String::new();
        let mut i = 0;
        while original.len() < 1_000_000 {
            original.push_str(&format!("let item = value_{i}; // item\n\n"));
            i += 1;
        }
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path(), Buffer::from_str(&original));
        app.active_mut().unwrap().1.selections = Selections::single(Selection::cursor(ByteIdx(5)));
        let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
        let draw = |term: &mut Terminal<TestBackend>, app: &mut App| {
            term.draw(|f| crate::ui::render(f, app)).unwrap();
        };
        draw(&mut term, &mut app);
        app.test_execute(Command::SelectAllMatches);
        let count = app.group().active_tab().unwrap().view.selections.len();
        assert_eq!(count, 2 * i);
        let text = |app: &App| app.active_buffer().unwrap().rope.to_string();
        let mut timed = |app: &mut App, what: &str, f: &dyn Fn(&mut App)| {
            let n = app.group().active_tab().unwrap().view.selections.len();
            let t = Instant::now();
            f(app);
            draw(&mut term, app);
            let took = t.elapsed();
            println!("{what} at {n} selections: {took:?}");
            assert!(took < DEBUG_BOUND, "{what} took {took:?}");
            if !cfg!(debug_assertions) {
                assert!(took < BUDGET, "{what} too slow: {took:?}");
            }
        };
        timed(&mut app, "indent lines", &indent);
        assert!(text(&app).starts_with("    let item = value_0; // item\n\n    let item = value_1;"));
        timed(&mut app, "outdent lines", &outdent);
        assert_eq!(text(&app), original);
        timed(&mut app, "undo", &undo);
        assert!(text(&app).starts_with("    let item"));
        undo(&mut app);
        assert_eq!(text(&app), original);
        // Each line's selections reach down onto the blank line: Tab indents the lines.
        app.press(K::Down, M::SHIFT);
        timed(&mut app, "tab over lines", &tab);
        assert!(text(&app).starts_with("    let item = value_0; // item\n\n    let item = value_1;"));
        timed(&mut app, "shift+tab", &shift_tab);
        assert_eq!(text(&app), original);
    }
}

mod resize_pointer {
    use crossterm::event::{MouseButton, MouseEventKind as K};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::layout::{Divider, SplitDir};
    use crate::milestone_tests::test_app;
    use crate::terminal::Pointer;

    fn draw(app: &mut App, term: &mut Terminal<TestBackend>) {
        term.draw(|f| crate::ui::render(f, app)).unwrap();
    }

    fn divider(app: &App, dir: SplitDir) -> Divider {
        app.hits.dividers.iter().find(|d| d.id.dir == dir).unwrap().clone()
    }

    #[test]
    fn resize_pointer_over_borders_and_while_dragging() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path(), Buffer::from_str("hello\n"));
        let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
        app.ui.side_visible = true;
        app.ui.panel_visible = true;
        app.test_execute(Command::SplitRight);
        app.test_execute(Command::SplitDown);
        draw(&mut app, &mut term);

        let side = app.hits.regions.side.unwrap();
        let panel = app.hits.regions.panel.unwrap();
        let right = divider(&app, SplitDir::Right).rect;
        let down = divider(&app, SplitDir::Down).rect;
        let border = side.x + side.width - 1;
        for (x, y, want) in [
            (border, side.y + 3, Pointer::ColResize),
            (panel.x + 10, panel.y, Pointer::RowResize),
            (right.x, right.y + 2, Pointer::ColResize),
            (down.x + 2, down.y, Pointer::RowResize),
            (panel.x + 10, panel.y + 2, Pointer::Default),
            (right.x + 5, down.y + 3, Pointer::Default),
        ] {
            app.mouse(K::Moved, x, y);
            assert_eq!(app.pointer, want, "at ({x}, {y})");
        }

        // A drag keeps its arrow wherever the pointer goes, and drops it on release away from
        // the border.
        app.mouse(K::Down(MouseButton::Left), border, side.y + 3);
        app.mouse(K::Drag(MouseButton::Left), border + 15, side.y + 10);
        assert_eq!(app.pointer, Pointer::ColResize);
        app.mouse(K::Up(MouseButton::Left), border + 15, side.y + 10);
        draw(&mut app, &mut term);
        assert_eq!(app.hits.regions.side.unwrap().width, side.width + 15);
        app.mouse(K::Moved, border + 15, side.y + 10);
        assert_eq!(app.pointer, Pointer::ColResize, "the border followed the pointer");
        app.mouse(K::Moved, border + 20, side.y + 10);
        assert_eq!(app.pointer, Pointer::Default);

        // A text drag in the editor never shows one, even crossing a divider: it keeps the
        // I-beam.
        let text = app.hits.group(app.groups.active).unwrap().text;
        let right = divider(&app, SplitDir::Right).rect;
        app.mouse(K::Down(MouseButton::Left), text.x + 1, text.y);
        app.mouse(K::Drag(MouseButton::Left), right.x, right.y + 2);
        assert_eq!(app.pointer, Pointer::Text);
        app.mouse(K::Up(MouseButton::Left), right.x, right.y + 2);
    }
}

mod diff_open_file {
    use std::fs;
    use std::path::{Path, PathBuf};

    use crossterm::event::{KeyCode as K, MouseButton, MouseEventKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::{App, InitialFile};
    use crate::buffer::Buffer;
    use crate::buffer::pos;
    use crate::command::Command;
    use crate::diff_view::Pair;
    use crate::git::test_repo::{commit_all, init};
    use crate::milestone10_tests::dirs;
    use crate::workspace::Workspace;
    use crate::workspace::trust::TrustStore;

    /// `proj/a.txt` (20 lines) committed, then lines 5 and 15 changed on disk.
    fn project() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let (dir, root, state) = dirs();
        init(&root);
        let lines: Vec<String> = (0..20).map(|i| format!("line {i}")).collect();
        fs::write(root.join("a.txt"), lines.join("\n") + "\n").unwrap();
        commit_all(&root, "one");
        let mut changed = lines.clone();
        changed[5] = "five".into();
        changed[15] = "fifteen".into();
        fs::write(root.join("a.txt"), changed.join("\n") + "\n").unwrap();
        (dir, root, state)
    }

    async fn app(root: &Path, state: &Path, open: bool) -> App {
        let ws = Workspace::load(root.to_path_buf());
        let trust = TrustStore::load(state.join("trust.toml"));
        let initial = open.then(|| InitialFile {
            buffer: Buffer::open(&root.join("a.txt")).unwrap(),
            goto: None,
        });
        let mut app = App::new(ws, trust, initial, true);
        app.test_start();
        app.test_plain_whitespace();
        assert!(
            app.settle(|a| !a.git.running() && a.git.status.as_ref().is_some_and(|s| !s.entries.is_empty()))
                .await
        );
        app
    }

    /// The active text tab's cursor line.
    fn file_line(app: &App) -> usize {
        let buf = app.active_buffer().expect("a text tab");
        pos::line_of(
            &buf.rope,
            app.group().active_tab().unwrap().view.selections.primary().head,
        )
    }

    fn draw(app: &mut App) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(120, 30)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn diff_open_file_toggles_between_a_file_and_its_diff_at_the_same_line() {
        let (_dir, root, state) = project();
        let mut app = app(&root, &state, true).await;
        // The file at line 10 → its unstaged changes, on line 10 rather than the first change.
        app.test_execute(Command::GoToLine);
        app.type_text("11");
        app.press(K::Enter, crossterm::event::KeyModifiers::NONE);
        assert_eq!(file_line(&app), 10);
        app.test_execute(Command::ToggleChanges);
        assert!(app.settle(|a| a.diffs_settled()).await);
        let d = app.group().active_diff().expect("the diff tab");
        assert_eq!((d.pair, d.cursor_line()), (Pair::UNSTAGED, 10));
        draw(&mut app);

        // Down to line 12, then back to the file there.
        app.press(K::Down, crossterm::event::KeyModifiers::NONE);
        app.press(K::Down, crossterm::event::KeyModifiers::NONE);
        assert_eq!(app.group().active_diff().unwrap().cursor_line(), 12);
        app.test_execute(Command::ToggleChanges);
        assert_eq!(file_line(&app), 12);
        assert_eq!(app.group().tabs.len(), 2, "the file's own tab");

        // And again to the same diff tab (not a new one), at line 12.
        app.test_execute(Command::ToggleChanges);
        assert_eq!(app.group().tabs.len(), 2);
        assert_eq!(app.group().active_diff().unwrap().cursor_line(), 12);

        // The header's Open File button: the file at the diff's line (15).
        app.test_execute(Command::NextChange);
        assert_eq!(app.group().active_diff().unwrap().cursor_line(), 15);
        let term = draw(&mut app);
        let g = app.groups.active;
        let button = app
            .hits
            .group(g)
            .unwrap()
            .diff
            .as_ref()
            .unwrap()
            .open_file
            .expect("drawn");
        let drawn: String = (button.x..button.x + button.width)
            .map(|x| term.backend().buffer()[(x, button.y)].symbol().to_string())
            .collect();
        assert_eq!(drawn, " Open File ");
        app.mouse(MouseEventKind::Down(MouseButton::Left), button.x + 2, button.y);
        app.mouse(MouseEventKind::Up(MouseButton::Left), button.x + 2, button.y);
        assert_eq!(file_line(&app), 15);
        // The diff tab is still there for the toggle back.
        assert_eq!(app.group().tabs.len(), 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn diff_open_file_opens_a_file_not_yet_open_at_the_diffs_line() {
        let (_dir, root, state) = project();
        let mut app = app(&root, &state, false).await;
        app.open_diff(root.join("a.txt"), Pair::UNSTAGED);
        assert!(app.settle(|a| a.diffs_settled()).await);
        assert_eq!(app.group().active_diff().unwrap().cursor_line(), 5, "the first change");
        let term = draw(&mut app);
        drop(term);
        let g = app.groups.active;
        let button = app.hits.group(g).unwrap().diff.as_ref().unwrap().open_file.unwrap();
        app.mouse(MouseEventKind::Down(MouseButton::Left), button.x, button.y);
        assert!(app.settle(|a| a.active_buffer().is_some()).await);
        assert_eq!(app.active_buffer().unwrap().path, root.join("a.txt"));
        assert_eq!(file_line(&app), 5);

        // A file without changes: Toggle says so and stays.
        fs::write(root.join("b.txt"), "b\n").unwrap();
        commit_all(&root, "two");
        assert!(app.settle(|a| !a.git.running()).await);
        app.test_execute(Command::QuickOpen);
        app.type_text("b.txt");
        assert!(
            app.settle(|a| a.palette.as_ref().is_some_and(|p| !p.rows.is_empty()))
                .await
        );
        app.press(K::Enter, crossterm::event::KeyModifiers::NONE);
        assert!(
            app.settle(|a| a.active_buffer().is_some_and(|b| b.path.ends_with("b.txt")))
                .await
        );
        app.test_execute(Command::ToggleChanges);
        assert!(app.group().active_diff().is_none());
        assert_eq!(app.message.as_ref().unwrap().text, "b.txt has no changes");
    }
}

mod first_reveal {
    use std::fs;
    use std::path::Path;
    use std::time::Instant;

    use crossterm::event::{KeyCode as K, KeyModifiers as M};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use serde_json::json;

    use crate::app::{App, Focus};
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::git::test_repo::{commit_all, init};
    use crate::layout::SidePanel;
    use crate::lsp::fake::FakeLauncher;
    use crate::milestone9_tests::{location, lsp_project, problems_project};
    use crate::milestone10_tests::{dirs, open_file_app, settle_git};
    use crate::workspace::Workspace;
    use crate::workspace::trust::TrustStore;

    fn draw(app: &mut App, width: u16, height: u16) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    /// The screen's row `y` from column `x`, `width` cells, trimmed.
    fn text(term: &Terminal<TestBackend>, x: u16, y: u16, width: u16) -> String {
        let buf = term.backend().buffer();
        (x..x + width)
            .map(|x| buf[(x, y)].symbol())
            .collect::<String>()
            .trim()
            .to_string()
    }

    /// The bottom panel's first list row (below its border and tab strip).
    fn first_panel_row(app: &App, term: &Terminal<TestBackend>) -> String {
        let panel = app.hits.regions.panel.expect("the panel drawn");
        text(term, panel.x, panel.y + 2, panel.width)
    }

    /// The app on `root` with no file open (the trust store in `state`).
    fn open_app(root: &Path, state: &Path) -> App {
        let ws = Workspace::load(root.to_path_buf());
        let mut app = App::new(ws, TrustStore::load(state.join("trust.toml")), None, true);
        app.test_start();
        app.test_plain_whitespace();
        app
    }

    /// A repository with `n` committed files `f00.txt`… each modified since.
    fn many_changes(root: &Path, n: usize) {
        init(root);
        for i in 0..n {
            fs::write(root.join(format!("f{i:02}.txt")), "a\n").unwrap();
        }
        commit_all(root, "one");
        for i in 0..n {
            fs::write(root.join(format!("f{i:02}.txt")), "b\n").unwrap();
        }
    }

    /// The first Ctrl+Shift+G on a list longer than the view selects the first file before the
    /// view was ever drawn: the "Changes" header above it stays in view.
    #[tokio::test(flavor = "multi_thread")]
    async fn source_control_keeps_the_changes_header_in_view() {
        let (_d, root, state) = dirs();
        many_changes(&root, 30);
        let mut app = open_app(&root, &state);
        assert!(settle_git(&mut app, |s| s.entries.len() == 30).await);
        app.test_execute(Command::FocusScm);
        let term = draw(&mut app, 100, 20);
        let hit = app.hits.scm.clone().expect("the Source Control view drawn");
        assert!(hit.list.height < 31, "the list doesn't fit");
        let row = |y| text(&term, hit.list.x, hit.list.y + y, hit.list.width);
        assert!(row(0).contains("Changes"), "{:?}", row(0));
        assert!(row(1).contains("f00.txt"), "{:?}", row(1));
    }

    /// End before the Source Control view was ever drawn: the first draw scrolls the last file
    /// up to the bottom row (the reveal waits for the drawn height, it isn't dropped).
    #[tokio::test(flavor = "multi_thread")]
    async fn source_control_end_before_the_first_draw_shows_the_last_file() {
        let (_d, root, state) = dirs();
        many_changes(&root, 30);
        let mut app = open_app(&root, &state);
        assert!(settle_git(&mut app, |s| s.entries.len() == 30).await);
        app.test_execute(Command::FocusScm);
        app.press(K::End, M::NONE);
        draw(&mut app, 100, 20);
        let hit = app.hits.scm.clone().expect("the Source Control view drawn");
        let rows = app.scm.rows(app.git.status.as_ref().unwrap());
        let last = rows.len() - 1;
        assert_eq!(app.scm.selected_row(&rows), Some(last));
        assert!(hit.rows.len() < rows.len(), "the list doesn't fit");
        assert_eq!(
            hit.rows.last(),
            Some(&rows[last].key()),
            "the last file on the bottom row"
        );
    }

    /// The Explorer reveals the file opened at start (far down a long folder) before the tree
    /// was ever drawn: the first draw scrolls the least that shows it, its row at the bottom.
    #[tokio::test(flavor = "multi_thread")]
    async fn explorer_reveals_the_start_file_with_the_rows_above_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        for i in 0..60 {
            fs::write(root.join(format!("f{i:02}.txt")), "x\n").unwrap();
        }
        let path = root.join("f30.txt");
        let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&path).unwrap());
        app.test_start();
        assert!(
            app.settle(|a| a.explorer.selected.as_deref() == Some(path.as_path()))
                .await
        );
        draw(&mut app, 100, 20);
        let height = app.explorer.height;
        assert!(height > 1 && height < 30, "{height}");
        assert_eq!(app.explorer.scroll, 31 - height, "f30.txt on the bottom row");
    }

    /// The Search view's results selected (Down from the query, Down again) before the list was
    /// drawn: the file's row above its first match stays in view.
    #[tokio::test(flavor = "multi_thread")]
    async fn search_results_keep_the_file_row_in_view() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        fs::write(root.join("a.txt"), "needle\n".repeat(40)).unwrap();
        let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&root.join("a.txt")).unwrap());
        app.test_start();
        app.test_execute(Command::FindInFiles);
        app.type_text("needle");
        app.search_tick(Instant::now() + crate::search_view::DEBOUNCE);
        let want = app.search_view.query();
        assert!(
            app.settle(|a| a.search.as_ref().is_some_and(|r| r.done && r.query == want))
                .await
        );
        app.press(K::Down, M::NONE);
        app.press(K::Down, M::NONE);
        let term = draw(&mut app, 100, 20);
        let hit = app.hits.search.clone().expect("the Search view drawn");
        assert!(hit.list.height < 41, "the list doesn't fit");
        let results = app.search.as_ref().unwrap();
        assert_eq!(app.search_view.selected_row(results), Some(1));
        assert_eq!(app.search_view.scroll(results), 0);
        let row = text(&term, hit.list.x, hit.list.y, hit.list.width);
        assert!(row.contains("a.txt"), "{row:?}");
    }

    /// Cmd+Shift+M then Down before the Problems list was drawn: its first file's row stays in
    /// view above the selected problem.
    #[tokio::test(flavor = "multi_thread")]
    async fn problems_keep_the_file_row_in_view() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _fake, _root) = problems_project(dir.path()).await;
        // Four list rows for the fixture's six.
        app.ui.panel_height = 6;
        app.test_execute(Command::ToggleProblems);
        assert_eq!(app.ui.focus, Focus::Panel);
        app.press(K::Down, M::NONE);
        let term = draw(&mut app, 130, 30);
        assert!(
            first_panel_row(&app, &term).starts_with("a.cpp"),
            "{:?}",
            first_panel_row(&app, &term)
        );
        app.shutdown_servers().await;
    }

    /// End before the Problems list was drawn: the first draw shows the last problem on the
    /// bottom row.
    #[tokio::test(flavor = "multi_thread")]
    async fn problems_end_before_the_first_draw_shows_the_last_row() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _fake, _root) = problems_project(dir.path()).await;
        app.ui.panel_height = 6;
        app.test_execute(Command::ToggleProblems);
        app.press(K::End, M::NONE);
        draw(&mut app, 130, 30);
        let files = crate::problems::files(&app.lsp.diagnostics, &app.buffers);
        let rows = crate::grouped::row_count(&files);
        let height = app.problems.list.height;
        assert!(height > 1 && height < rows, "{height} of {rows}");
        assert_eq!(app.problems.list.selected_row(&files), Some(rows - 1));
        assert_eq!(
            app.problems.list.scroll(&files),
            rows - height,
            "the last row at the bottom"
        );
        app.shutdown_servers().await;
    }

    /// Shift+F12's answer fills the Locations list and selects its first place before the panel
    /// was ever drawn: the file's row above it stays in view.
    #[tokio::test(flavor = "multi_thread")]
    async fn locations_keep_the_file_row_in_view() {
        let dir = tempfile::tempdir().unwrap();
        let text = "int target = 1;\n".repeat(8);
        let (mut app, fake, root) = lsp_project(dir.path(), &[("a.cpp", &text)], true).await;
        let a = root.join("a.cpp");
        let places: Vec<_> = (0..8).map(|line| location(&a, line, 4, 10)).collect();
        fake.respond("textDocument/references", json!(places));
        app.ui.panel_height = 6;
        app.press(K::F(12), M::SHIFT);
        assert!(app.settle(|a| a.locations.is_some()).await);
        assert!(app.settle(|a| a.locations.as_ref().unwrap().unread().is_empty()).await);
        let term = draw(&mut app, 130, 30);
        assert!(
            first_panel_row(&app, &term).starts_with("a.cpp"),
            "{:?}",
            first_panel_row(&app, &term)
        );
        let l = app.locations.as_ref().unwrap();
        assert_eq!(l.list.selected_row(&l.files), Some(1));
        app.shutdown_servers().await;
    }

    /// "Tools: Show" then Down before the Tools view was drawn: the first row stays in view.
    #[tokio::test(flavor = "multi_thread")]
    async fn tools_view_keeps_the_first_row_in_view() {
        let dir = tempfile::tempdir().unwrap();
        let fake = FakeLauncher::new(Default::default());
        let (mut app, _root) = crate::tools_tests::tools_app(dir.path(), &fake, false);
        for _ in 0..6 {
            crate::tools_tests::run_ended(&mut app, "ok").await;
        }
        app.test_execute(Command::ShowTools);
        app.press(K::Down, M::NONE);
        let term = draw(&mut app, 100, 8);
        let hit = app.hits.tools.clone().expect("the Tools view drawn");
        assert!(
            (hit.list.height as usize) < app.tools_rows().len(),
            "the list doesn't fit"
        );
        let rows = app.tools_rows();
        assert_eq!(app.tools_view.selected_row(&rows), Some(1));
        assert_eq!(app.tools_view.scroll(&rows), 0);
        assert_eq!(hit.rows.first(), Some(&rows[0].key()));
        drop(term);
    }

    /// End before the Tools view was drawn: the first draw shows the last row at the bottom.
    #[tokio::test(flavor = "multi_thread")]
    async fn tools_view_end_before_the_first_draw_shows_the_last_row() {
        let dir = tempfile::tempdir().unwrap();
        let fake = FakeLauncher::new(Default::default());
        let (mut app, _root) = crate::tools_tests::tools_app(dir.path(), &fake, false);
        for _ in 0..6 {
            crate::tools_tests::run_ended(&mut app, "ok").await;
        }
        app.test_execute(Command::ShowTools);
        app.press(K::End, M::NONE);
        draw(&mut app, 100, 8);
        let hit = app.hits.tools.clone().expect("the Tools view drawn");
        let rows = app.tools_rows();
        assert_eq!(app.tools_view.selected_row(&rows), Some(rows.len() - 1));
        assert!(hit.rows.len() < rows.len(), "the list doesn't fit");
        assert_eq!(hit.rows.last(), Some(&rows[rows.len() - 1].key()));
    }

    /// End in the Git History section before it was drawn: the first draw shows the last
    /// commit on the bottom row.
    #[tokio::test(flavor = "multi_thread")]
    async fn git_history_end_before_the_first_draw_shows_the_last_commit() {
        let (_d, root, state) = dirs();
        init(&root);
        for i in 0..20 {
            fs::write(root.join("a.txt"), format!("{i}\n")).unwrap();
            commit_all(&root, &format!("c{i}"));
        }
        let mut app = open_file_app(&root, &state, "a.txt");
        assert!(
            app.settle(|a| !a.git.running() && !a.git_history.loading && a.git_history.commits.len() == 20)
                .await
        );
        app.ui.focus = Focus::SidePanel;
        app.ui.side_panel = SidePanel::Explorer;
        app.git_history.set_focused(true);
        app.press(K::End, M::NONE);
        assert_eq!(app.git_history.selected_row(), Some(19));
        draw(&mut app, 100, 30);
        let height = app.git_history.height;
        assert!(height > 1 && height < 20, "{height}");
        assert_eq!(
            app.git_history.scroll(),
            20 - height,
            "the last commit on the bottom row"
        );
    }

    /// Down twice in the Git History section before it was drawn: the newest commit stays in
    /// view above the selected one.
    #[tokio::test(flavor = "multi_thread")]
    async fn git_history_keeps_the_first_commit_in_view() {
        let (_d, root, state) = dirs();
        init(&root);
        for i in 0..20 {
            fs::write(root.join("a.txt"), format!("{i}\n")).unwrap();
            commit_all(&root, &format!("c{i}"));
        }
        let mut app = open_file_app(&root, &state, "a.txt");
        assert!(
            app.settle(|a| !a.git.running() && !a.git_history.loading && a.git_history.commits.len() == 20)
                .await
        );
        app.ui.focus = Focus::SidePanel;
        app.ui.side_panel = SidePanel::Explorer;
        app.git_history.set_focused(true);
        app.press(K::Down, M::NONE);
        app.press(K::Down, M::NONE);
        draw(&mut app, 100, 30);
        assert!(
            app.git_history.height > 1 && app.git_history.height < 20,
            "{}",
            app.git_history.height
        );
        assert_eq!(app.git_history.selected_row(), Some(1));
        assert_eq!(app.git_history.scroll(), 0);
    }
}

mod cursor_style {
    use std::fs;
    use std::path::PathBuf;

    use crossterm::event::{KeyCode as K, KeyModifiers as M};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::Modifier;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::config::settings;
    use crate::edit::CursorStyle;

    /// An app on `<dir>/ws` whose `.workspace` holds `workspace`, the user's `settings.toml`
    /// `[settings]` + `user`, with `a.txt` (two lines `ab`) open and a cursor after each `a`
    /// (the primary on line 0).
    fn open_app(dir: &tempfile::TempDir, user: &str, workspace: &str) -> (App, PathBuf) {
        let base = crate::workspace::normalize(dir.path());
        let user_file = base.join("config").join(settings::FILE_NAME);
        fs::create_dir_all(user_file.parent().unwrap()).unwrap();
        fs::write(&user_file, format!("[settings]\n{user}")).unwrap();
        let root = base.join("ws");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(".workspace"), workspace).unwrap();
        let path = root.join("a.txt");
        fs::write(&path, "ab\nab\n").unwrap();
        let loaded = settings::load(&user_file);
        assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
        let ws = crate::workspace::Workspace::load(root.clone()).with_user_settings(loaded.overrides);
        let trust = crate::workspace::trust::TrustStore::load(base.join("trust.toml"));
        let initial = crate::app::InitialFile {
            buffer: Buffer::open(&path).unwrap(),
            goto: None,
        };
        let mut app = App::new(ws, trust, Some(initial), true);
        app.enable_file_watching();
        app.test_plain_whitespace();
        app.test_start();
        app.press(K::Right, M::NONE);
        app.test_execute(Command::AddCursorBelow);
        (app, root)
    }

    /// Line `line`'s second cell (the cursor's, on `b`) as drawn: symbol, modifiers, underline
    /// colour.
    fn cursor_cell(app: &mut App, line: u16) -> (String, Modifier, Option<ratatui::style::Color>) {
        let mut term = Terminal::new(TestBackend::new(60, 10)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        let text = app.hits.groups[0].text;
        let c = &term.backend().buffer()[(text.x + 1, text.y + line)];
        (c.symbol().to_string(), c.modifier, Some(c.underline_color))
    }

    /// What `sync_cursor_shape` sends (as `run` does each turn).
    fn sent(app: &mut App) -> String {
        let mut out = Vec::new();
        app.sync_cursor_shape(&mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn line_by_default_draws_secondary_cursors_underlined() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "", "");
        assert_eq!(
            (app.settings.cursor_style, app.settings.cursor_blinking),
            (CursorStyle::Line, true)
        );
        let colour = app.theme.get("editor.cursor.secondaryUnderline").underline_color;
        assert!(colour.is_some());
        let (sym, modifier, underline) = cursor_cell(&mut app, 1);
        assert_eq!(sym, "b", "the char stays readable");
        assert!(modifier.contains(Modifier::UNDERLINED) && !modifier.contains(Modifier::REVERSED));
        assert_eq!(underline, colour);
        let (_, primary, _) = cursor_cell(&mut app, 0);
        assert!(
            !primary.contains(Modifier::UNDERLINED),
            "the terminal cursor marks the primary"
        );
        assert_eq!(sent(&mut app), "", "enter already sent the shape");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn each_style_draws_its_secondary_cursor() {
        for (style, reversed) in [("line", false), ("underline", false), ("block", true)] {
            let dir = tempfile::tempdir().unwrap();
            let (mut app, _) = open_app(&dir, &format!("cursor_style = \"{style}\"\n"), "");
            let (sym, modifier, _) = cursor_cell(&mut app, 1);
            assert_eq!(sym, "b", "{style}");
            assert_eq!(modifier.contains(Modifier::REVERSED), reversed, "{style}");
            assert_eq!(modifier.contains(Modifier::UNDERLINED), !reversed, "{style}");
            // At a line's end too (an empty cell).
            app.press(K::End, M::NONE);
            let mut term = Terminal::new(TestBackend::new(60, 10)).unwrap();
            term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
            let text = app.hits.groups[0].text;
            let end = term.backend().buffer()[(text.x + 2, text.y + 1)].modifier;
            assert_eq!(end.contains(Modifier::REVERSED), reversed, "{style} at the end");
            assert_eq!(end.contains(Modifier::UNDERLINED), !reversed, "{style} at the end");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_workspace_reload_resends_the_cursor_shape() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root) = open_app(&dir, "cursor_blinking = false\n", "");
        assert_eq!(sent(&mut app), "");
        // A reload that changes another setting sends nothing.
        fs::write(root.join(".workspace"), "[settings]\ntab_width = 2\n").unwrap();
        assert!(app.settle(|a| a.settings.tab_width == 2).await);
        assert_eq!(sent(&mut app), "", "the shape didn't change");
        fs::write(root.join(".workspace"), "[settings]\ncursor_style = \"block\"\n").unwrap();
        assert!(app.settle(|a| a.settings.cursor_style == CursorStyle::Block).await);
        assert_eq!(sent(&mut app), "\x1b[2 q", "a steady block: the user's blinking kept");
        assert_eq!(sent(&mut app), "", "once");
        assert!(cursor_cell(&mut app, 1).1.contains(Modifier::REVERSED));

        fs::write(
            root.join(".workspace"),
            "[settings]\ncursor_style = \"underline\"\ncursor_blinking = true\n",
        )
        .unwrap();
        assert!(app.settle(|a| a.settings.cursor_style == CursorStyle::Underline).await);
        assert_eq!(sent(&mut app), "\x1b[3 q");
        // Reloaded with neither key: the user's settings again.
        fs::write(root.join(".workspace"), "").unwrap();
        assert!(app.settle(|a| a.settings.cursor_style == CursorStyle::Line).await);
        assert_eq!(sent(&mut app), "\x1b[6 q");
    }

    /// A task's DECSCUSR is taken by its own terminal (`vt100`): nothing of it shows, and jed's
    /// shape is left alone (task output never reaches the real terminal).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_tasks_cursor_shape_request_is_not_forwarded() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = crate::milestone12_tests::dirs(&dir);
        let tasks = "[tasks.shape]\ncommand = \"printf 'a\\\\033[2 qb\\\\n'\"\n";
        let mut app = crate::milestone12_tests::open_app(&root, &state, Some(tasks));
        let id = app.run_task("shape").unwrap();
        assert!(crate::milestone12_tests::settle_ended(&mut app, id).await);
        let contents = app.tasks.get(id).unwrap().screen().screen().contents();
        assert!(contents.starts_with("ab\n"), "{contents:?}");
        assert_eq!(sent(&mut app), "", "jed's shape kept");
    }

    /// A focused shell tab's program's DECSCUSR reaches the terminal; its reset (`CSI 0 q`), or
    /// the palette taking the keys, brings back the settings' shape (a blinking line).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_shells_cursor_shape_is_passed_through_while_it_has_the_cursor() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "", "");
        app.tasks.shell = jterm::testing::fake_shell();
        app.new_shell_in_editor();
        assert!(
            app.settle(|a| a.group().active_shell().is_some_and(|t| t.run.status().is_running()))
                .await
        );
        let program = |app: &App, bytes: &[u8]| app.group().active_shell().unwrap().run.screen().process(bytes);
        let mut term = Terminal::new(TestBackend::new(60, 10)).unwrap();
        let mut frame = |app: &mut App| {
            term.draw(|f| crate::ui::render(f, app)).unwrap();
            sent(app)
        };
        assert_eq!(frame(&mut app), "", "no shape asked for");
        program(&app, b"\x1b[2 q");
        assert_eq!(frame(&mut app), "\x1b[2 q", "a steady block");
        assert_eq!(frame(&mut app), "", "once");
        app.test_execute(Command::ShowCommands);
        assert_eq!(frame(&mut app), "\x1b[5 q", "the palette has the cursor");
        app.palette = None;
        assert_eq!(frame(&mut app), "\x1b[2 q", "the shell again");
        program(&app, b"\x1b[0 q");
        assert_eq!(frame(&mut app), "\x1b[5 q", "reset: the settings' shape");
    }
}

mod move_tabs {
    use std::fs;
    use std::path::PathBuf;

    use crossterm::event::{KeyCode as K, KeyModifiers as M};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::{App, Focus, InitialFile};
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::diff_view::Pair;
    use crate::group::Tab;
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    fn to_next(app: &mut App) {
        app.test_execute(Command::MoveTabToNextGroup);
    }

    fn to_previous(app: &mut App) {
        app.test_execute(Command::MoveTabToPreviousGroup);
    }

    /// A workspace with `names` (40 numbered lines each), the first open, the others opened
    /// after it in the same group (the last active).
    fn open_app(dir: &tempfile::TempDir, names: &[&str]) -> (App, PathBuf) {
        let root = workspace::normalize(dir.path());
        for name in names {
            let text: String = (1..=40).map(|i| format!("{name} {i}\n")).collect();
            fs::write(root.join(name), text).unwrap();
        }
        let buffer = Buffer::open(&root.join(names[0])).unwrap();
        let ws = Workspace::load(root.clone());
        let trust = TrustStore::load(root.join("trust.toml"));
        let mut app = App::new(ws, trust, Some(InitialFile { buffer, goto: None }), true);
        app.test_start();
        for name in &names[1..] {
            app.test_open(Buffer::open(&root.join(name)).unwrap());
        }
        (app, root)
    }

    /// Each group's tabs (file names, `diff:` + name for a diff tab) in reading order.
    fn layout(app: &App) -> Vec<Vec<String>> {
        let name = |t: &Tab| match t {
            Tab::Text(t) => app.buffers.get(t.buffer).unwrap().name(),
            Tab::Diff(d) => format!("diff:{}", d.path.file_name().unwrap().to_string_lossy()),
            Tab::Hex(h) => format!("hex:{}", h.name()),
            Tab::Image(i) => format!("image:{}", i.name()),
            Tab::Markdown(m) => m.title(),
            Tab::Shell(s) => format!("shell:{}", s.title),
        };
        app.groups
            .ids()
            .into_iter()
            .map(|g| app.groups.get(g).unwrap().tabs.iter().map(name).collect())
            .collect()
    }

    fn active_name(app: &App) -> String {
        app.active_buffer().unwrap().name()
    }

    /// The active view's primary head (byte), top line and left column.
    fn view_state(app: &App) -> (usize, usize, usize) {
        let v = &app.group().active_tab().unwrap().view;
        (v.selections.primary().head.0, v.top_line(), v.left_col)
    }

    fn draw(app: &mut App, w: u16) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(w, 20)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn into_the_next_group_splits_right_keeping_the_view_and_back_closes_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, &["a.txt", "b.txt"]);
        draw(&mut app, 80);
        // A place in b.txt: line 30 (scrolled), a selection.
        for _ in 0..29 {
            app.press(K::Down, M::NONE);
        }
        app.press(K::Right, M::SHIFT);
        draw(&mut app, 80);
        let before = view_state(&app);
        assert!(before.1 > 0, "scrolled");
        let first = app.groups.active;

        to_next(&mut app);
        assert_eq!(layout(&app), [vec!["a.txt"], vec!["b.txt"]]);
        assert_ne!(app.groups.active, first, "the new group has the focus");
        assert_eq!(app.groups.ids()[1], app.groups.active, "split to the right");
        assert_eq!((active_name(&app), view_state(&app)), ("b.txt".into(), before));
        let sel = app.group().active_tab().unwrap().view.selections.primary();
        assert_ne!(sel.anchor, sel.head, "the selection kept");
        assert_eq!(app.ui.focus, Focus::Editor);

        // Its group's only tab with no group to the right: nothing.
        to_next(&mut app);
        assert_eq!(layout(&app), [vec!["a.txt"], vec!["b.txt"]]);

        // Back into the first group, right of its active tab; the emptied group closes.
        to_previous(&mut app);
        assert_eq!(layout(&app), [vec!["a.txt", "b.txt"]]);
        assert_eq!((app.groups.active, active_name(&app)), (first, "b.txt".into()));
        assert_eq!(view_state(&app), before);
        // No previous group: nothing.
        to_previous(&mut app);
        assert_eq!(layout(&app), [vec!["a.txt", "b.txt"]]);
        // Undo still works on the moved tab's buffer.
        app.type_text("x");
        app.test_execute(Command::Undo);
        assert!(!app.active_buffer().unwrap().is_dirty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn groups_in_reading_order_landing_right_of_the_active_tab() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, &["a", "b", "c", "d", "e"]);
        // From the explorer: the tab moves and the editor gets the focus.
        app.test_execute(Command::FocusExplorer);
        assert_eq!(app.ui.focus, Focus::SidePanel);
        to_next(&mut app);
        assert_eq!(app.ui.focus, Focus::Editor);
        assert_eq!(layout(&app), [vec!["a", "b", "c", "d"], vec!["e"]]);
        app.test_execute(Command::FocusGroup(1));
        to_next(&mut app);
        assert_eq!(layout(&app), [vec!["a", "b", "c"], vec!["e", "d"]]);

        // Into the second group with its first tab active: right of it, not at the end.
        app.test_execute(Command::PrevTab);
        assert_eq!(active_name(&app), "e");
        app.test_execute(Command::FocusGroup(1));
        to_next(&mut app);
        assert_eq!(layout(&app), [vec!["a", "b"], vec!["e", "c", "d"]]);
        assert_eq!(active_name(&app), "c");

        // The second group's next is a new third one; the third's previous is the second.
        to_next(&mut app);
        assert_eq!(layout(&app), [vec!["a", "b"], vec!["e", "d"], vec!["c"]]);
        to_previous(&mut app);
        assert_eq!(layout(&app), [vec!["a", "b"], vec!["e", "d", "c"]]);
        assert_eq!(
            (app.groups.ids()[1], active_name(&app)),
            (app.groups.active, "c".into())
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_only_tab_of_the_only_group_stays_put() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, &["a.txt"]);
        to_next(&mut app);
        to_previous(&mut app);
        assert_eq!(layout(&app), [vec!["a.txt"]]);
        assert_eq!(app.groups.len(), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn into_a_group_showing_the_buffer_that_tab_takes_the_moved_view() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, &["a.txt", "b.txt"]);
        // Split: the second group shows b.txt too; back in the first, b.txt's cursor moves
        // elsewhere and it moves right.
        app.test_execute(Command::SplitRight);
        let second = app.groups.active;
        app.test_execute(Command::FocusGroup(1));
        let first = app.groups.active;
        app.press(K::Down, M::NONE);
        app.press(K::Down, M::NONE);
        let moved = view_state(&app);

        to_next(&mut app);
        assert_eq!(layout(&app), [vec!["a.txt"], vec!["b.txt"]]);
        assert_eq!(app.groups.active, second);
        assert_eq!(view_state(&app), moved, "the moved view, not the one that was there");
        assert_eq!(app.groups.tabs_showing(app.group().active_tab().unwrap().buffer), 1);

        // a.txt, the first group's last tab: its group closes.
        app.test_execute(Command::FocusGroup(1));
        assert_eq!(app.groups.active, first);
        to_next(&mut app);
        assert_eq!(layout(&app), [vec!["b.txt", "a.txt"]]);
        assert_eq!((app.groups.active, active_name(&app)), (second, "a.txt".into()));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn diff_tabs_move_too() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root) = open_app(&dir, &["a.txt", "b.txt"]);
        app.open_diff(root.join("a.txt"), Pair::SAVED);
        let diff = |app: &App| app.group().active_diff().map(|d| (d.id, d.path.clone(), d.pair));
        let before = diff(&app).expect("a diff tab");
        app.group_mut().active_diff_mut().unwrap().left_col = 3;

        to_next(&mut app);
        assert_eq!(layout(&app), [vec!["a.txt", "b.txt"], vec!["diff:a.txt"]]);
        assert_eq!(diff(&app), Some(before), "the same tab");
        assert_eq!(app.group().active_diff().unwrap().left_col, 3);
        assert!(
            app.settle(|a| a.group().active_diff().unwrap().doc.is_some()).await,
            "it loads"
        );
        to_previous(&mut app);
        assert_eq!(layout(&app), [vec!["a.txt", "b.txt", "diff:a.txt"]]);
        assert!(app.group().active_diff().is_some());
    }

    fn move_left(app: &mut App) {
        app.test_execute(Command::MoveTabLeft);
    }

    fn move_right(app: &mut App) {
        app.test_execute(Command::MoveTabRight);
    }

    /// The tab bar's row as drawn.
    fn tab_bar(term: &Terminal<TestBackend>) -> String {
        let buf = term.backend().buffer();
        (0..buf.area.width).map(|x| buf[(x, 0)].symbol()).collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn left_and_right_swap_with_a_neighbour_without_wrapping() {
        let dir = tempfile::tempdir().unwrap();
        let names = ["one.txt", "two.txt", "three.txt", "four.txt", "five.txt", "six.txt"];
        let (mut app, _) = open_app(&dir, &names);
        app.press(K::Down, M::NONE);
        let view = view_state(&app);
        // six.txt is last: right does nothing.
        move_right(&mut app);
        assert_eq!(layout(&app)[0], names);
        move_left(&mut app);
        move_left(&mut app);
        assert_eq!(
            layout(&app)[0],
            ["one.txt", "two.txt", "three.txt", "six.txt", "four.txt", "five.txt"]
        );
        assert_eq!((app.group().active, active_name(&app)), (3, "six.txt".into()));
        assert_eq!(view_state(&app), view);
        for _ in 0..5 {
            move_left(&mut app);
        }
        assert_eq!(layout(&app)[0][0], "six.txt", "stops at the start");
        assert_eq!(app.group().active, 0);

        // In a tab bar too narrow for all of them, the moved tab stays in view.
        let term = draw(&mut app, 40);
        assert!(tab_bar(&term).contains("six.txt"), "{}", tab_bar(&term));
        for _ in 0..5 {
            move_right(&mut app);
        }
        assert_eq!(layout(&app)[0][5], "six.txt");
        let term = draw(&mut app, 40);
        assert!(tab_bar(&term).contains("six.txt"), "{}", tab_bar(&term));
    }
}

mod text_field_keys {
    use std::path::PathBuf;

    use crossterm::event::{KeyCode as K, KeyModifiers as M};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::command::{Command, Motion};
    use crate::config::keymap::{self, Keymap, Platform};

    /// An app on `<dir>/ws` with `a.txt` (`text`) open, the cursor at its start.
    fn open_app(dir: &tempfile::TempDir, text: &str) -> (App, PathBuf) {
        let root = crate::workspace::normalize(dir.path()).join("ws");
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("a.txt");
        std::fs::write(&path, text).unwrap();
        let ws = crate::workspace::Workspace::load(root.clone());
        let trust = crate::workspace::trust::TrustStore::load(dir.path().join("trust.toml"));
        let initial = crate::app::InitialFile {
            buffer: Buffer::open(&path).unwrap(),
            goto: None,
        };
        let mut app = App::new(ws, trust, Some(initial), true);
        app.test_start();
        app.test_plain_whitespace();
        (app, root)
    }

    fn query(app: &App) -> (&str, usize) {
        (app.find.query.text.as_str(), app.find.query.cursor)
    }

    fn match_count(app: &App) -> usize {
        app.find.matches().len()
    }

    /// The commands that move a field's cursor to its start (the editor's line start and file
    /// start), then to its end, each with its selecting twin.
    fn start_cmds() -> [(Command, Command); 2] {
        [
            (motion(Motion::LineStart, false), motion(Motion::LineStart, true)),
            (motion(Motion::DocStart, false), motion(Motion::DocStart, true)),
        ]
    }

    fn end_cmds() -> [(Command, Command); 2] {
        [
            (motion(Motion::LineEnd, false), motion(Motion::LineEnd, true)),
            (motion(Motion::DocEnd, false), motion(Motion::DocEnd, true)),
        ]
    }

    fn motion(motion: Motion, select: bool) -> Command {
        Command::Move { motion, select }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_keys_shift_home_then_typing_replaces_the_find_query() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "foo bar foo baz\n");
        app.test_execute(Command::OpenFind);
        assert_eq!(
            (query(&app), match_count(&app)),
            (("foo", 3), 2),
            "seeded from the word"
        );
        app.press(K::End, M::NONE);
        assert_eq!(app.find.query.selection(), None, "End collapses the opening selection");
        app.press(K::Home, M::SHIFT);
        assert_eq!(app.find.query.selection(), Some(0..3));
        app.type_text("ba");
        assert_eq!((query(&app), match_count(&app)), (("ba", 2), 2), "bar and baz");
        app.press(K::Left, M::SHIFT);
        app.type_text("r");
        assert_eq!((query(&app), match_count(&app)), (("br", 2), 0));
        // Shift+Left twice then Right: collapsed to the selection's end.
        app.press(K::Left, M::SHIFT);
        app.press(K::Left, M::SHIFT);
        app.press(K::Right, M::NONE);
        assert_eq!((query(&app), app.find.query.selection()), (("br", 2), None));
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "foo bar foo baz\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_keys_line_start_and_end_keys_in_the_find_widget() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "x\n");
        app.test_execute(Command::OpenFind);
        app.type_text("ab");
        for (go, select) in start_cmds() {
            app.press(K::End, M::NONE);
            app.press_field_key(go);
            assert_eq!(query(&app), ("ab", 0), "{go:?}");
            app.press_field_key(select);
            assert_eq!(app.find.query.selection(), None, "{go:?}: already there");
        }
        for (go, select) in end_cmds() {
            app.press(K::Home, M::NONE);
            app.press_field_key(select);
            assert_eq!(
                (query(&app), app.find.query.selection()),
                (("ab", 2), Some(0..2)),
                "{go:?}"
            );
            app.press_field_key(go);
            assert_eq!((query(&app), app.find.query.selection()), (("ab", 2), None), "{go:?}");
        }
        assert_eq!(
            app.active_buffer().unwrap().rope.to_string(),
            "x\n",
            "the editor untouched"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_keys_home_end_and_word_delete_in_the_search_query() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "x\n");
        app.test_execute(Command::FindInFiles);
        app.type_text("foo.bar baz");
        app.press_field_key(Command::DeleteWordLeft);
        assert_eq!(app.search_view.query.text, "foo.bar ");
        app.press_field_key(Command::DeleteWordLeft);
        assert_eq!(app.search_view.query.text, "foo.");
        app.press(K::Home, M::NONE);
        app.type_text("<");
        app.press(K::End, M::NONE);
        app.type_text(">");
        assert_eq!(app.search_view.query.text, "<foo.>");
        app.press_field_key(motion(Motion::WordLeft, false));
        app.press_field_key(Command::DeleteWordRight);
        assert_eq!(
            app.search_view.query.text, "<foo",
            "the punctuation run `.>` after the cursor"
        );
        assert!(app.search_view.deadline().is_some(), "an edit re-searches");
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "x\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_keys_select_all_copy_cut_in_the_find_widget() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "needle hay\n");
        app.test_execute(Command::OpenFind);
        app.press(K::End, M::NONE);
        // Nothing selected: Cmd+C copies nothing (not the editor's whole line).
        app.press_field_key(Command::Copy);
        assert_eq!(app.clipboard.read().unwrap(), "");
        app.press_field_key(Command::SelectAll);
        app.press_field_key(Command::Copy);
        assert_eq!(app.clipboard.read().unwrap(), "needle");
        assert_eq!(query(&app), ("needle", 6));
        app.press_field_key(motion(Motion::WordLeft, false));
        app.press(K::Right, M::SHIFT);
        app.press_field_key(Command::Cut);
        assert_eq!(app.clipboard.read().unwrap(), "n");
        assert_eq!(query(&app), ("eedle", 0));
        assert_eq!(match_count(&app), 1);
        if let Some(paste) = app.keymap.binding_for(Command::Paste) {
            // Where the editor binds Paste (Ctrl+V; macOS leaves Cmd+V to the terminal) the field takes it.
            app.press(K::End, M::NONE);
            app.press(paste.code, paste.mods);
            assert_eq!(query(&app), ("eedlen", 6));
        }
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "needle hay\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_keys_keybindings_toml_rebinds_apply_in_a_field() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "xyz\n");
        let config = dir.path().join(keymap::FILE_NAME);
        // A global binding of the editor's line start, and line end bound in the find context.
        let toml = "[[binding]]\nkey = \"ctrl+y\"\ncommand = \"cursor.home\"\n\n\
                    [[binding]]\nkey = \"ctrl+k\"\ncommand = \"cursor.end\"\ncontext = \"find\"\n";
        std::fs::write(&config, toml).unwrap();
        let (km, errors) = Keymap::load(&config, Platform::current());
        assert!(errors.is_empty(), "{errors:?}");
        app.set_keymap(km, errors);
        // The editor's cursor at its line's end, so a line start run on it would show.
        app.press(K::End, M::NONE);
        app.press(K::Char('y'), M::CONTROL);
        let head = app.group().active_tab().unwrap().view.selections.primary().head;
        assert_eq!(head.0, 0, "ctrl+y is the editor's line start too");
        // (End lost cursor.end, rebound in the find context: Right moves the editor back.)
        for _ in 0..3 {
            app.press(K::Right, M::NONE);
        }
        app.test_execute(Command::OpenFind);
        let head = app.group().active_tab().unwrap().view.selections.primary().head;
        assert_eq!(head.0, 3);
        app.type_text("ab");
        app.press(K::Home, M::NONE);
        assert_eq!(query(&app), ("ab", 2), "Home lost the command");
        app.press(K::Char('y'), M::CONTROL);
        assert_eq!(query(&app), ("ab", 0));
        app.press(K::Char('k'), M::CONTROL);
        assert_eq!(query(&app), ("ab", 2));
        let after = app.group().active_tab().unwrap().view.selections.primary().head;
        assert_eq!(after, head, "the editor's cursor stayed");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_keys_in_the_palette_and_a_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "x\n");
        app.test_execute(Command::QuickOpen);
        app.type_text("src main");
        app.press_field_key(Command::DeleteWordLeft);
        assert_eq!(app.palette.as_ref().unwrap().field.text, "src ");
        app.press(K::Home, M::SHIFT);
        app.type_text("lib");
        assert_eq!(app.palette.as_ref().unwrap().field.text, "lib");
        app.press(K::Esc, M::NONE);

        // A prompt's field: the explorer's Rename (F2 on the open file's row), its name prefilled.
        app.test_execute(Command::FocusExplorer);
        assert!(app.settle(|a| !a.explorer.rows().is_empty()).await);
        app.press(K::Home, M::NONE);
        app.press(K::F(2), M::NONE);
        assert!(
            app.prompt.is_none() && app.inline_rename.is_some(),
            "the row's name is edited in place"
        );
        app.press(K::Home, M::NONE);
        app.press(K::Right, M::SHIFT);
        app.type_text("b");
        app.press_field_key(motion(Motion::WordRight, false));
        app.press_field_key(motion(Motion::WordRight, false));
        app.press(K::End, M::SHIFT);
        let field = || app.inline_rename.as_ref().unwrap().field.clone();
        assert!(field().text == "b.txt" && field().selection().is_none());
        app.press_field_key(motion(Motion::WordLeft, false));
        app.press(K::End, M::SHIFT);
        app.press(K::Backspace, M::NONE);
        assert_eq!(app.inline_rename.as_ref().unwrap().field.text, "b.");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_keys_the_selected_range_is_drawn_selected() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "x\n");
        app.test_execute(Command::OpenFind);
        app.type_text("qwerty");
        app.press(K::Left, M::NONE);
        app.press(K::Left, M::SHIFT);
        app.press(K::Left, M::SHIFT);
        let mut term = Terminal::new(TestBackend::new(80, 12)).unwrap();
        term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
        let buf = term.backend().buffer();
        let (x, y) = (0..buf.area.height)
            .find_map(|y| {
                let row: Vec<&str> = (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
                let at = row.windows(6).position(|w| w.concat() == "qwerty")?;
                Some((at as u16, y))
            })
            .expect("the query drawn");
        let selection = app.theme.get("editor.selection").bg;
        let selected: Vec<bool> = (0..6).map(|i| buf[(x + i, y)].bg == selection.unwrap()).collect();
        assert_eq!(selected, [false, false, false, true, true, false], "\"rt\" selected");
    }

    /// The terminal's rows as text.
    fn rows(term: &Terminal<TestBackend>) -> Vec<String> {
        let buf = term.backend().buffer();
        (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect())
            .collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_keys_a_long_query_scrolls_to_the_cursor() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "x\n");
        app.test_execute(Command::OpenFind);
        let long: String = ('a'..='z').chain('A'..='Z').collect();
        app.type_text(&long);
        let mut term = Terminal::new(TestBackend::new(80, 12)).unwrap();
        term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
        let y = rows(&term)
            .iter()
            .position(|r| r.contains("XYZ"))
            .expect("the query's end drawn");
        let top = rows(&term)[y].clone();
        assert!(!top.contains("abc"), "scrolled to the end: {top}");
        app.press(K::Home, M::NONE);
        term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
        let top = rows(&term)[y].clone();
        assert!(top.contains("abcdef") && !top.contains("XYZ"), "from the start: {top}");
        let first = top.find("abcdef").unwrap();
        // A short query fits: all of it from the input's first column, whatever the cursor.
        app.press_field_key(Command::SelectAll);
        app.type_text("short");
        app.press(K::Left, M::NONE);
        term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
        let top = rows(&term)[y].clone();
        let at = top.find("short").expect("the query drawn");
        assert_eq!(at, first, "at the input's first column: {top}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_keys_global_commands_still_run_in_a_field() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "xyz\n");
        app.press(K::End, M::NONE);
        app.test_execute(Command::OpenFind);
        app.type_text("ab");
        app.press(K::Left, M::NONE);
        let before = app.group().active_tab().unwrap().view.selections.clone();
        // Select all, and Shift+End, are the field's: the editor's selections stay.
        app.press_field_key(Command::SelectAll);
        assert_eq!(app.find.query.selection(), Some(0..2));
        app.press(K::Left, M::NONE);
        app.press(K::End, M::SHIFT);
        assert_eq!(app.find.query.selection(), Some(0..2));
        assert_eq!(
            app.group().active_tab().unwrap().view.selections,
            before,
            "the editor's selections untouched"
        );
        // A global binding without a field meaning still runs (Cmd+B: the sidebar).
        let side = app.ui.side_visible;
        app.test_execute(Command::ToggleSidebar);
        assert_ne!(app.ui.side_visible, side, "Cmd+B ran");
        assert_eq!(app.ui.focus, crate::app::Focus::Find, "the field keeps the keys");
        // Cmd+Shift+P opens the palette over it; its field then has the keys.
        app.test_execute(Command::ShowCommands);
        assert!(app.palette.is_some());
        app.type_text("zz");
        app.press(K::Left, M::SHIFT);
        app.press(K::Backspace, M::NONE);
        assert_eq!(
            app.palette.as_ref().unwrap().field.text,
            ">z",
            "the palette's field, not the query"
        );
        assert_eq!(query(&app), ("ab", 2));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_keys_a_prompts_selection_is_drawn_selected() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "x\n");
        app.test_execute(Command::FocusExplorer);
        assert!(app.settle(|a| !a.explorer.rows().is_empty()).await);
        app.press(K::Home, M::NONE);
        app.press(K::F(2), M::NONE);
        app.press(K::Home, M::NONE);
        app.press(K::Right, M::SHIFT);
        let mut term = Terminal::new(TestBackend::new(80, 20)).unwrap();
        term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
        let buf = term.backend().buffer();
        // The field is drawn in the row, after the two-column marker indent: find the row.
        let (y, row) = rows(&term)
            .iter()
            .enumerate()
            .skip(app.hits.explorer_rows.y as usize)
            .find(|(_, r)| r.contains("a.txt"))
            .map(|(y, r)| (y as u16, r.clone()))
            .expect("the renamed row");
        let col = row.find("a.txt").unwrap();
        let x = row[..col].chars().count() as u16;
        let selection = app.theme.get("editor.selection").bg.unwrap();
        let selected: Vec<bool> = (0..5).map(|i| buf[(x + i, y)].bg == selection).collect();
        assert_eq!(selected, [true, false, false, false, false], "\"a\" selected");
    }
}

/// Mouse in the one-line text fields (find widget, Search view inputs, palette): a click places
/// the cursor at that column through the field's sideways scroll, a drag selects (to either end
/// when past it), Shift+click extends from the click's anchor, a double click selects the word
/// and a triple click all; the clicked input takes the focus.
mod text_field_mouse {
    use std::path::PathBuf;

    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind as Mouse};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::{App, Focus};
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::search_view::Input;

    /// An app on `<dir>/ws` with `a.txt` (`text`) open, the cursor at its start.
    fn open_app(dir: &tempfile::TempDir, text: &str) -> (App, PathBuf) {
        let root = crate::workspace::normalize(dir.path()).join("ws");
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("a.txt");
        std::fs::write(&path, text).unwrap();
        let ws = crate::workspace::Workspace::load(root.clone());
        let trust = crate::workspace::trust::TrustStore::load(dir.path().join("trust.toml"));
        let initial = crate::app::InitialFile {
            buffer: Buffer::open(&path).unwrap(),
            goto: None,
        };
        let mut app = App::new(ws, trust, Some(initial), true);
        app.test_start();
        app.test_plain_whitespace();
        (app, root)
    }

    /// Draws a frame (filling the hit map the mouse uses).
    fn draw(app: &mut App) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    /// The cells `x..x + width` of screen row `y`.
    fn cells(term: &Terminal<TestBackend>, y: u16, x: u16, width: u16) -> String {
        let buf = term.backend().buffer();
        (x..x + width).map(|x| buf[(x, y)].symbol()).collect()
    }

    fn click(app: &mut App, x: u16, y: u16) {
        app.mouse(Mouse::Down(MouseButton::Left), x, y);
        app.mouse(Mouse::Up(MouseButton::Left), x, y);
    }

    fn drag(app: &mut App, from: u16, to: u16, y: u16) {
        app.mouse(Mouse::Down(MouseButton::Left), from, y);
        app.mouse(Mouse::Drag(MouseButton::Left), to, y);
        app.mouse(Mouse::Up(MouseButton::Left), to, y);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_mouse_find_widget_clicks_drags_and_multi_clicks() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "foo bar\n");
        app.test_execute(Command::OpenFind);
        app.type_text("foo bar");
        draw(&mut app);
        let q = app.hits.find.expect("the find widget drawn").query;
        // A click places the cursor at its column, and the query takes the focus.
        click(&mut app, q.x + 2, q.y);
        assert_eq!((app.find.query.cursor, app.find.query.selection()), (2, None));
        assert_eq!(app.ui.focus, Focus::Find);
        // A drag selects from the press to the pointer, whichever way it goes.
        drag(&mut app, q.x + 1, q.x + 4, q.y);
        assert_eq!(app.find.query.selection(), Some(1..4));
        assert_eq!(app.find.query.cursor, 4);
        // Shift+click moves the head from the click's anchor.
        app.mouse_with(Mouse::Down(MouseButton::Left), q.x + 2, q.y, M::SHIFT);
        assert_eq!(app.find.query.selection(), Some(1..2));
        // A double click selects the word there (the editor's classifier), a triple all.
        click(&mut app, q.x + 5, q.y);
        click(&mut app, q.x + 5, q.y);
        assert_eq!(
            (app.find.query.selection(), app.find.query.cursor),
            (Some(4..7), 7),
            "bar"
        );
        click(&mut app, q.x + 5, q.y);
        assert_eq!((app.find.query.selection(), app.find.query.cursor), (Some(0..7), 7));
        // Past the text, still inside the input: the end.
        click(&mut app, q.x + 20, q.y);
        assert_eq!((app.find.query.cursor, app.find.query.selection()), (7, None));
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "foo bar\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_mouse_find_widget_scrolled_query_maps_through_the_scroll() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "x\n");
        app.test_execute(Command::OpenFind);
        let query: String = ('a'..='z').chain('0'..='9').chain('A'..='Z').collect();
        assert_eq!(query.len(), 62);
        app.type_text(&query);
        let term = draw(&mut app);
        let hit = app.hits.find.expect("the find widget drawn");
        let width = hit.query.width as usize;
        let scroll = hit.query_scroll;
        assert_eq!(scroll, query.len() + 1 - width, "the cursor's column is at the end");
        // The input shows the query's tail, starting at the scroll.
        assert_eq!(
            cells(&term, hit.query.y, hit.query.x, hit.query.width),
            format!("{} ", &query[scroll..])
        );
        // A click in the first drawn column is that byte, not column 0 of the text.
        click(&mut app, hit.query.x, hit.query.y);
        assert_eq!((app.find.query.cursor, app.find.query.selection()), (scroll, None));
        // A drag past the input's right end selects to the text's end.
        drag(
            &mut app,
            hit.query.x + 5,
            hit.query.x + hit.query.width + 5,
            hit.query.y,
        );
        assert_eq!(app.find.query.selection(), Some(scroll + 5..query.len()));
        // And past its left end scrolls left: the selection reaches 5 columns before the first drawn.
        drag(&mut app, hit.query.x + 7, hit.query.x.saturating_sub(5), hit.query.y);
        assert_eq!(app.find.query.selection(), Some(scroll - 5..scroll + 7));
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "x\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_mouse_find_widget_drag_past_the_right_end_scrolls() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "x\n");
        app.test_execute(Command::OpenFind);
        let query: String = ('a'..='z').chain('0'..='9').chain('A'..='Z').collect();
        app.type_text(&query);
        app.press(K::Home, M::NONE);
        draw(&mut app);
        let hit = app.hits.find.expect("the find widget drawn");
        assert_eq!(hit.query_scroll, 0, "from the start nothing is scrolled");
        // A drag past the right end scrolls the field and selects the text that was off-screen.
        drag(&mut app, hit.query.x, hit.query.x + hit.query.width + 8, hit.query.y);
        let sel = app.find.query.selection().expect("a selection");
        assert_eq!(sel.start, 0);
        assert!(
            sel.end > hit.query.width as usize,
            "{sel:?} should reach past the first window"
        );
        draw(&mut app);
        assert!(
            app.hits.find.expect("redrawn").query_scroll > 0,
            "the field scrolled right"
        );
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "x\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_mouse_search_query_clicks_drags_and_multi_clicks() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "needle hay\n");
        app.test_execute(Command::FindInFiles);
        app.type_text("foo bar");
        draw(&mut app);
        let q = app.hits.search.as_ref().expect("the Search view drawn").inputs[0];
        click(&mut app, q.x + 2, q.y);
        assert_eq!(
            (app.search_view.query.cursor, app.search_view.query.selection()),
            (2, None)
        );
        assert_eq!((app.ui.focus, app.search_view.input), (Focus::SidePanel, Input::Query));
        assert!(!app.search_view.list_focused);
        drag(&mut app, q.x + 1, q.x + 4, q.y);
        assert_eq!(app.search_view.query.selection(), Some(1..4));
        app.mouse_with(Mouse::Down(MouseButton::Left), q.x + 2, q.y, M::SHIFT);
        assert_eq!(app.search_view.query.selection(), Some(1..2));
        click(&mut app, q.x + 5, q.y);
        click(&mut app, q.x + 5, q.y);
        assert_eq!(app.search_view.query.selection(), Some(4..7), "bar");
        click(&mut app, q.x + 5, q.y);
        assert_eq!(app.search_view.query.selection(), Some(0..7));
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "needle hay\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_field_mouse_palette_input_clicks_drags_and_double_clicks() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir, "x\n");
        app.test_execute(Command::QuickOpen);
        app.type_text("abcdef gh");
        draw(&mut app);
        let input = app.hits.palette.expect("the palette drawn").input;
        click(&mut app, input.x + 2, input.y);
        let field = &app.palette.as_ref().unwrap().field;
        assert_eq!((field.cursor, field.selection()), (2, None));
        // Double click: the word.
        click(&mut app, input.x + 1, input.y);
        click(&mut app, input.x + 1, input.y);
        assert_eq!(app.palette.as_ref().unwrap().field.selection(), Some(0..6));
        // A drag from the start to column 8, then a Shift+click back to 3.
        drag(&mut app, input.x, input.x + 8, input.y);
        assert_eq!(app.palette.as_ref().unwrap().field.selection(), Some(0..8));
        app.mouse_with(Mouse::Down(MouseButton::Left), input.x + 3, input.y, M::SHIFT);
        assert_eq!(app.palette.as_ref().unwrap().field.selection(), Some(0..3));
        assert!(app.palette.is_some());
        assert_eq!(
            app.active_buffer().unwrap().rope.to_string(),
            "x\n",
            "the editor untouched"
        );
    }
}

/// Keyboard cheat sheet overlay: Shift+F1 opens it over the editor area, built from the live
/// keymap (a rebound command shows its new key, an unbound one is absent), the context it opens
/// from first; it scrolls; Esc, Shift+F1 or a click outside close it; other keys are swallowed.
mod cheat_sheet {
    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind as Mouse};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::config::keymap::{self, Context, Keymap, Platform};

    fn open_app(dir: &tempfile::TempDir) -> App {
        open_with(dir, "abc\n")
    }

    fn open_with(dir: &tempfile::TempDir, text: &str) -> App {
        let root = crate::workspace::normalize(dir.path());
        let path = root.join("a.txt");
        std::fs::write(&path, text).unwrap();
        let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&path).unwrap());
        app.test_start();
        app
    }

    /// The screen's rows as text.
    fn draw(app: &mut App, w: u16, h: u16) -> Vec<String> {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        let buf = term.backend().buffer();
        (0..h)
            .map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect()
    }

    fn line_with<'a>(screen: &'a [String], text: &str) -> Option<&'a String> {
        screen.iter().find(|l| l.contains(text))
    }

    fn shift_f1(app: &mut App) {
        app.press(K::F(1), M::SHIFT);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cheat_sheet_shows_the_live_keymap() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open_app(&dir);
        // Quick open moved to Ctrl+G, which takes it from Go to Line (now bound to nothing).
        let config = dir.path().join(keymap::FILE_NAME);
        std::fs::write(
            &config,
            "[[binding]]\nkey = \"ctrl+g\"\ncommand = \"palette.quickOpen\"\n",
        )
        .unwrap();
        let (km, errors) = Keymap::load(&config, Platform::current());
        assert!(errors.is_empty(), "{errors:?}");
        app.set_keymap(km, errors);

        assert!(line_with(&draw(&mut app, 200, 50), "Keyboard Cheat Sheet").is_none());
        shift_f1(&mut app);
        assert!(app.cheat_sheet.is_some());
        let screen = draw(&mut app, 200, 50);
        assert!(line_with(&screen, "Keyboard Cheat Sheet").is_some(), "{screen:#?}");
        let quick_open = line_with(&screen, &Command::QuickOpen.title()).expect("quick open listed");
        let at = quick_open.find(&Command::QuickOpen.title()).unwrap();
        assert!(quick_open[..at].trim_end().ends_with("Ctrl+G"), "{quick_open}");
        assert!(line_with(&screen, &Command::GoToLine.title()).is_none(), "{screen:#?}");
        assert!(line_with(&screen, "Shift+F1").is_some(), "{screen:#?}");
        for heading in [
            "Cursor Movement",
            "Selection",
            "Going Places",
            "Tabs and Groups",
            "Panels",
        ] {
            assert!(line_with(&screen, heading).is_some(), "{heading}");
        }
        // Wide enough for several columns: two headings share a row.
        assert!(
            screen
                .iter()
                .any(|l| l.contains("Cursor Movement") && l.contains("Going Places")),
            "{screen:#?}"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cheat_sheet_swallows_keys_and_closes_with_esc_or_shift_f1() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open_app(&dir);
        shift_f1(&mut app);
        app.type_text("x");
        app.press(K::Enter, M::NONE);
        app.press_bound(Command::QuickOpen);
        app.handle_test_event(crossterm::event::Event::Paste("pasted".into()));
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "abc\n");
        assert!(app.palette.is_none());
        assert!(app.cheat_sheet.is_some());
        app.press(K::Esc, M::NONE);
        assert!(app.cheat_sheet.is_none());
        shift_f1(&mut app);
        assert!(app.cheat_sheet.is_some());
        shift_f1(&mut app);
        assert!(app.cheat_sheet.is_none());
        assert!(line_with(&draw(&mut app, 120, 40), "Keyboard Cheat Sheet").is_none());
        // Typing works again.
        app.type_text("x");
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "xabc\n");
        // From the palette too.
        app.test_execute(Command::ShowCommands);
        app.test_execute(Command::CheatSheet);
        assert!(app.palette.is_none());
        assert!(app.cheat_sheet.is_some());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cheat_sheet_closes_on_a_click_outside() {
        let dir = tempfile::tempdir().unwrap();
        // Long lines everywhere, so any click in the editor lands on text and moves the cursor.
        let text: String = (0..60).map(|i| format!("{i:02} {}\n", "x".repeat(200))).collect();
        let mut app = open_with(&dir, &text);
        app.test_plain_whitespace();
        shift_f1(&mut app);
        draw(&mut app, 120, 40);
        let rect = app.hits.cheat_sheet.unwrap().rect;
        let primary = |app: &App| *app.group().active_tab().unwrap().view.selections.primary();
        let start = primary(&app);
        // Inside (over the editor's text underneath): nothing happens.
        app.mouse(Mouse::Down(MouseButton::Left), rect.x + 2, rect.y + 2);
        app.mouse(Mouse::Up(MouseButton::Left), rect.x + 2, rect.y + 2);
        assert!(app.cheat_sheet.is_some());
        assert_eq!(primary(&app), start, "a click inside reached the editor");
        // The wheel scrolls the sheet, never the editor under it.
        app.mouse(Mouse::ScrollDown, rect.x.saturating_sub(1), rect.y + 1);
        assert_eq!(app.group().active_tab().unwrap().view.top_line(), 0);
        // Outside (on the editor's text): closes it and moves no cursor.
        let (x, y) = (rect.x.saturating_sub(1), rect.y + 1);
        app.mouse(Mouse::Down(MouseButton::Left), x, y);
        app.mouse(Mouse::Up(MouseButton::Left), x, y);
        assert!(app.cheat_sheet.is_none());
        assert_eq!(primary(&app), start, "the closing click reached the editor");
        // Control: the same click with the sheet closed does move the cursor.
        draw(&mut app, 120, 40);
        app.mouse(Mouse::Down(MouseButton::Left), x, y);
        app.mouse(Mouse::Up(MouseButton::Left), x, y);
        assert_ne!(primary(&app), start, "the click spot isn't on the editor's text");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cheat_sheet_from_the_find_widget_shows_finds_keys_and_esc_closes_only_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open_app(&dir);
        app.test_execute(Command::OpenFind);
        assert_eq!(app.ui.focus, crate::app::Focus::Find);
        let query = app.find.query.text.clone();
        shift_f1(&mut app);
        assert_eq!(app.cheat_sheet.as_ref().unwrap().context, Context::Find);
        let screen = draw(&mut app, 160, 50);
        let rect = app.hits.cheat_sheet.unwrap().rect;
        let first: String = screen[rect.y as usize + 1]
            .chars()
            .skip(rect.x as usize + 2)
            .take(4)
            .collect();
        assert_eq!(first, "Find", "{screen:#?}");
        // Typed text and a paste reach neither the find input nor the buffer.
        app.type_text("zz");
        app.handle_test_event(crossterm::event::Event::Paste("pasted".into()));
        assert_eq!(app.find.query.text, query, "keys reached the find input");
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "abc\n");
        // Esc closes the sheet only: the find widget stays, focused.
        app.press(K::Esc, M::NONE);
        assert!(app.cheat_sheet.is_none());
        assert!(app.find.visible);
        assert_eq!(app.ui.focus, crate::app::Focus::Find);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cheat_sheet_opens_with_the_explorers_keys_first() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open_app(&dir);
        app.test_execute(Command::FocusExplorer);
        shift_f1(&mut app);
        assert_eq!(app.cheat_sheet.as_ref().unwrap().context, Context::Explorer);
        let screen = draw(&mut app, 160, 50);
        let rect = app.hits.cheat_sheet.unwrap().rect;
        let first = &screen[rect.y as usize + 1];
        let col: String = first.chars().skip(rect.x as usize + 2).take(8).collect();
        assert_eq!(col, "Explorer", "{screen:#?}");
        // Closing leaves the focus where it was.
        app.press(K::Esc, M::NONE);
        assert!(app.cheat_sheet.is_none());
        assert_eq!(app.ui.focus, crate::app::Focus::SidePanel);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cheat_sheet_scrolls_in_one_column_on_a_narrow_terminal() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open_app(&dir);
        shift_f1(&mut app);
        let screen = draw(&mut app, 60, 20);
        let sheet = app.cheat_sheet.as_ref().unwrap();
        assert!(sheet.rows > sheet.height, "taller than the screen");
        let bar = app.hits.cheat_sheet.unwrap().scrollbar.expect("a scroll bar");
        assert!(bar.thumb.is_some_and(|t| t.start == 0));
        assert!(
            !screen
                .iter()
                .any(|l| l.contains("Cursor Movement") && l.contains("Selection"))
        );
        // The wheel scrolls it.
        app.mouse(Mouse::ScrollDown, bar.track.x - 3, bar.track.y + 1);
        assert_eq!(app.cheat_sheet.as_ref().unwrap().top, 3);
        // Keys do too.
        app.press(K::Down, M::NONE);
        assert_eq!(app.cheat_sheet.as_ref().unwrap().top, 4);
        app.press(K::End, M::NONE);
        draw(&mut app, 60, 20);
        let sheet = app.cheat_sheet.as_ref().unwrap();
        assert_eq!(sheet.top, sheet.rows - sheet.height);
        let thumb = app.hits.cheat_sheet.unwrap().scrollbar.unwrap().thumb.unwrap();
        assert_eq!(thumb.start + thumb.len, bar.track.height);
        // Dragging the thumb to the top scrolls back.
        let y = bar.track.y + thumb.start;
        app.mouse(Mouse::Down(MouseButton::Left), bar.track.x, y);
        app.mouse(
            Mouse::Drag(MouseButton::Left),
            bar.track.x,
            bar.track.y.saturating_sub(5),
        );
        app.mouse(Mouse::Up(MouseButton::Left), bar.track.x, bar.track.y);
        assert_eq!(app.cheat_sheet.as_ref().unwrap().top, 0);
        assert!(app.cheat_sheet.is_some());
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "abc\n");
    }
}

/// Single file mode (`jed -s <file>`): the file's `.workspace` settings and colours, but no trust
/// dialog, server, listing, session or recent entry; every side view and the bottom panel greyed
/// out / refused with the notice; typing, Cmd+S and Cmd+W save and quit; a change on disk still
/// reloads or shows the banner.
mod single_file {
    use std::fs;
    use std::path::{Path, PathBuf};

    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind as Mouse};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::{App, InitialFile, Mode};
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::lsp::fake::{FakeLauncher, FakeOptions};
    use crate::workspace::Workspace;
    use crate::workspace::trust::TrustStore;

    const NOTICE: &str = "Not available in single file mode";
    const WORKSPACE: &str = "[settings]\ntab_width = 3\n\n[tasks.build]\ncommand = \"echo build\"\n";

    /// A repo-like root with a `.workspace` (settings, a task: trust undecided) and `a.cpp`; the
    /// state dir beside it.
    fn dirs(dir: &tempfile::TempDir) -> (PathBuf, PathBuf) {
        let base = crate::workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(&state).unwrap();
        fs::write(root.join(".workspace"), WORKSPACE).unwrap();
        fs::write(root.join("src/a.cpp"), "int main() { return 0; }\n").unwrap();
        fs::write(root.join("src/b.cpp"), "int b;\n").unwrap();
        (root, state)
    }

    /// `main`'s single file start: the root from the file, a missing file empty, a fake C++
    /// server plugged in (which workspace mode would start), the state dir set (which workspace
    /// mode would write the session and the recent entry into).
    fn open_single(path: &Path, state: &Path) -> (App, std::sync::Arc<FakeLauncher>) {
        open_in(Mode::SingleFile, path, state)
    }

    fn open_in(mode: Mode, path: &Path, state: &Path) -> (App, std::sync::Arc<FakeLauncher>) {
        let ws = Workspace::load(crate::workspace::root_for_file(path));
        let buffer = Buffer::open_with(path, ws.settings().indentation()).unwrap_or_else(|_| Buffer::new_file(path));
        let initial = Some(InitialFile { buffer, goto: None });
        let identity = App::start_identity(&ws, mode, initial.as_ref());
        let mut app = App::new_in(
            mode,
            ws,
            TrustStore::load(state.join("trust.toml")),
            initial,
            identity,
            crate::app::KeySource::Kitty,
        );
        app.state_dir = Some(state.to_path_buf());
        let fake = FakeLauncher::new(FakeOptions::default());
        app.lsp.set_launcher(fake.clone());
        app.enable_file_watching();
        app.test_start();
        app.test_plain_whitespace();
        (app, fake)
    }

    fn draw(app: &mut App, w: u16, h: u16) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    fn row(term: &Terminal<TestBackend>, y: u16) -> String {
        let buf = term.backend().buffer();
        (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn single_file_mode_opens_just_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = dirs(&dir);
        let session = crate::session::file(&state, &root);
        fs::create_dir_all(session.parent().unwrap()).unwrap();
        fs::write(&session, "not touched").unwrap();
        let (mut app, fake) = open_single(&root.join("src/a.cpp"), &state);

        assert_eq!(app.workspace.root, root, "the root walks up to the .workspace");
        assert!(app.prompt.is_none(), "no trust dialog");
        assert_eq!(app.settings.tab_width, 3, "the .workspace's settings apply");
        assert!(app.settle(|a| a.active_buffer().unwrap().syntax.tree().is_some()).await);
        app.pump();
        assert!(fake.launches().is_empty(), "no language server: {:?}", fake.launches());
        assert!(!app.ui.side_visible && !app.explorer.is_loaded(&root), "nothing listed");
        assert!(app.git.status.is_none());

        // Even a restricted workspace shows no badge: single file mode runs nothing to trust.
        app.trust = crate::workspace::trust::Trust::Restricted;
        let term = draw(&mut app, 80, 10);
        let status = row(&term, 9);
        assert!(status.starts_with(" Single file "), "{status:?}");
        assert!(!status.contains("Restricted"), "{status:?}");

        app.test_execute(Command::Quit);
        assert!(app.quitting());
        app.shutdown().await;
        assert_eq!(
            fs::read_to_string(&session).unwrap(),
            "not touched",
            "the session file untouched"
        );
        assert!(!crate::recent::file(&state).exists(), "no recent-workspace entry");
    }

    /// The same start in workspace mode does what single file mode leaves out: so the checks
    /// above can fail.
    #[tokio::test(flavor = "multi_thread")]
    async fn single_file_workspace_mode_does_what_single_mode_leaves_out() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = dirs(&dir);
        let session = crate::session::file(&state, &root);
        fs::create_dir_all(session.parent().unwrap()).unwrap();
        fs::write(&session, "not touched").unwrap();
        let (mut app, fake) = open_in(Mode::Workspace, &root.join("src/a.cpp"), &state);
        assert!(app.prompt.is_some(), "the trust dialog");
        app.press(K::Esc, M::NONE);
        assert!(app.ui.side_visible);
        assert!(app.settle(|_| !fake.launches().is_empty()).await, "a language server");
        assert!(app.settle(|a| a.explorer.is_loaded(&root)).await, "the root listed");
        assert!(
            app.settle(|_| crate::recent::file(&state).exists()).await,
            "a recent entry"
        );
        app.message = None;
        app.test_execute(Command::ToggleSidebar);
        assert!(
            !app.ui.side_visible && app.message.is_none(),
            "Cmd+B works: side {} message {:?}",
            app.ui.side_visible,
            app.message.as_ref().map(|m| &m.text)
        );

        // Closing the last tab leaves jed open.
        app.test_execute(Command::CloseTab);
        assert!(
            app.group().tabs.is_empty(),
            "tabs {} prompt {} message {:?}",
            app.group().tabs.len(),
            app.prompt.is_some(),
            app.message.as_ref().map(|m| &m.text)
        );
        assert!(!app.quitting(), "workspace mode stays open with no tab");

        // A quit while the session's restore runs saves none (`save_session`): wait for it.
        assert!(app.settle(|a| !a.session.loading()).await, "the session restore done");
        app.test_execute(Command::Quit);
        assert!(app.quitting());
        app.shutdown().await;
        assert_ne!(
            fs::read_to_string(&session).unwrap(),
            "not touched",
            "the session written"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn single_file_mode_refuses_the_side_and_bottom_panels() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = dirs(&dir);
        let (mut app, _fake) = open_single(&root.join("src/a.cpp"), &state);
        let commands = [
            Command::ToggleSidebar,
            Command::FocusExplorer,
            Command::FindInFiles,
            Command::FocusScm,
            Command::TogglePanel,
            Command::QuickOpen,
        ];
        for command in commands {
            app.message = None;
            app.test_execute(command);
            assert!(!app.ui.side_visible && !app.ui.panel_visible, "{command:?}");
            assert!(app.palette.is_none(), "{command:?}: no quick open");
            assert_eq!(
                app.message.as_ref().map(|m| m.text.as_str()),
                Some(NOTICE),
                "{command:?}"
            );
        }

        // The icons do nothing when clicked.
        draw(&mut app, 80, 20);
        let icons = app.hits.icons.clone();
        assert_eq!(icons.len(), 5);
        for (y, _) in icons {
            app.mouse(Mouse::Down(MouseButton::Left), 0, y);
            app.mouse(Mouse::Up(MouseButton::Left), 0, y);
            assert!(!app.ui.side_visible, "icon at row {y}");
        }

        // The palette leaves them out, and its file mode finds nothing.
        app.test_execute(Command::ShowCommands);
        let titles: Vec<String> = app
            .palette
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .map(|r| r.label.clone())
            .collect();
        assert!(!titles.is_empty());
        for gone in [
            Command::ToggleSidebar,
            Command::FindInFiles,
            Command::TogglePanel,
            Command::RunTask,
        ] {
            assert!(!titles.contains(&gone.title().to_string()), "{} listed", gone.title());
        }
        assert!(titles.contains(&Command::Save.title().to_string()));
        app.press(K::Backspace, M::NONE);
        assert!(app.palette.as_ref().unwrap().rows.is_empty());
        assert_eq!(app.palette.as_ref().unwrap().hint.as_deref(), Some(NOTICE));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn single_file_mode_greys_out_the_activity_bar() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = dirs(&dir);
        let (mut app, _fake) = open_single(&root.join("src/a.cpp"), &state);
        let term = draw(&mut app, 80, 20);
        let disabled = app
            .theme
            .get("activityBar")
            .patch(app.theme.get("activityBar.disabled"));
        assert_ne!(disabled.fg, app.theme.get("activityBar").fg);
        let buf = term.backend().buffer();
        assert_eq!(app.hits.icons.len(), 5);
        for (y, panel) in app.hits.icons.clone() {
            let cell = &buf[(1, y)];
            assert_ne!(cell.symbol(), " ", "{panel:?}'s icon drawn");
            assert_eq!(cell.fg, disabled.fg.unwrap(), "{panel:?}'s icon greyed");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn single_file_mode_creates_a_new_file_and_quits_on_the_last_close() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = dirs(&dir);
        let path = root.join(".newrc");
        let (mut app, _fake) = open_single(&path, &state);
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "");
        app.type_text("x = 1");
        app.test_execute(Command::Save);
        assert!(app.settle(|a| !a.active_buffer().unwrap().is_dirty()).await);
        assert_eq!(fs::read_to_string(&path).unwrap(), "x = 1");
        app.test_execute(Command::CloseTab);
        assert!(app.quitting(), "closing the last tab quits");
    }

    /// Closing a tab while another is left (a diff against disk) doesn't quit.
    #[tokio::test(flavor = "multi_thread")]
    async fn single_file_mode_closing_a_diff_tab_keeps_the_file_open() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = dirs(&dir);
        let (mut app, _fake) = open_single(&root.join("src/a.cpp"), &state);
        app.type_text("// ");
        app.test_execute(Command::CompareWithSaved);
        assert!(app.settle(|a| a.active_buffer().is_none()).await, "a diff tab active");
        app.test_execute(Command::CloseTab);
        assert!(!app.quitting() && app.prompt.is_none());
        assert!(app.active_buffer().is_some(), "back on the file");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn single_file_mode_asks_before_closing_unsaved_changes() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = dirs(&dir);
        let path = root.join("src/a.cpp");
        let (mut app, _fake) = open_single(&path, &state);
        app.type_text("// ");
        app.test_execute(Command::CloseTab);
        assert!(app.prompt.is_some() && !app.quitting(), "the save prompt first");
        app.press(K::Char('s'), M::NONE);
        assert!(app.settle(|a| a.quitting()).await, "saved, then closed and quit");
        assert_eq!(fs::read_to_string(&path).unwrap(), "// int main() { return 0; }\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn single_file_mode_follows_changes_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = dirs(&dir);
        let path = root.join("src/a.cpp");
        let (mut app, _fake) = open_single(&path, &state);
        // A clean buffer reloads.
        fs::write(&path, "int main() { return 1; }\n").unwrap();
        assert!(
            app.settle(|a| a.active_buffer().unwrap().rope == "int main() { return 1; }\n")
                .await
        );
        // Another file in its folder isn't watched.
        fs::write(root.join("src/b.cpp"), "int c;\n").unwrap();
        // An edited one gets the banner.
        app.type_text("x");
        fs::write(&path, "int main() { return 2; }\n").unwrap();
        assert!(app.settle(|a| a.active_buffer().unwrap().disk_conflict.is_some()).await);
        assert!(
            !app.fs_flushed.contains(&root.join("src/b.cpp")),
            "{:?}",
            app.fs_flushed
        );
    }
}

/// The command palette and quick open list what was used recently, most recent first, while the
/// input is empty.
mod mru {
    use std::fs;
    use std::path::{Path, PathBuf};

    use crossterm::event::{KeyCode as K, KeyModifiers as M};

    use crate::app::{App, InitialFile};
    use crate::buffer::Buffer;
    use crate::command::{Command, Motion};
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    /// A workspace `<dir>/proj` with `files`, its trust store in `<dir>/state`.
    fn project(dir: &Path, files: &[&str]) -> PathBuf {
        let root = workspace::normalize(dir).join("proj");
        for name in files {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, format!("{name}\n")).unwrap();
        }
        fs::create_dir_all(&root).unwrap();
        root
    }

    /// The app on `root` with `first` open.
    fn open_app(root: &Path, first: &str) -> App {
        let initial = InitialFile {
            buffer: Buffer::open(&root.join(first)).unwrap(),
            goto: None,
        };
        let trust = TrustStore::load(root.parent().unwrap().join("state/trust.toml"));
        let mut app = App::new(Workspace::load(root.to_path_buf()), trust, Some(initial), true);
        app.test_start();
        app
    }

    /// Runs the palette command titled `title` (Cmd+Shift+P).
    fn palette_command(app: &mut App, title: &str) {
        app.test_execute(Command::ShowCommands);
        app.type_text(title);
        let p = app.palette.as_ref().unwrap();
        assert_eq!(p.rows[p.selected].label, title);
        app.press(K::Enter, M::NONE);
        assert!(app.palette.is_none());
    }

    /// Cmd+P, the file's name, Enter once it's listed; waits until it's the active tab.
    async fn quick_open(app: &mut App, name: &str) {
        app.test_execute(Command::QuickOpen);
        app.type_text(name);
        let listed = app
            .settle(|a| {
                a.palette
                    .as_ref()
                    .is_some_and(|p| p.rows.first().is_some_and(|r| r.label == name))
            })
            .await;
        assert!(listed, "quick open lists {name}");
        app.press(K::Enter, M::NONE);
        let opened = app
            .settle(|a| a.active_buffer().is_some_and(|b| b.name() == name))
            .await;
        // FLAKE: 2026-11-18, failed once in CI (opened_files_come_back_first_in_quick_open: c.txt
        // listed first, Enter, never the active tab within 30 s); not reproduced locally in 8 full
        // runs or 48 concurrent runs of the test. Says what the app shows if it happens again.
        assert!(
            opened,
            "{name} opened; tabs {:?} (active {}), focus {:?}, palette {:?}, message {:?}",
            app.group()
                .tabs
                .iter()
                .map(|t| t
                    .buffer()
                    .and_then(|b| app.buffers.get(b))
                    .map(|b| b.name().to_string()))
                .collect::<Vec<_>>(),
            app.group().active,
            app.ui.focus,
            app.palette.as_ref().map(|p| (p.query().to_string(), p.rows.len())),
            app.message.as_ref().map(|m| &m.text),
        );
    }

    /// Cmd+Shift+P on an empty query: the rows' labels, then Esc.
    fn command_rows(app: &mut App) -> Vec<String> {
        app.test_execute(Command::ShowCommands);
        let labels = app
            .palette
            .as_ref()
            .expect("the palette is open")
            .rows
            .iter()
            .map(|r| r.label.clone())
            .collect();
        app.press(K::Esc, M::NONE);
        assert!(app.palette.is_none());
        labels
    }

    /// Cmd+P on an empty query once the walk has filled the list: (label, detail) rows, then Esc.
    async fn file_rows(app: &mut App, n: usize) -> Vec<(String, String)> {
        app.test_execute(Command::QuickOpen);
        let filled = app
            .settle(|a| a.palette.as_ref().is_some_and(|p| p.rows.len() >= n))
            .await;
        assert!(filled, "quick open lists {n} rows");
        let rows = app
            .palette
            .as_ref()
            .expect("the palette is open")
            .rows
            .iter()
            .map(|r| (r.label.clone(), r.detail.clone()))
            .collect();
        app.press(K::Esc, M::NONE);
        assert!(app.palette.is_none());
        rows
    }

    fn move_left() -> Command {
        Command::Move {
            motion: Motion::Left,
            select: false,
        }
    }

    fn move_right() -> Command {
        Command::Move {
            motion: Motion::Right,
            select: false,
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn picked_commands_come_back_first_in_recency_order() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &["a.txt"]);
        let mut app = open_app(&root, "a.txt");
        palette_command(&mut app, "Cursor: Move Right");
        palette_command(&mut app, "Cursor: Move Left");
        assert_eq!(app.mru.commands, [move_left(), move_right()]);
        let rows = command_rows(&mut app);
        assert_eq!(&rows[..2], ["Cursor: Move Left", "Cursor: Move Right"]);
        assert_eq!(
            rows.iter().filter(|l| *l == "Cursor: Move Left").count(),
            1,
            "no duplicate"
        );
        let rest: Vec<&str> = rows[2..].iter().map(String::as_str).collect();
        assert!(
            rest.windows(2).all(|w| w[0] <= w[1]),
            "the rest stays alphabetical: {:?}",
            &rest[..rest.len().min(4)]
        );
        // A typed query keeps the fuzzy score: "Move Left" ranks the match, recently used or not.
        app.test_execute(Command::ShowCommands);
        app.type_text("Save");
        let p = app.palette.as_ref().unwrap();
        assert_eq!(p.rows[p.selected].label, "File: Save");
        app.press(K::Esc, M::NONE);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn opened_files_come_back_first_in_quick_open() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &["a.txt", "src/b.txt", "src/c.txt"]);
        let mut app = open_app(&root, "a.txt");
        quick_open(&mut app, "b.txt").await;
        quick_open(&mut app, "c.txt").await;
        let rows = file_rows(&mut app, 3).await;
        assert_eq!(
            &rows[..2],
            [("c.txt".to_string(), "src".into()), ("b.txt".to_string(), "src".into())]
        );
        // The walk's rows follow, without the files the recent rows show.
        let labels: Vec<&str> = rows.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels, ["c.txt", "b.txt", "a.txt"]);
        assert_eq!(labels.iter().filter(|l| **l == "b.txt").count(), 1, "no duplicate");
        assert_eq!(app.mru.files, [PathBuf::from("src/c.txt"), PathBuf::from("src/b.txt")]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn files_stop_at_twenty() {
        let names: Vec<String> = (1..=22).map(|i| format!("f{i:02}.txt")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &names);
        let mut app = open_app(&root, "f01.txt");
        for name in &names[1..] {
            quick_open(&mut app, name).await;
        }
        assert_eq!(app.mru.files.len(), 20);
        assert_eq!(app.mru.files[0], PathBuf::from("f22.txt"));
        assert_eq!(app.mru.files[19], PathBuf::from("f03.txt"));
        assert!(!app.mru.files.contains(&PathBuf::from("f01.txt")), "the oldest went");
        assert!(!app.mru.files.contains(&PathBuf::from("f02.txt")));
        let rows = file_rows(&mut app, names.len()).await;
        let recent: Vec<&str> = rows.iter().take(20).map(|(l, _)| l.as_str()).collect();
        assert_eq!(recent[0], "f22.txt");
        assert_eq!(recent[19], "f03.txt");
        assert_eq!(rows.len(), names.len(), "20 recent + the 2 walk rows left");
        assert_eq!(rows.iter().filter(|(l, _)| l == "f22.txt").count(), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_command_run_from_a_key_stays_out() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &["a.txt"]);
        let mut app = open_app(&root, "a.txt");
        app.test_execute(Command::ToggleSidebar);
        assert_eq!(app.last_command, Some(Command::ToggleSidebar));
        assert!(app.mru.commands.is_empty(), "a key's command isn't recently used");
        palette_command(&mut app, "Cursor: Move Right");
        assert_eq!(app.mru.commands, [move_right()]);
        assert!(!app.mru.commands.contains(&Command::ToggleSidebar));
        let rows = command_rows(&mut app);
        assert_eq!(rows[0], "Cursor: Move Right");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_failed_open_is_not_recently_used() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &["a.txt"]);
        // A genuinely unopenable path, outside the workspace so the walk can't list it: one under
        // a regular file (ENOTDIR), which even root can't read, unlike a mode 000 file. (A missing
        // file opens as an empty buffer in jed, so it is a successful open.)
        let not_a_dir = dir.path().join("not-a-dir");
        fs::write(&not_a_dir, "x\n").unwrap();
        let unreadable = not_a_dir.join("unreadable.txt");
        let mut app = open_app(&root, "a.txt");
        app.test_open_file(unreadable.clone());
        let failed = app
            .settle(|a| a.message.as_ref().is_some_and(|m| m.text.contains("unreadable.txt")))
            .await;
        assert!(failed, "the failed open reports an error");
        assert!(app.mru.files.is_empty(), "a failed open isn't recently used");
        // Quick open's empty list has no recent row for it either.
        let rows = file_rows(&mut app, 1).await;
        assert!(rows.iter().all(|(l, _)| l != "unreadable.txt"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_file_outside_the_workspace_is_stored_absolute_and_recent() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &["a.txt"]);
        let mut app = open_app(&root, "a.txt");
        // A file outside the workspace: stored absolute (normalized), and listed as its own
        // recent row in quick open (the walk never reaches it).
        let outside = workspace::normalize(dir.path()).join("outside.txt");
        fs::write(&outside, "o\n").unwrap();
        app.test_open_file(outside.clone());
        let opened = app
            .settle(|a| a.active_buffer().is_some_and(|b| b.path == outside))
            .await;
        assert!(opened, "the outside file opened");
        assert_eq!(app.mru.files.len(), 1, "one recent file");
        assert_eq!(app.mru.files[0], outside, "stored absolute, normalized");
        let rows = file_rows(&mut app, 2).await;
        assert_eq!(
            rows[0],
            (
                "outside.txt".to_string(),
                outside.parent().unwrap().display().to_string(),
            ),
            "its own recent row, with the absolute folder"
        );
        // The walk's rows follow without it (it is outside the workspace).
        assert_eq!(rows.len(), 2, "the recent row plus the walk's a.txt");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_hex_open_is_recently_used() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &["a.txt"]);
        // A binary file in the workspace, opened as hex (a successful open).
        let bin = root.join("bin.dat");
        fs::write(&bin, b"a\0b\n").unwrap();
        let mut app = open_app(&root, "a.txt");
        app.test_open_file(bin.clone());
        let opened = app.settle(|a| a.active_hex().is_some_and(|h| h.path == bin)).await;
        assert!(opened, "the binary file opened as hex");
        assert_eq!(app.mru.files, [PathBuf::from("bin.dat")], "a hex open is recently used");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_path_opened_through_a_different_spelling_is_not_duplicated() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &["src/a.txt", "src/b.txt"]);
        let mut app = open_app(&root, "src/b.txt");
        // Open a.txt through a `..` spelling; the record normalizes it to `src/a.txt` (the
        // walk's spelling), so quick open doesn't show it twice.
        app.test_open_file(root.join("src/../src/a.txt"));
        let opened = app
            .settle(|a| a.active_buffer().is_some_and(|b| b.name() == "a.txt"))
            .await;
        assert!(opened, "a.txt opened");
        assert_eq!(app.mru.files, [PathBuf::from("src/a.txt")], "stored normalized");
        let rows = file_rows(&mut app, 2).await;
        let labels: Vec<&str> = rows.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels, ["a.txt", "b.txt"]);
        assert_eq!(labels.iter().filter(|l| **l == "a.txt").count(), 1, "no duplicate");
    }
}

mod window_identity {
    use std::fs;
    use std::path::PathBuf;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::Color;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::workspace::Workspace;
    use crate::workspace::config::StatusBarColor;
    use crate::workspace::trust::TrustStore;

    /// An app on `<dir>/ws` with `a.txt` open and `config` as its `.workspace`.
    fn open_app(dir: &tempfile::TempDir, config: &str) -> (App, PathBuf) {
        let base = crate::workspace::normalize(dir.path());
        let root = base.join("ws");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(".workspace"), config).unwrap();
        let path = root.join("a.txt");
        fs::write(&path, "ab\n").unwrap();
        let ws = Workspace::load(root.clone());
        let trust = TrustStore::load(base.join("trust.toml"));
        let initial = crate::app::InitialFile {
            buffer: Buffer::open(&path).unwrap(),
            goto: None,
        };
        let mut app = App::new(ws, trust, Some(initial), true);
        app.enable_file_watching();
        app.test_start();
        (app, root)
    }

    fn draw(app: &mut App) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(80, 20)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    /// The status bar's background at its right end (never a warning / error / restricted cell).
    fn status_bg(term: &Terminal<TestBackend>) -> Color {
        let area = term.backend().buffer().area;
        term.backend().buffer()[(area.right() - 2, area.bottom() - 1)].bg
    }

    /// Whether any status bar cell has `bg` (the warning / error message cells' background).
    fn status_has_bg(term: &Terminal<TestBackend>, bg: Color) -> bool {
        let area = term.backend().buffer().area;
        let y = area.bottom() - 1;
        (area.x..area.right()).any(|x| term.backend().buffer()[(x, y)].bg == bg)
    }

    /// What `sync_window_title` sends (as `run` does each turn).
    fn sent_title(app: &mut App) -> String {
        let mut out = Vec::new();
        app.sync_window_title(&mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn each_status_bar_colour_is_drawn() {
        for colour in StatusBarColor::ALL {
            let dir = tempfile::tempdir().unwrap();
            let (mut app, _) = open_app(&dir, &format!("[window]\nstatus_bar = \"{}\"\n", colour.name()));
            assert_eq!(app.workspace.status_bar(), colour);
            let term = draw(&mut app);
            assert_eq!(
                status_bg(&term),
                app.theme.get(colour.theme_key()).bg.unwrap(),
                "{}",
                colour.name()
            );
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_reload_updates_the_title_and_the_colour() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root) = open_app(&dir, "[window]\ntitle = \"api\"\nstatus_bar = \"green\"\n");
        assert_eq!(
            app.identity.title_sequence(),
            "\x1b]2;jed api\x1b\\",
            "the start's title"
        );
        assert_eq!(sent_title(&mut app), "", "enter sent it already");
        assert_eq!(status_bg(&draw(&mut app)), app.theme.get("statusBar.green").bg.unwrap());

        fs::write(
            root.join(".workspace"),
            "[window]\ntitle = \"web\"\nstatus_bar = \"red\"\n",
        )
        .unwrap();
        assert!(app.settle(|a| a.workspace.status_bar() == StatusBarColor::Red).await);
        assert_eq!(sent_title(&mut app), "\x1b]2;jed web\x1b\\", "re-sent, not pushed");
        assert_eq!(sent_title(&mut app), "", "once");
        assert_eq!(status_bg(&draw(&mut app)), app.theme.get("statusBar.red").bg.unwrap());

        // A reload changing only another setting re-sends nothing.
        fs::write(
            root.join(".workspace"),
            "[window]\ntitle = \"web\"\nstatus_bar = \"red\"\n[settings]\ntab_width = 2\n",
        )
        .unwrap();
        assert!(app.settle(|a| a.settings.tab_width == 2).await);
        assert_eq!(sent_title(&mut app), "", "the title didn't change");

        // The override gone: the root's title and the default colour.
        fs::write(root.join(".workspace"), "").unwrap();
        assert!(app.settle(|a| a.identity.title_override().is_none()).await);
        let default = format!(
            "\x1b]2;jed {}\x1b\\",
            crate::recent::display(&root, &crate::paths::home())
        );
        assert_eq!(sent_title(&mut app), default);
        assert_eq!(
            status_bg(&draw(&mut app)),
            app.theme.get("statusBar.blue").bg.unwrap(),
            "the default colour"
        );
    }

    /// The activity bar's marker beside the shown view's icon, and the icon, take the status bar's
    /// background.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_activity_marker_matches_the_status_bar() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _root) = open_app(&dir, "[window]\nstatus_bar = \"red\"\n");
        app.test_execute(crate::command::Command::FocusExplorer);
        assert!(app.ui.side_visible);
        let term = draw(&mut app);
        let red = app.theme.get("statusBar.red").bg.unwrap();
        assert_eq!(status_bg(&term), red);
        let &(y, _) = app.hits.icons.first().unwrap();
        let marker = &term.backend().buffer()[(0, y)];
        assert_eq!(marker.symbol(), "▎");
        assert_eq!(marker.fg, red, "the marker is the status bar's colour");
        assert_eq!(
            term.backend().buffer()[(1, y)].fg,
            red,
            "the icon is the status bar's colour"
        );
        let &(other, _) = app.hits.icons.get(1).unwrap();
        assert_eq!(
            term.backend().buffer()[(1, other)].fg,
            app.theme.get("activityBar").fg.unwrap(),
            "the other icons keep the bar's colour"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_bad_colour_is_reported_and_keeps_the_last_good() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root) = open_app(&dir, "[window]\nstatus_bar = \"green\"\n");
        fs::write(root.join(".workspace"), "[window]\nstatus_bar = \"pink\"\n").unwrap();
        assert!(app.settle(|a| a.workspace.config_error.is_some()).await);
        assert_eq!(
            app.workspace.status_bar(),
            StatusBarColor::Green,
            "the last good value kept"
        );
        assert_eq!(status_bg(&draw(&mut app)), app.theme.get("statusBar.green").bg.unwrap());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn warning_and_error_cells_keep_their_colours() {
        // A tinted bar recolours only the base cells: the warning and error messages keep their
        // own keys (warning's amber on a red bar, error's red on a green bar).
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root) = open_app(&dir, "[window]\nstatus_bar = \"red\"\n");
        let warn = app.theme.get("statusBar.warning").bg.unwrap();
        let red = app.theme.get("statusBar.red").bg.unwrap();
        assert_ne!(warn, red, "warning and the base differ");
        app.message = Some(crate::app::Message {
            text: "careful".into(),
            level: crate::app::Level::Warning,
        });
        let term = draw(&mut app);
        assert!(status_has_bg(&term, warn), "the warning cell kept its colour");
        assert!(status_has_bg(&term, red), "the rest stays red");

        fs::write(root.join(".workspace"), "[window]\nstatus_bar = \"green\"\n").unwrap();
        assert!(app.settle(|a| a.workspace.status_bar() == StatusBarColor::Green).await);
        let err = app.theme.get("statusBar.error").bg.unwrap();
        let green = app.theme.get("statusBar.green").bg.unwrap();
        assert_ne!(err, green, "error and the base differ");
        app.message = Some(crate::app::Message {
            text: "broken".into(),
            level: crate::app::Level::Error,
        });
        let term = draw(&mut app);
        assert!(status_has_bg(&term, err), "the error cell kept its colour");
        assert!(status_has_bg(&term, green), "the rest stays green");
    }
}

/// Mouse in the hosted terminal (`term_mouse`): a shell or task tab whose program asked for the
/// mouse (`CSI ? 1000 / 1002 / 1003 h`, SGR `1006`) gets jed's clicks, drags, moves and wheel as
/// xterm's mouse input at the run's own cells — what `cat` echoes back — its left click also
/// focusing what it lands on; with the mouse off nothing reaches the program and the wheel still
/// scrolls the scrollback, and so does the wheel while the view is scrolled back. The encoder's
/// bytes are `tasks::mouse`'s unit tests.
mod term_mouse {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
    use vt100::{MouseProtocolEncoding, MouseProtocolMode};

    use crate::app::App;
    use crate::command::{Command, ShellCommand};
    use crate::layout;
    use crate::shell_tests::{COUNT_TO_200, dirs, draw, screen_text, scrollback, shell_app};
    use crate::tasks::RunId;

    /// `command` (else nothing), then the shell's `printf` turning the mouse on in `modes`
    /// (`CSI ? n h`) and `cat`, which echoes every byte the mouse sends at it (ESC as `^[`).
    fn echo_mouse(command: Option<&str>, modes: &[u16]) -> Vec<u8> {
        let modes: String = modes.iter().map(|m| format!("\\033[?{m}h")).collect();
        let command = command.map(|c| format!("{c}; ")).unwrap_or_default();
        format!("{command}printf '{modes}'; cat\n").into_bytes()
    }

    /// The task whose template asks for the mouse in `modes` and then echoes what it gets.
    fn mouse_task(modes: &[u16]) -> String {
        let modes: String = modes.iter().map(|m| format!("\\033[?{m}h")).collect();
        format!("[tasks.mouse]\ncommand = '''printf '{modes}'; cat'''\n")
    }

    fn click(app: &mut App, x: u16, y: u16) {
        app.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
        app.mouse(MouseEventKind::Up(MouseButton::Left), x, y);
    }

    /// The shell's mode is on and its encoding SGR: the two the tests below assert.
    fn sgr(app: &App, mode: MouseProtocolMode) -> bool {
        let run = &app.group().active_shell().unwrap().run;
        let screen = run.screen();
        screen.screen().mouse_protocol_mode() == mode
            && screen.screen().mouse_protocol_encoding() == MouseProtocolEncoding::Sgr
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn shell_mouse_clicks_drags_and_the_wheel_reach_its_program() {
        let (_d, root, state) = dirs();
        let mut app = shell_app(&root, &state);
        app.tasks.shell = jterm::testing::fake_shell();
        app.new_shell_in_editor();
        assert!(
            app.group()
                .active_shell()
                .unwrap()
                .run
                .write(&echo_mouse(Some(COUNT_TO_200), &[1000, 1002, 1006]))
        );
        assert!(
            app.settle(|a| sgr(a, MouseProtocolMode::ButtonMotion)).await,
            "the program asked for press / release, motion and SGR:\n{}",
            screen_text(&app)
        );

        let term = draw(&mut app, 100, 30);
        let editor = app.hits.group(app.groups.active).unwrap().editor;
        drop(term);
        // The editor's cell (2, 1) is the run's cell (3, 2).
        let (x, y) = (editor.x + 2, editor.y + 1);
        // A left click also focuses the group, as jed's own clicks do.
        app.ui.focus = crate::app::Focus::SidePanel;
        click(&mut app, x, y);
        assert_eq!(
            app.ui.focus,
            crate::app::Focus::Editor,
            "the click focused the shell's group"
        );
        app.mouse(MouseEventKind::Drag(MouseButton::Left), x + 1, y);
        app.mouse(MouseEventKind::ScrollUp, x + 1, y);
        app.mouse(MouseEventKind::ScrollDown, x + 1, y);
        assert!(
            app.settle(|a| {
                let text = screen_text(a);
                text.contains("^[[<0;3;2M")
                    && text.contains("^[[<0;3;2m")
                    && text.contains("^[[<32;4;2M")
                    && text.contains("^[[<64;4;2M")
                    && text.contains("^[[<65;4;2M")
            })
            .await,
            "the cat echoed the click, the drag and the wheel as SGR bytes:\n{}",
            screen_text(&app)
        );
        assert_eq!(
            scrollback(&app),
            0,
            "the wheel went to the program, not through the scrollback"
        );

        // Scrolled back, a click stays in jed and the wheel scrolls the scrollback again.
        let live = screen_text(&app);
        app.press(KeyCode::PageUp, KeyModifiers::SHIFT);
        let back = scrollback(&app);
        assert!(back > 0, "Shift+PageUp went back:\n{}", screen_text(&app));
        click(&mut app, x, y);
        app.mouse(MouseEventKind::ScrollUp, x, y);
        assert_eq!(scrollback(&app), back + 3, "the wheel scrolled the scrollback");
        app.press_bound(Command::Shell(ShellCommand::Bottom));
        assert_eq!(
            screen_text(&app),
            live,
            "no mouse byte reached the program while scrolled back"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn back_and_forward_drags_and_releases_do_not_reach_the_program() {
        let (_d, root, state) = dirs();
        let mut app = shell_app(&root, &state);
        app.tasks.shell = jterm::testing::fake_shell();
        app.new_shell_in_editor();
        assert!(
            app.group()
                .active_shell()
                .unwrap()
                .run
                .write(&echo_mouse(Some(COUNT_TO_200), &[1000, 1002, 1006]))
        );
        assert!(
            app.settle(|a| sgr(a, MouseProtocolMode::ButtonMotion)).await,
            "the program asked for press / release, motion and SGR:\n{}",
            screen_text(&app)
        );

        let term = draw(&mut app, 100, 30);
        let editor = app.hits.group(app.groups.active).unwrap().editor;
        drop(term);
        let (x, y) = (editor.x + 2, editor.y + 1);
        // The back / forward buttons are jed's (navigation), so their drags and releases are
        // consumed and never forwarded to the program as a phantom button-8 / 9 report.
        app.mouse(MouseEventKind::Drag(MouseButton::Back), x, y);
        app.mouse(MouseEventKind::Up(MouseButton::Back), x, y);
        app.mouse(MouseEventKind::Drag(MouseButton::Forward), x, y);
        app.mouse(MouseEventKind::Up(MouseButton::Forward), x, y);
        // A left click still reaches the program: its press echo is the sentinel that the PTY has
        // drained everything written before it, so any back / forward byte would already show.
        click(&mut app, x, y);
        assert!(
            app.settle(|a| screen_text(a).contains("^[[<0;3;2M")).await,
            "the sentinel click echoed:\n{}",
            screen_text(&app)
        );
        let text = screen_text(&app);
        for code in ["128", "129", "160", "161"] {
            assert!(
                !text.contains(&format!("^[[<{code}")),
                "the back / forward button report {code} reached the program:\n{text}"
            );
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn task_mouse_clicks_and_motion_reach_its_program() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = crate::milestone12_tests::dirs(&dir);
        let mut app = crate::milestone12_tests::open_app(&root, &state, Some(&mouse_task(&[1000, 1003, 1006])));
        // A frame first, as the app always has: the run starts at its tab's size.
        drop(draw(&mut app, 100, 30));
        let id: RunId = app.run_task("mouse").unwrap();
        assert!(
            app.settle(|a| {
                let screen = a.tasks.get(id).unwrap().screen();
                screen.screen().mouse_protocol_mode() == MouseProtocolMode::AnyMotion
                    && screen.screen().mouse_protocol_encoding() == MouseProtocolEncoding::Sgr
            })
            .await,
            "the task asked for any motion and SGR:\n{}",
            task_text(&app, id)
        );

        let term = draw(&mut app, 100, 30);
        let area = layout::task_area(app.hits.regions.panel.unwrap());
        drop(term);
        // The task area's cell (4, 2) is the run's cell (5, 3).
        let (x, y) = (area.x + 4, area.y + 2);
        app.ui.focus = crate::app::Focus::SidePanel;
        click(&mut app, x, y);
        // Any-motion mode sends moves with no button held (code 35).
        app.mouse(MouseEventKind::Moved, x + 2, y);
        app.mouse(MouseEventKind::ScrollDown, x + 2, y);
        assert!(
            app.settle(|a| {
                let text = task_text(a, id);
                text.contains("^[[<0;5;3M")
                    && text.contains("^[[<0;5;3m")
                    && text.contains("^[[<35;7;3M")
                    && text.contains("^[[<65;7;3M")
            })
            .await,
            "the task echoed the click, the move and the wheel as SGR bytes:\n{}",
            task_text(&app, id)
        );
        let run = app.tasks.get(id).unwrap();
        assert_eq!(run.screen().screen().scrollback(), 0, "the wheel went to the task");
        assert_eq!(
            app.ui.focus,
            crate::app::Focus::Panel,
            "the click kept the task tab's keys"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn mouse_off_leaves_clicks_alone_and_the_wheel_scrolls() {
        let (_d, root, state) = dirs();
        let mut app = shell_app(&root, &state);
        app.tasks.shell = jterm::testing::fake_shell();
        app.new_shell_in_editor();
        assert!(
            app.group()
                .active_shell()
                .unwrap()
                .run
                .write(format!("{COUNT_TO_200}\n").as_bytes())
        );
        // The output's own `199` line and the prompt after it, not the echoed `seq 0 199`: the
        // screen must be still before the clicks, or late output reads as their effect.
        assert!(
            app.settle(|a| {
                let text = screen_text(a);
                let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
                lines.ends_with(&["199", "$"])
            })
            .await,
            "the command's output and the next prompt arrived:\n{}",
            screen_text(&app)
        );
        assert_eq!(
            app.group()
                .active_shell()
                .unwrap()
                .run
                .screen()
                .screen()
                .mouse_protocol_mode(),
            MouseProtocolMode::None,
            "the program never asked for the mouse"
        );

        let term = draw(&mut app, 100, 30);
        let editor = app.hits.group(app.groups.active).unwrap().editor;
        drop(term);
        let (x, y) = (editor.x + 2, editor.y + 1);
        let before = screen_text(&app);
        click(&mut app, x, y);
        app.mouse(MouseEventKind::Drag(MouseButton::Left), x + 1, y);
        assert_eq!(
            screen_text(&app),
            before,
            "clicks reached neither the shell's program nor its output"
        );
        assert!(!screen_text(&app).contains("^[["), "nothing was sent as a mouse report");

        // The wheel is jed's: it still scrolls the shell's scrollback.
        app.mouse(MouseEventKind::ScrollUp, x, y);
        assert_eq!(scrollback(&app), 3, "the wheel scrolled the scrollback");
        assert!(
            !screen_text(&app).contains("^[["),
            "the wheel sent no mouse report:\n{}",
            screen_text(&app)
        );
    }

    fn task_text(app: &App, id: RunId) -> String {
        app.tasks.get(id).unwrap().screen().screen().contents()
    }
}

/// The mouse's back / forward buttons run `nav.back` / `nav.forward`. The byte → button parse
/// lives in the crossterm fork; this covers jed's side, whatever the pointer is over.
mod mouse_back_forward {
    use crossterm::event::{MouseButton, MouseEventKind};

    use crate::app::App;

    use super::back_forward::{at, go_to_line, numbered, open_app, place, project, quick_open};

    fn back(app: &mut App) {
        app.mouse(MouseEventKind::Down(MouseButton::Back), 0, 0);
    }

    fn forward(app: &mut App) {
        app.mouse(MouseEventKind::Down(MouseButton::Forward), 0, 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn mouse_back_button_goes_back() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(
            dir.path(),
            &[("a.txt", numbered("a", 100)), ("b.txt", numbered("b", 100))],
        );
        let mut app = open_app(&root, "a.txt");
        go_to_line(&mut app, 5);
        quick_open(&mut app, "b.txt").await;
        assert_eq!(place(&app), at("b.txt", 0));

        back(&mut app);

        assert_eq!(place(&app), at("a.txt", 4));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn mouse_forward_button_goes_forward() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(
            dir.path(),
            &[("a.txt", numbered("a", 100)), ("b.txt", numbered("b", 100))],
        );
        let mut app = open_app(&root, "a.txt");
        go_to_line(&mut app, 5);
        quick_open(&mut app, "b.txt").await;
        assert_eq!(place(&app), at("b.txt", 0));
        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 4));

        forward(&mut app);

        assert_eq!(place(&app), at("b.txt", 0));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn mouse_back_button_does_nothing_with_no_history() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), &[("a.txt", numbered("a", 20))]);
        let mut app = open_app(&root, "a.txt");
        let before = place(&app);
        assert_eq!(before, at("a.txt", 0));

        back(&mut app);

        assert_eq!(place(&app), before);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn mouse_back_forward_drag_and_release_do_not_navigate() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(
            dir.path(),
            &[("a.txt", numbered("a", 100)), ("b.txt", numbered("b", 100))],
        );
        let mut app = open_app(&root, "a.txt");
        go_to_line(&mut app, 5);
        quick_open(&mut app, "b.txt").await;
        assert_eq!(place(&app), at("b.txt", 0));

        // Only the press navigates; the fork also reports back / forward as drags (while held)
        // and releases, which must not.
        app.mouse(MouseEventKind::Drag(MouseButton::Back), 0, 0);
        app.mouse(MouseEventKind::Up(MouseButton::Back), 0, 0);
        app.mouse(MouseEventKind::Drag(MouseButton::Forward), 0, 0);
        app.mouse(MouseEventKind::Up(MouseButton::Forward), 0, 0);
        assert_eq!(place(&app), at("b.txt", 0), "drag / release don't navigate");

        // The history is untouched by the drag / release, so a real press still goes back.
        back(&mut app);
        assert_eq!(place(&app), at("a.txt", 4));
    }
}

/// "File: Copy Path of Active File" and "File: Copy Relative Path of Active File" copy the active
/// file's absolute and workspace-relative path to the clipboard.
mod copy_paths {
    use std::fs;
    use std::path::Path;

    use crossterm::event::{KeyCode as K, KeyModifiers as M};

    use crate::app::{App, InitialFile};
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    /// Runs the palette command titled `title` (Cmd+Shift+P).
    fn palette_command(app: &mut App, title: &str) {
        app.test_execute(Command::ShowCommands);
        app.type_text(title);
        let p = app.palette.as_ref().unwrap();
        assert_eq!(p.rows[p.selected].label, title);
        app.press(K::Enter, M::NONE);
        assert!(app.palette.is_none());
    }

    /// An app on workspace `root` with `file` open.
    fn open_app(root: &Path, file: &Path) -> App {
        let initial = InitialFile {
            buffer: Buffer::open(file).unwrap(),
            goto: None,
        };
        let trust = TrustStore::load(root.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.to_path_buf()), trust, Some(initial), true);
        app.test_start();
        app
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn copy_path_commands_copy_the_absolute_and_relative_paths() {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let root = base.join("proj");
        fs::create_dir_all(root.join("src")).unwrap();
        let file = root.join("src").join("a.rs");
        fs::write(&file, "fn main() {}\n").unwrap();

        let mut app = open_app(&root, &file);

        // "File: Copy Path of Active File" puts the absolute path on the clipboard.
        palette_command(&mut app, "File: Copy Path of Active File");
        assert_eq!(app.clipboard.read().unwrap(), file.display().to_string());

        // "File: Copy Relative Path of Active File" puts the path relative to the workspace root.
        palette_command(&mut app, "File: Copy Relative Path of Active File");
        assert_eq!(app.clipboard.read().unwrap(), "src/a.rs");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn copy_path_uses_the_active_diff_tabs_file() {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let root = base.join("proj");
        fs::create_dir_all(root.join("src")).unwrap();
        let file = root.join("src").join("a.rs");
        fs::write(&file, "fn main() {}\n").unwrap();

        let mut app = open_app(&root, &file);
        app.open_diff(file.clone(), crate::diff_view::Pair::SAVED);
        assert!(app.group().active_diff().is_some());

        palette_command(&mut app, "File: Copy Path of Active File");
        assert_eq!(app.clipboard.read().unwrap(), file.display().to_string());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn copy_relative_path_falls_back_to_absolute_outside_the_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let root = base.join("proj");
        fs::create_dir_all(&root).unwrap();
        let outside = base.join("outside.txt");
        fs::write(&outside, "x\n").unwrap();

        let mut app = open_app(&root, &outside);

        palette_command(&mut app, "File: Copy Relative Path of Active File");
        assert_eq!(app.clipboard.read().unwrap(), outside.display().to_string());
    }
}

mod live_reload {
    use std::fs;
    use std::path::{Path, PathBuf};

    use crossterm::event::{KeyCode as K, KeyModifiers as M};

    use crate::app::{App, InitialFile, Level, Mode};
    use crate::buffer::Buffer;
    use crate::command::{Command, Motion};
    use crate::config::keymap::{self, Keymap, Platform};
    use crate::config::settings;
    use crate::workspace::Workspace;
    use crate::workspace::trust::TrustStore;

    fn line_start() -> Command {
        Command::Move {
            motion: Motion::LineStart,
            select: false,
        }
    }

    fn line_end() -> Command {
        Command::Move {
            motion: Motion::LineEnd,
            select: false,
        }
    }

    fn write(root: &Path, rel: &str, text: &str) -> PathBuf {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    /// An app as `main` builds it: `<dir>/ws` (`.workspace` text `workspace`) with `a.txt` (holding
    /// `text`) open, and `<dir>/config` (outside the workspace) holding `settings.toml` (text
    /// `user`) and, unless `keys` is empty, `keybindings.toml`. Returns it, the root and the config
    /// dir.
    fn open_app(
        dir: &tempfile::TempDir,
        user: &str,
        workspace: &str,
        keys: &str,
        text: &str,
    ) -> (App, PathBuf, PathBuf) {
        let base = crate::workspace::normalize(dir.path());
        let config_dir = base.join("config");
        let user_file = write(&config_dir, settings::FILE_NAME, user);
        if !keys.is_empty() {
            write(&config_dir, keymap::FILE_NAME, keys);
        }
        let root = base.join("ws");
        write(&root, ".workspace", workspace);
        let path = write(&root, "a.txt", text);
        let loaded = settings::load(&user_file);
        let ws = Workspace::load(root.clone()).with_user_settings(loaded.overrides);
        let trust = TrustStore::load(base.join("trust.toml"));
        let initial = crate::app::InitialFile {
            buffer: Buffer::open(&path).unwrap(),
            goto: None,
        };
        let mut app = App::new(ws, trust, Some(initial), true);
        app.config_dir = config_dir.clone();
        let (km, keymap_errors) = Keymap::load(&config_dir.join(keymap::FILE_NAME), Platform::current());
        let mut errors = loaded.errors;
        errors.extend(keymap_errors);
        app.set_keymap(km, errors);
        app.enable_file_watching();
        app.test_start();
        (app, root, config_dir)
    }

    fn text(app: &App) -> String {
        app.active_buffer().unwrap().rope.to_string()
    }

    fn head(app: &App) -> usize {
        app.group().active_tab().unwrap().view.selections.primary().head.0
    }

    fn message(app: &App) -> String {
        app.message.as_ref().map(|m| m.text.clone()).unwrap_or_default()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn live_reload_settings_apply_live_under_the_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root, config_dir) = open_app(
            &dir,
            "[settings]\ninsert_spaces = false\n",
            "[settings]\nauto_close_pairs = true\n",
            "",
            "x\n",
        );
        assert!(app.settings.auto_close_pairs && !app.settings.insert_spaces);

        // The file changes on disk: the user's values apply without a restart.
        fs::write(
            config_dir.join(settings::FILE_NAME),
            "[settings]\nauto_close_pairs = false\ntab_width = 2\n",
        )
        .unwrap();
        assert!(
            app.settle(|a| a.settings.tab_width == 2).await,
            "settings.toml reloaded"
        );
        assert_eq!(message(&app), "Reloaded settings.toml");
        assert!(
            app.settings.insert_spaces,
            "a key the new file drops is back to its default"
        );
        assert!(app.settings.auto_close_pairs, ".workspace still wins per key");

        // `.workspace`'s override goes: the reloaded user value shows (it was stored, not just
        // applied), and editing is affected at once.
        fs::write(root.join(".workspace"), "[settings]\n").unwrap();
        assert!(
            app.settle(|a| !a.settings.auto_close_pairs).await,
            "the user's value applies"
        );
        assert_eq!(app.settings.tab_width, 2, "the reloaded settings stay");
        app.press(K::End, M::NONE);
        app.type_text("(");
        assert_eq!(text(&app), "x(\n", "auto-close is off without a restart");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn live_reload_keybindings_rebind_a_key() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _root, config_dir) = open_app(&dir, "", "", "", "abc\ndef\n");
        app.press(K::End, M::NONE);
        assert_eq!(head(&app), 3);
        app.press(K::Char('h'), M::CONTROL | M::ALT);
        assert_eq!(head(&app), 3, "ctrl+alt+h is unbound before the file exists");

        // The file appears with the binding: the key works without a restart.
        fs::write(
            config_dir.join(keymap::FILE_NAME),
            "[[binding]]\nkey = \"ctrl+alt+h\"\ncommand = \"cursor.home\"\n",
        )
        .unwrap();
        assert!(
            app.settle(|a| a
                .keymap
                .binding_for(line_start())
                .is_some_and(|k| k.code == K::Char('h')))
                .await,
            "keybindings.toml reloaded: {:?}",
            app.message.as_ref().map(|m| &m.text)
        );
        assert_eq!(message(&app), "Reloaded keybindings.toml");
        app.press(K::Char('h'), M::CONTROL | M::ALT);
        assert_eq!(head(&app), 0, "the new binding ran");

        // A second edit replaces it live too.
        fs::write(
            config_dir.join(keymap::FILE_NAME),
            "[[binding]]\nkey = \"ctrl+alt+h\"\ncommand = \"cursor.end\"\n",
        )
        .unwrap();
        assert!(
            app.settle(|a| a.keymap.binding_for(line_end()).is_some_and(|k| k.code == K::Char('h')))
                .await,
            "the second edit reloaded"
        );
        app.press(K::Char('h'), M::CONTROL | M::ALT);
        assert_eq!(head(&app), 3, "the new binding ran");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn live_reload_a_bad_file_keeps_the_last_good_value() {
        let dir = tempfile::tempdir().unwrap();
        let keys = "[[binding]]\nkey = \"ctrl+alt+h\"\ncommand = \"cursor.home\"\n";
        let (mut app, _root, config_dir) = open_app(&dir, "[settings]\ntab_width = 2\n", "", keys, "abc\n");
        assert_eq!(app.settings.tab_width, 2);

        // A settings.toml that can't be parsed is reported; the last good settings stay.
        fs::write(config_dir.join(settings::FILE_NAME), "[settings]\ntab_width = ").unwrap();
        assert!(
            app.settle(|a| a
                .message
                .as_ref()
                .is_some_and(|m| m.level == Level::Error && m.text.contains(settings::FILE_NAME)))
                .await,
            "the parse error is reported: {:?}",
            app.message.as_ref().map(|m| &m.text)
        );
        assert_eq!(app.settings.tab_width, 2, "the last good settings stay");
        // A bad key still applies the rest.
        fs::write(
            config_dir.join(settings::FILE_NAME),
            "[settings]\ntab_width = 3\nauto_close_pairs = \"nope\"\n",
        )
        .unwrap();
        assert!(app.settle(|a| a.settings.tab_width == 3).await, "the good keys apply");
        assert!(app.settings.auto_close_pairs, "the bad key is skipped");
        assert!(
            app.message.as_ref().is_some_and(|m| m.level == Level::Error),
            "the bad key is reported"
        );

        // A keybindings.toml that can't be parsed is reported too; the last good keymap stays.
        app.press(K::End, M::NONE);
        app.press(K::Char('h'), M::CONTROL | M::ALT);
        assert_eq!(head(&app), 0, "the loaded binding works");
        fs::write(config_dir.join(keymap::FILE_NAME), "[[binding]\nkey = \"ctrl+alt+h\"\n").unwrap();
        assert!(
            app.settle(|a| a
                .message
                .as_ref()
                .is_some_and(|m| m.level == Level::Error && m.text.contains(keymap::FILE_NAME)))
                .await,
            "the parse error is reported: {:?}",
            app.message.as_ref().map(|m| &m.text)
        );
        app.press(K::End, M::NONE);
        app.press(K::Char('h'), M::CONTROL | M::ALT);
        assert_eq!(head(&app), 0, "the last good keymap stays");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn live_reload_settings_update_the_user_language_servers() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _root, config_dir) = open_app(&dir, "[settings]\n", "", "", "x\n");
        assert!(app.lsp.builtins.user.is_empty());

        fs::write(
            config_dir.join(settings::FILE_NAME),
            "[lsp.rust]\ncommand = \"my-rust-analyzer\"\nargs = [\"--log\"]\n",
        )
        .unwrap();
        assert!(
            app.settle(|a| a.lsp.builtins.user.contains_key("rust")).await,
            "the user's server arrived: {:?}",
            app.message.as_ref().map(|m| &m.text)
        );
        let server = &app.lsp.builtins.user["rust"];
        assert_eq!(
            (server.command.as_str(), server.args.as_slice()),
            ("my-rust-analyzer", &["--log".to_string()][..])
        );
        assert!(!server.from_workspace);

        // An unknown language id is reported; the rest of the file still applies and that server
        // is gone.
        fs::write(
            config_dir.join(settings::FILE_NAME),
            "[settings]\ntab_width = 2\n[lsp.klingon]\ncommand = \"klingon-ls\"\n",
        )
        .unwrap();
        assert!(
            app.settle(|a| a
                .message
                .as_ref()
                .is_some_and(|m| m.level == Level::Error && m.text.contains("klingon")))
                .await,
            "the unknown id is reported: {:?}",
            app.message.as_ref().map(|m| &m.text)
        );
        assert_eq!(app.settings.tab_width, 2, "the settings part applies");
        assert!(app.lsp.builtins.user.is_empty(), "the bad id brought no server");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn live_reload_settings_reload_in_single_file_mode() {
        let dir = tempfile::tempdir().unwrap();
        let base = crate::workspace::normalize(dir.path());
        let config_dir = base.join("config");
        let user_file = write(&config_dir, settings::FILE_NAME, "[settings]\ntab_width = 2\n");
        let file = write(&base.join("doc"), "a.txt", "x\n");
        let loaded = settings::load(&user_file);
        let ws = Workspace::load(crate::workspace::root_for_file(&file)).with_user_settings(loaded.overrides);
        let trust = TrustStore::load(base.join("trust.toml"));
        let initial = InitialFile {
            buffer: Buffer::open(&file).unwrap(),
            goto: None,
        };
        let identity = App::start_identity(&ws, Mode::SingleFile, Some(&initial));
        let mut app = App::new_in(
            Mode::SingleFile,
            ws,
            trust,
            Some(initial),
            identity,
            crate::app::KeySource::Kitty,
        );
        app.config_dir = config_dir.clone();
        let (km, keymap_errors) = Keymap::load(&config_dir.join(keymap::FILE_NAME), Platform::current());
        let mut errors = loaded.errors;
        errors.extend(keymap_errors);
        app.set_keymap(km, errors);
        app.enable_file_watching();
        app.test_start();
        assert_eq!(app.settings.tab_width, 2);

        // A settings.toml change on disk reaches single file mode too: its watcher lets the
        // config dir's children through, not just the open file.
        fs::write(config_dir.join(settings::FILE_NAME), "[settings]\ntab_width = 4\n").unwrap();
        assert!(
            app.settle(|a| a.settings.tab_width == 4).await,
            "settings.toml reloaded in single file mode: {:?}",
            app.message.as_ref().map(|m| &m.text)
        );
    }
}

/// Terminal scroll bars: a shell tab and each task tab reserve their last column for a vertical
/// bar, exactly as the editor does — a thumb only once output has scrolled off the top, at the
/// bottom on the live screen and moving to the top as the view scrolls back; click / drag, hover
/// and the wheel work through `app/scrollbar.rs`. A fresh terminal shows no thumb but a reserved
/// track.
mod term_scroll_bar {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

    use crate::app::App;
    use crate::command::{Command, ShellCommand};
    use crate::layout::{self, PanelTab, ScrollTarget};
    use crate::scrollbar::Scrollable;
    use crate::shell_tests::{COUNT_TO_200, dirs, draw, screen_text, scrollback, shell_app};
    use crate::tasks::RunId;

    /// The task template printing 0..199, one per line (more than a panel's rows).
    fn count_task() -> String {
        format!("[tasks.t]\ncommand = '''{COUNT_TO_200}'''\n")
    }

    fn task_text(app: &App, id: RunId) -> String {
        app.tasks.get(id).unwrap().screen().screen().contents()
    }

    fn task_back(app: &App, id: RunId) -> usize {
        app.tasks.get(id).unwrap().screen().screen().scrollback()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_shell_has_a_scroll_bar_that_scrolls_its_scrollback() {
        let (_d, root, state) = dirs();
        let mut app = shell_app(&root, &state);
        app.tasks.shell = jterm::testing::fake_shell();
        app.new_shell_in_editor();
        assert!(
            app.group()
                .active_shell()
                .unwrap()
                .run
                .write(format!("{COUNT_TO_200}\n").as_bytes())
        );
        assert!(
            app.settle(|a| screen_text(a).lines().any(|l| l.trim_end() == "199"))
                .await,
            "the command's output arrived:\n{}",
            screen_text(&app)
        );

        let term = draw(&mut app, 100, 30);
        let hit = app.hits.group(app.groups.active).unwrap();
        let editor = hit.editor;
        let bar = hit.scrollbar.expect("a scroll bar for the shell");
        drop(term);
        assert_eq!(bar.track.width, 1);
        assert_eq!(editor.x + editor.width, bar.track.x, "the terminal ends before the bar");
        let scroll = app.group().active_shell().unwrap().run.scrollable().scroll();
        assert!(scroll.shown, "output scrolled off the top: a thumb");
        assert_eq!(scroll.top, scroll.max_top, "live screen: thumb at the bottom");
        assert_eq!(
            bar.thumb,
            scroll.vthumb(bar.track.height),
            "drawn where the hit map says"
        );

        // Ctrl+Home scrolls to the oldest output: the thumb moves to the top.
        app.press_bound(Command::Shell(ShellCommand::Top));
        assert!(scrollback(&app) > 0);
        let term = draw(&mut app, 100, 30);
        let bar = app.hits.group(app.groups.active).unwrap().scrollbar.unwrap();
        drop(term);
        let scroll = app.group().active_shell().unwrap().run.scrollable().scroll();
        assert_eq!(scroll.top, 0, "oldest output: thumb at the top");
        assert_eq!(bar.thumb, scroll.vthumb(bar.track.height));

        // Dragging the thumb scrolls: to the live screen, then back to the oldest output.
        let track = bar.track;
        app.mouse(MouseEventKind::Down(MouseButton::Left), track.x, track.y);
        app.mouse(
            MouseEventKind::Drag(MouseButton::Left),
            track.x,
            track.y + track.height - 1,
        );
        app.mouse(
            MouseEventKind::Up(MouseButton::Left),
            track.x,
            track.y + track.height - 1,
        );
        assert_eq!(scrollback(&app), 0, "dragged to the live screen");
        app.mouse(
            MouseEventKind::Down(MouseButton::Left),
            track.x,
            track.y + track.height - 1,
        );
        app.mouse(MouseEventKind::Drag(MouseButton::Left), track.x, track.y);
        app.mouse(MouseEventKind::Up(MouseButton::Left), track.x, track.y);
        assert!(scrollback(&app) > 0, "dragged back to the oldest output");

        // The wheel over the bar scrolls the scrollback, as over the shell.
        app.press_bound(Command::Shell(ShellCommand::Bottom));
        assert_eq!(scrollback(&app), 0);
        app.mouse(MouseEventKind::ScrollUp, track.x, track.y + 2);
        assert_eq!(scrollback(&app), 3, "the wheel over the bar scrolls back");
        app.mouse(MouseEventKind::ScrollDown, track.x, track.y + 2);
        assert_eq!(scrollback(&app), 0, "and forward again");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_fresh_shell_shows_a_reserved_track_with_no_thumb() {
        let (_d, root, state) = dirs();
        let mut app = shell_app(&root, &state);
        app.tasks.shell = jterm::testing::fake_shell();
        app.new_shell_in_editor();
        let term = draw(&mut app, 100, 30);
        let hit = app.hits.group(app.groups.active).unwrap();
        let bar = hit.scrollbar.expect("a reserved track");
        assert_eq!(bar.track.width, 1);
        assert_eq!(bar.thumb, None, "no output scrolled off the top");
        assert_eq!(hit.editor.x + hit.editor.width, bar.track.x);
        drop(term);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_task_tab_has_a_scroll_bar_that_scrolls_its_scrollback() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = crate::milestone12_tests::dirs(&dir);
        let mut app = crate::milestone12_tests::open_app(&root, &state, Some(&count_task()));
        app.tasks.shell = jterm::testing::fake_shell();
        drop(draw(&mut app, 100, 30));
        let id = app.run_task("t").unwrap();
        assert!(
            app.settle(|a| task_text(a, id).lines().any(|l| l.trim_end() == "199"))
                .await,
            "the task's output arrived:\n{}",
            task_text(&app, id)
        );

        let target = ScrollTarget::Panel(PanelTab::Task(id));
        let term = draw(&mut app, 100, 30);
        let panel = app.hits.regions.panel.unwrap();
        let area = layout::task_area(panel);
        let bar = app.hits.scrollbar(target).expect("a scroll bar for the task");
        drop(term);
        assert_eq!(bar.track.width, 1);
        assert_eq!(area.x + area.width, bar.track.x, "the terminal ends before the bar");
        let scroll = app.tasks.get(id).unwrap().scrollable().scroll();
        assert!(scroll.shown);
        assert_eq!(scroll.top, scroll.max_top, "live screen: thumb at the bottom");
        assert_eq!(bar.thumb, scroll.vthumb(bar.track.height));

        // Shift+PageUp scrolls back a page: the thumb moves toward the top.
        app.press(KeyCode::PageUp, KeyModifiers::SHIFT);
        let back = task_back(&app, id);
        assert!(back > 0);
        let term = draw(&mut app, 100, 30);
        let bar = app.hits.scrollbar(target).unwrap();
        drop(term);
        let scroll = app.tasks.get(id).unwrap().scrollable().scroll();
        assert_eq!(scroll.top, scroll.max_top - back);
        assert_eq!(bar.thumb, scroll.vthumb(bar.track.height));

        // Dragging to the top scrolls to the oldest output, and the wheel over the bar scrolls.
        let track = bar.track;
        app.mouse(
            MouseEventKind::Down(MouseButton::Left),
            track.x,
            track.y + track.height - 1,
        );
        app.mouse(MouseEventKind::Drag(MouseButton::Left), track.x, track.y);
        app.mouse(MouseEventKind::Up(MouseButton::Left), track.x, track.y);
        let at_top = task_back(&app, id);
        assert!(at_top > 0, "dragged to the oldest output");
        let term = draw(&mut app, 100, 30);
        let bar = app.hits.scrollbar(target).unwrap();
        drop(term);
        let scroll = app.tasks.get(id).unwrap().scrollable().scroll();
        assert_eq!(scroll.top, 0, "the thumb is at the top");
        assert_eq!(bar.thumb, scroll.vthumb(bar.track.height));

        app.mouse(MouseEventKind::ScrollDown, track.x, track.y + 2);
        assert_eq!(
            task_back(&app, id),
            at_top - 3,
            "the wheel over the bar scrolls forward"
        );
        app.mouse(MouseEventKind::ScrollUp, track.x, track.y + 2);
        assert_eq!(task_back(&app, id), at_top, "and back");
    }
}

mod text_pointer {
    use crossterm::event::{MouseButton, MouseEventKind as K};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::layout::SplitDir;
    use crate::milestone_tests::test_app;
    use crate::terminal::{Pointer, set_pointer};

    fn draw(app: &mut App, term: &mut Terminal<TestBackend>) {
        term.draw(|f| crate::ui::render(f, app)).unwrap();
    }

    fn pointer_at(app: &mut App, x: u16, y: u16) -> Pointer {
        app.mouse(K::Moved, x, y);
        app.pointer
    }

    #[test]
    fn text_pointer_bytes() {
        if std::env::var_os("TMUX").is_some() {
            return;
        }
        let mut out = Vec::new();
        set_pointer(&mut out, Pointer::Text).unwrap();
        assert_eq!(out, b"\x1b]22;text\x1b\\");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_pointer_over_text_and_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path(), Buffer::from_str(&"hello world\n".repeat(200)));
        let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
        app.ui.side_visible = true;
        app.test_execute(Command::SplitRight);
        draw(&mut app, &mut term);

        let g = app.hits.group(app.groups.active).unwrap().clone();
        assert_eq!(pointer_at(&mut app, g.text.x + 2, g.text.y), Pointer::Text);
        assert_eq!(pointer_at(&mut app, g.text.x - 1, g.text.y), Pointer::Default, "gutter");
        assert_eq!(pointer_at(&mut app, g.text.x + 2, g.text.y + 3), Pointer::Text);
        let bar = g.scrollbar.expect("200 lines scroll").track;
        assert_eq!(pointer_at(&mut app, bar.x, bar.y + 3), Pointer::Default, "scroll bar");
        assert_eq!(pointer_at(&mut app, g.text.x + 2, g.text.y + 3), Pointer::Text);
        // An overlay over the text (the hover popup) is not text.
        let popup = ratatui::layout::Rect::new(g.text.x + 1, g.text.y + 2, 10, 3);
        app.hits.hover = Some(popup);
        assert_eq!(
            pointer_at(&mut app, popup.x + 2, popup.y + 1),
            Pointer::Default,
            "hover popup"
        );
        app.hits.hover = None;
        // The other group's text too.
        let other = app.hits.groups.iter().find(|h| h.id != g.id).unwrap().clone();
        assert_eq!(pointer_at(&mut app, other.text.x + 2, other.text.y), Pointer::Text);
        assert_eq!(
            pointer_at(&mut app, g.tab_bar.x + 2, g.tab_bar.y),
            Pointer::Default,
            "tab"
        );
        let div = app
            .hits
            .dividers
            .iter()
            .find(|d| d.id.dir == SplitDir::Right)
            .unwrap()
            .rect;
        assert_eq!(
            pointer_at(&mut app, div.x, div.y + 2),
            Pointer::ColResize,
            "divider wins"
        );
        // Selecting text keeps the I-beam, even off the text; the release drops it there.
        app.mouse(K::Down(MouseButton::Left), g.text.x + 1, g.text.y);
        app.mouse(K::Drag(MouseButton::Left), g.text.x + 3, g.text.y);
        assert_eq!(app.pointer, Pointer::Text);
        app.mouse(K::Drag(MouseButton::Left), g.tab_bar.x + 2, g.tab_bar.y);
        assert_eq!(app.pointer, Pointer::Text, "still selecting");
        app.mouse(K::Up(MouseButton::Left), g.tab_bar.x + 2, g.tab_bar.y);
        assert_eq!(app.pointer, Pointer::Default, "released over the tab bar");
        // Dragging the divider keeps its arrow over the text.
        app.mouse(K::Down(MouseButton::Left), div.x, div.y + 2);
        app.mouse(K::Drag(MouseButton::Left), g.text.x + 3, div.y + 2);
        assert_eq!(app.pointer, Pointer::ColResize, "the divider's drag wins over text");
        app.mouse(K::Up(MouseButton::Left), g.text.x + 3, div.y + 2);
        draw(&mut app, &mut term);
        let g = app.hits.group(app.groups.active).unwrap().clone();

        // The find widget's inputs.
        app.test_execute(Command::OpenReplace);
        draw(&mut app, &mut term);
        let f = app.hits.find.unwrap();
        assert_eq!(pointer_at(&mut app, f.query.x + 1, f.query.y), Pointer::Text);
        let r = f.replace.unwrap();
        assert_eq!(pointer_at(&mut app, r.x + 1, r.y), Pointer::Text);
        assert_eq!(pointer_at(&mut app, f.toggles[0].x, f.toggles[0].y), Pointer::Default);
        // Selecting in an input keeps the I-beam, even over its toggles.
        app.mouse(K::Down(MouseButton::Left), f.query.x + 1, f.query.y);
        app.mouse(K::Drag(MouseButton::Left), f.toggles[0].x, f.toggles[0].y);
        assert_eq!(app.pointer, Pointer::Text, "selecting in the find input");
        app.mouse(K::Up(MouseButton::Left), f.toggles[0].x, f.toggles[0].y);
        assert_eq!(app.pointer, Pointer::Default, "released over a toggle");

        // The Search view's inputs.
        app.test_execute(Command::Search(crate::command::SearchCommand::ReplaceInFiles));
        draw(&mut app, &mut term);
        let s = app.hits.search.clone().unwrap();
        assert_eq!(pointer_at(&mut app, s.inputs[0].x + 1, s.inputs[0].y), Pointer::Text);
        assert_eq!(pointer_at(&mut app, s.replace.x + 1, s.replace.y), Pointer::Text);
        assert_eq!(pointer_at(&mut app, s.toggles[0].x, s.toggles[0].y), Pointer::Default);
        let side = app.hits.regions.side.unwrap();
        let below = side.y + side.height - 2;
        assert!(below > s.replace.y + 2, "a row below the inputs");
        assert_eq!(
            pointer_at(&mut app, side.x + 2, below),
            Pointer::Default,
            "the view below its inputs"
        );

        // The palette's input; elsewhere under it is the terminal's own.
        app.test_execute(Command::GoToLine);
        draw(&mut app, &mut term);
        let p = app.hits.palette.unwrap();
        assert_eq!(pointer_at(&mut app, p.input.x + 1, p.input.y), Pointer::Text);
        assert_eq!(pointer_at(&mut app, g.text.x + 2, g.text.y + 5), Pointer::Default);
        app.press(crossterm::event::KeyCode::Esc, crossterm::event::KeyModifiers::NONE);

        // The prompt's input.
        app.test_execute(Command::Explorer(crate::command::ExplorerCommand::NewFile));
        draw(&mut app, &mut term);
        let i = app.hits.prompt_input.expect("prompt input drawn");
        assert_eq!(pointer_at(&mut app, i.x + 1, i.y), Pointer::Text);
        assert_eq!(pointer_at(&mut app, i.x + 1, i.y - 1), Pointer::Default);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn text_pointer_not_over_a_hex_view() {
        let dir = tempfile::tempdir().unwrap();
        let root = super::back_forward::project(dir.path(), &[("a.txt", "hello world\n".repeat(5))]);
        let mut app = super::back_forward::open_app(&root, "a.txt");
        let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
        draw(&mut app, &mut term);
        let g = app.hits.group(app.groups.active).unwrap().clone();
        assert_eq!(
            pointer_at(&mut app, g.editor.x + 12, g.editor.y + 1),
            Pointer::Text,
            "the text tab"
        );
        app.test_execute(Command::ReopenAsHex);
        assert!(app.settle(|a| a.active_hex().is_some()).await);
        draw(&mut app, &mut term);
        let g = app.hits.group(app.groups.active).unwrap().clone();
        assert_eq!(pointer_at(&mut app, g.editor.x + 12, g.editor.y + 1), Pointer::Default);
    }

    /// A diff view's two text panes have the I-beam; its Stage / Revert buttons don't.
    #[tokio::test(flavor = "multi_thread")]
    async fn text_pointer_over_diff_panes_not_buttons() {
        use super::revert_hunks as rh;
        let (original, changed) = rh::three_changes();
        let (_d, root, state) = rh::project(&original, &changed);
        let mut app = rh::open_app(&root, &state, None).await;
        app.open_diff(root.join("f.txt"), crate::diff_view::Pair::UNSTAGED);
        assert!(rh::settle_diffs(&mut app).await);
        let mut term = Terminal::new(TestBackend::new(150, 60)).unwrap();
        draw(&mut app, &mut term);
        let d = rh::diff_hit(&app);
        let rows = d.rows;
        let last = rows.y + rows.height - 1;
        assert_eq!(pointer_at(&mut app, rows.x + 8, last), Pointer::Text, "left pane");
        assert_eq!(
            pointer_at(&mut app, rows.x + rows.width * 3 / 4, last),
            Pointer::Text,
            "right pane"
        );
        let (stage, _) = d.buttons[0];
        assert_eq!(
            pointer_at(&mut app, stage.x + 1, stage.y),
            Pointer::Default,
            "Stage button"
        );
        let (revert, _) = d.reverts[0];
        assert_eq!(
            pointer_at(&mut app, revert.x + 1, revert.y),
            Pointer::Default,
            "Revert button"
        );
        let g = app.hits.group(app.groups.active).unwrap().clone();
        assert_eq!(
            pointer_at(&mut app, g.tab_bar.x + 2, g.tab_bar.y),
            Pointer::Default,
            "tab"
        );
        // Selecting in a pane keeps the I-beam, even off the text.
        app.mouse(K::Down(MouseButton::Left), rows.x + 8, rows.y + 1);
        app.mouse(K::Drag(MouseButton::Left), rows.x + 10, rows.y + 1);
        assert_eq!(app.pointer, Pointer::Text, "selecting in the diff");
        app.mouse(K::Drag(MouseButton::Left), g.tab_bar.x + 2, g.tab_bar.y);
        assert_eq!(app.pointer, Pointer::Text, "still selecting");
        app.mouse(K::Up(MouseButton::Left), g.tab_bar.x + 2, g.tab_bar.y);
        assert_eq!(app.pointer, Pointer::Default, "released over the tab bar");
    }

    /// A merge conflict's action-row buttons are buttons, not text.
    #[tokio::test(flavor = "multi_thread")]
    async fn text_pointer_not_over_merge_buttons() {
        let dir = tempfile::tempdir().unwrap();
        let text = concat!(
            "a\n",
            "<<<<<<",
            "< HEAD\nours\n",
            "======",
            "=\ntheirs\n",
            ">>>>>>",
            "> other\nb\n"
        );
        let mut app = test_app(dir.path(), Buffer::from_str(text));
        let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
        draw(&mut app, &mut term);
        let g = app.hits.group(app.groups.active).unwrap().clone();
        let (button, _, _) = *g.merge_buttons.first().expect("the conflict's action row drawn");
        assert_eq!(
            pointer_at(&mut app, button.x + 1, button.y),
            Pointer::Default,
            "a merge button"
        );
        assert_eq!(
            pointer_at(&mut app, g.text.x + 1, g.text.y),
            Pointer::Text,
            "line 1's text"
        );
    }

    /// A shell tab keeps the terminal's own pointer (its program draws the text) unless its
    /// program sets one (`terminal_mouse_passthrough`).
    #[tokio::test(flavor = "multi_thread")]
    async fn text_pointer_not_over_a_shell() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app(dir.path(), Buffer::from_str("hello\n"));
        app.test_start();
        app.tasks.shell = jterm::testing::fake_shell();
        app.test_execute(Command::NewShell);
        let mut term = Terminal::new(TestBackend::new(100, 40)).unwrap();
        draw(&mut app, &mut term);
        let shell = app.terminals.active;
        let s = app.hits.group(shell).expect("the terminal area's group drawn").clone();
        assert_eq!(
            pointer_at(&mut app, s.editor.x + 2, s.editor.y + 1),
            Pointer::Default,
            "shell"
        );
        let g = app.hits.group(app.groups.active).unwrap().clone();
        assert_eq!(
            pointer_at(&mut app, g.text.x + 1, g.text.y),
            Pointer::Text,
            "the editor's text"
        );
        assert_eq!(
            pointer_at(&mut app, s.editor.x + 2, s.editor.y + 1),
            Pointer::Default,
            "back to the shell"
        );
    }
}

/// discard_changes: "Git: Discard Changes" / "Discard All Changes" and the `↶` button in the
/// Source Control view, through real keys, clicks and the confirm prompt.
mod discard_changes {
    use std::fs;
    use std::path::Path;

    use crossterm::event::{KeyCode, KeyModifiers as M, MouseButton, MouseEventKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::{App, Prompt};
    use crate::command::Command;
    use crate::git::test_repo::git;
    use crate::history;
    use crate::milestone10_tests::{
        dirs, draw_sized, file, focus_scm, open_file_app, scm_repo, scm_row, selected_key, settle_git, settle_stage,
    };
    use crate::scm::{RowKey, Section};

    /// The screen's text, one line per row.
    fn screen(app: &mut App) -> String {
        let term = draw_sized(app, 100, 30);
        let buf = term.backend().buffer();
        let mut s = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                s.push_str(buf[(x, y)].symbol());
            }
            s.push('\n');
        }
        s
    }

    /// `scm_repo` with the app on `a.txt`, status loaded, the Source Control view focused.
    async fn setup(root: &Path, state: &Path) -> App {
        scm_repo(root);
        let mut app = open_file_app(root, state, "a.txt");
        assert!(settle_git(&mut app, |s| s.entry(Path::new("sub/e.txt")).is_some()).await);
        focus_scm(&mut app);
        app
    }

    fn select(app: &mut App, key: &RowKey) {
        let status = app.git.status.as_ref().unwrap();
        let rows = app.scm.rows(status);
        assert!(app.scm.select_key(&rows, key), "{key:?}");
    }

    fn message(app: &App) -> String {
        app.message.as_ref().map(|m| m.text.clone()).unwrap_or_default()
    }

    fn confirm(app: &mut App) {
        assert!(matches!(app.prompt, Some(Prompt::ConfirmDiscard { .. })), "asks first");
        app.press(KeyCode::Char('d'), M::NONE);
    }

    fn read(root: &Path, name: &str) -> String {
        fs::read_to_string(root.join(name)).unwrap_or_else(|e| format!("<{e}>"))
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn discard_a_closed_file_keeps_the_staged_part() {
        let (_d, root, state) = dirs();
        let mut app = setup(&root, &state).await;
        let index = git(&root, &["ls-files", "-s"]);
        select(&mut app, &file(Section::Changes, "c.txt"));
        app.test_execute(Command::DiscardChanges);
        assert_eq!(read(&root, "c.txt"), "c3\n", "nothing before the answer");
        let text = screen(&mut app);
        assert!(text.contains("Discard changes in proj/c.txt?"), "{text}");
        assert!(text.contains("rewritten on disk now"), "{text}");
        assert!(!text.contains("Trash"), "{text}");
        confirm(&mut app);
        assert!(
            app.settle(|a| a.diffs.staging == 0 && a.file_history.running() == 0 && !a.git.running())
                .await
        );
        assert_eq!(read(&root, "c.txt"), "c2\n");
        assert_eq!(git(&root, &["ls-files", "-s"]), index, "the index is untouched");
        assert_eq!(git(&root, &["status", "--porcelain", "c.txt"]), "M  c.txt\n");
        assert!(
            message(&app).contains("Discarded changes in 1 file"),
            "{}",
            message(&app)
        );
        // The text before is kept in the file history.
        let entries = history::entries(&root, Path::new("c.txt")).unwrap();
        assert_eq!(entries.len(), 1);
        let kept = history::read(&root, Path::new("c.txt"), &entries[0].id).unwrap();
        assert_eq!(kept, b"c3\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn discard_cancel_leaves_the_file() {
        let (_d, root, state) = dirs();
        let mut app = setup(&root, &state).await;
        select(&mut app, &file(Section::Changes, "c.txt"));
        app.test_execute(Command::DiscardChanges);
        app.press(KeyCode::Esc, M::NONE);
        assert!(app.prompt.is_none());
        assert!(settle_stage(&mut app).await);
        assert_eq!(read(&root, "c.txt"), "c3\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn discard_an_open_buffer_writes_the_disk_and_keeps_the_text_in_history() {
        let (_d, root, state) = dirs();
        scm_repo(&root);
        let mut app = open_file_app(&root, &state, "a.txt");
        assert!(settle_git(&mut app, |s| s.entry(Path::new("a.txt")).is_some()).await);
        // The editor has the keys: the active file.
        app.test_execute(Command::DiscardChanges);
        match &app.prompt {
            Some(Prompt::ConfirmDiscard { open, closed, .. }) => assert!(*open && !*closed),
            _ => panic!("the discard prompt"),
        }
        let text = screen(&mut app);
        assert!(text.contains("Discard changes in proj/a.txt?"), "{text}");
        assert!(!text.contains("left unsaved"), "{text}");
        confirm(&mut app);
        assert!(settle_stage(&mut app).await);
        assert!(
            app.settle(|a| a.file_history.running() == 0 && a.active_buffer().unwrap().rope == "a\n")
                .await
        );
        assert_eq!(read(&root, "a.txt"), "a\n", "written on disk at once");
        assert!(!app.active_buffer().unwrap().is_dirty());
        // The text before is in the file history.
        let entries = history::entries(&root, Path::new("a.txt")).unwrap();
        let kept = history::read(&root, Path::new("a.txt"), &entries.last().unwrap().id).unwrap();
        assert_eq!(kept, b"a2\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn discard_a_deleted_file_brings_it_back() {
        let (_d, root, state) = dirs();
        let mut app = setup(&root, &state).await;
        select(&mut app, &file(Section::Changes, "d.txt"));
        app.test_execute(Command::DiscardChanges);
        confirm(&mut app);
        assert!(settle_stage(&mut app).await);
        assert_eq!(read(&root, "d.txt"), "d\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn discard_an_untracked_file_moves_it_to_the_trash() {
        // (Under `cfg(test)` `explorer::ops::delete` removes the file rather than using the real
        // Trash.) The file is open: its tab is marked deleted, the buffer kept.
        let (_d, root, state) = dirs();
        scm_repo(&root);
        let mut app = open_file_app(&root, &state, "sub/e.txt");
        assert!(settle_git(&mut app, |s| s.entry(Path::new("sub/e.txt")).is_some()).await);
        focus_scm(&mut app);
        select(&mut app, &file(Section::Changes, "sub/e.txt"));
        app.test_execute(Command::DiscardChanges);
        match &app.prompt {
            Some(Prompt::ConfirmDiscard { trash, .. }) => assert_eq!(*trash, 1),
            _ => panic!("the discard prompt"),
        }
        let text = screen(&mut app);
        assert!(text.contains("Untracked files are moved to the Trash."), "{text}");
        assert!(!app.active_buffer().unwrap().deleted);
        confirm(&mut app);
        assert!(settle_stage(&mut app).await);
        assert!(!root.join("sub/e.txt").exists(), "{}", message(&app));
        assert!(root.join("sub").is_dir(), "only the file goes, not its folder");
        let buf = app.active_buffer().unwrap();
        assert!(buf.deleted, "its tab is marked deleted");
        assert_eq!(buf.rope.to_string(), "e\n");
        assert!(app.git.status.as_ref().unwrap().entry(Path::new("sub/e.txt")).is_none());
    }

    /// A buffer with unsaved changes is refused, even one typed back to the index's text.
    #[tokio::test(flavor = "multi_thread")]
    async fn discard_is_refused_for_a_buffer_with_unsaved_changes() {
        let (_d, root, state) = dirs();
        scm_repo(&root);
        let mut app = open_file_app(&root, &state, "a.txt");
        assert!(settle_git(&mut app, |s| s.entry(Path::new("a.txt")).is_some()).await);
        app.type_text("x");
        app.test_execute(Command::DiscardChanges);
        assert!(app.prompt.is_none());
        assert!(message(&app).contains("unsaved changes"), "{}", message(&app));
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "xa2\n");
        assert_eq!(read(&root, "a.txt"), "a2\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn discard_leaves_a_staged_only_change_alone() {
        let (_d, root, state) = dirs();
        let mut app = setup(&root, &state).await;
        select(&mut app, &file(Section::Staged, "b.txt"));
        app.test_execute(Command::DiscardChanges);
        assert!(app.prompt.is_none());
        assert!(message(&app).contains("staged"), "{}", message(&app));
        assert_eq!(read(&root, "b.txt"), "b\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn discard_refuses_a_conflicted_file() {
        let (_d, root, state) = dirs();
        crate::conflicts_tests::merge_repo(&root, false);
        let mut app = open_file_app(&root, &state, "b.txt");
        assert!(settle_git(&mut app, |s| s.entry(Path::new("a.txt")).is_some()).await);
        let before = read(&root, "a.txt");
        focus_scm(&mut app);
        select(&mut app, &file(Section::MergeChanges, "a.txt"));
        app.test_execute(Command::DiscardChanges);
        assert!(app.prompt.is_none());
        assert!(message(&app).contains("merge conflicts"), "{}", message(&app));
        assert_eq!(read(&root, "a.txt"), before);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn discard_is_refused_while_the_file_is_being_saved() {
        let (_d, root, state) = dirs();
        scm_repo(&root);
        let mut app = open_file_app(&root, &state, "a.txt");
        assert!(settle_git(&mut app, |s| s.entry(Path::new("a.txt")).is_some()).await);
        app.type_text("x");
        app.test_execute(Command::Save);
        assert!(app.active_buffer().unwrap().save_in_flight());
        app.test_execute(Command::DiscardChanges);
        assert!(app.prompt.is_none());
        assert!(message(&app).contains("being saved"), "{}", message(&app));
    }

    /// The state `discard_all_from_the_header_restores_every_change` dumps when it fails.
    fn discard_all_flake_dump(app: &App, root: &Path, since: std::time::Instant) -> String {
        let (id, buf) = app.buffers.iter().next().unwrap();
        let disk: Vec<(&str, String)> = ["a.txt", "b.txt", "c.txt", "d.txt", "sub/e.txt"]
            .into_iter()
            .map(|n| (n, read(root, n)))
            .collect();
        format!(
            "FLAKE discard_all_from_the_header_restores_every_change: {:?} since confirm; buffer {:?}: \
             text {:?}, revision {}, has_edits {}, deleted {}, disk_conflict {}, save_in_flight {}; \
             disk check busy {}, checks done {}, reloads {}; diffs.staging {}, quick_diff.staging {}, \
             history running {}, git running {}; message {:?}, prompt open {}; on disk {disk:?}; \
             git status {:?}",
            since.elapsed(),
            buf.path,
            buf.rope.to_string(),
            buf.revision(),
            buf.has_edits(),
            buf.deleted,
            buf.disk_conflict.is_some(),
            buf.save_in_flight(),
            app.disk.busy(id),
            app.disk.checked,
            app.disk.reloads,
            app.diffs.staging,
            app.quick_diff.staging,
            app.file_history.running(),
            app.git.running(),
            message(app),
            app.prompt.is_some(),
            app.git.status
        )
    }

    // Every assertion after the confirm dumps the state below.
    #[tokio::test(flavor = "multi_thread")]
    async fn discard_all_from_the_header_restores_every_change() {
        let (_d, root, state) = dirs();
        let mut app = setup(&root, &state).await;
        select(&mut app, &RowKey::Header(Section::Changes));
        app.test_execute(Command::DiscardChanges);
        match &app.prompt {
            Some(Prompt::ConfirmDiscard { files, .. }) => assert_eq!(files.len(), 4),
            _ => panic!("the discard prompt"),
        }
        confirm(&mut app);
        let since = std::time::Instant::now();
        let dump = |app: &App| discard_all_flake_dump(app, &root, since);
        let settled = settle_stage(&mut app).await;
        assert!(settled, "settle_stage timed out\n{}", dump(&app));
        assert_eq!(read(&root, "c.txt"), "c2\n", "{}", dump(&app));
        assert_eq!(read(&root, "d.txt"), "d\n", "{}", dump(&app));
        // `settle_stage` doesn't wait for the open buffer's reload (`discard_done` →
        // `check_disk`, off-thread): a loaded run still had "a2\n" with the disk check busy.
        let buffer_text = |app: &App| app.buffers.iter().next().unwrap().1.rope.to_string();
        let reloaded = app.settle(|a| buffer_text(a) == "a\n").await;
        assert!(reloaded, "{:?}\n{}", buffer_text(&app), dump(&app));
        assert!(!root.join("sub/e.txt").exists(), "{}", dump(&app));
        assert_eq!(
            read(&root, "b.txt"),
            "b\n",
            "the staged-only file is not touched\n{}",
            dump(&app)
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn discard_all_command_asks_for_every_change() {
        let (_d, root, state) = dirs();
        let mut app = setup(&root, &state).await;
        app.test_execute(Command::DiscardAll);
        assert!(matches!(&app.prompt, Some(Prompt::ConfirmDiscard { files, .. }) if files.len() == 4));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn discard_button_on_a_row_and_on_the_header() {
        let (_d, root, state) = dirs();
        let mut app = setup(&root, &state).await;
        let mut term = Terminal::new(TestBackend::new(100, 24)).unwrap();
        let mut click_discard = |app: &mut App, key: &RowKey| {
            let (x, y) = scm_row(app, key);
            app.mouse(MouseEventKind::Moved, x, y);
            term.draw(|f| crate::ui::render(f, app)).unwrap();
            let hit = app.hits.scm.clone().unwrap();
            let (r, _) = hit.discards.iter().find(|(_, k)| k == key).expect("a discard button");
            assert_eq!(term.backend().buffer()[(r.x, r.y)].symbol(), "↶");
            app.mouse(MouseEventKind::Down(MouseButton::Left), r.x, r.y);
            app.mouse(MouseEventKind::Up(MouseButton::Left), r.x, r.y);
        };
        let key = file(Section::Changes, "c.txt");
        click_discard(&mut app, &key);
        assert_eq!(selected_key(&app), Some(key));
        match &app.prompt {
            Some(Prompt::ConfirmDiscard { files, .. }) => assert_eq!(files.len(), 1),
            _ => panic!("the discard prompt"),
        }
        app.press(KeyCode::Esc, M::NONE);
        click_discard(&mut app, &RowKey::Header(Section::Changes));
        assert!(matches!(&app.prompt, Some(Prompt::ConfirmDiscard { files, .. }) if files.len() == 4));
        // Staged rows have no such button.
        app.press(KeyCode::Esc, M::NONE);
        let (x, y) = scm_row(&mut app, &file(Section::Staged, "b.txt"));
        app.mouse(MouseEventKind::Moved, x, y);
        term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
        let hit = app.hits.scm.clone().unwrap();
        assert!(hit.discards.iter().all(|(_, k)| *k != file(Section::Staged, "b.txt")));
    }
}

/// Drag terminals back into the terminal area: a shell in an editor group dropped on the area's
/// bar (at a gap), screen centre or edge docks there with its run; a text tab is still refused;
/// while the area is hidden a shaded strip at its place takes a shell and shows the area.
mod drag_to_terminal_area {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::{App, Focus};
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::drag_tabs_tests::{centre, edge_point, half, shaded_cells};
    use crate::group::Tab;
    use crate::layout::{DropSide, GroupId};
    use crate::shell_tests::{dirs, draw, shell_app};
    use crate::tasks::RunId;

    /// a.txt open, `n` area shells, one shell alone in a second editor group (so its source closes
    /// on a drop); drawn at 100x40. Returns the app, that group and the shell's run id.
    fn setup(root: &std::path::Path, state: &std::path::Path, n: usize) -> (App, GroupId, RunId) {
        let mut app = shell_app(root, state);
        app.tasks.shell = jterm::testing::fake_shell();
        app.test_open(Buffer::new_file(&root.join("a.txt")));
        app.ui.terminal_height = 20;
        for _ in 0..n {
            app.test_execute(Command::NewShell);
        }
        app.new_shell_in_editor();
        app.test_execute(Command::SplitRight);
        let ids = app.groups.ids();
        let tab = app.groups.take_tab(ids[0], 1).unwrap();
        assert!(matches!(tab, Tab::Shell(_)));
        app.groups.put_tab(ids[1], tab, None);
        let run = app.groups.get(ids[1]).unwrap().active_shell().unwrap().run.id;
        draw(&mut app, 100, 40);
        (app, ids[1], run)
    }

    fn tab_point(app: &App, g: GroupId) -> (u16, u16) {
        let hit = app.hits.group(g).unwrap();
        (hit.tabs[0].x0 + 1, hit.tab_bar.y)
    }
    fn press_tab(app: &mut App, g: GroupId) {
        let p = tab_point(app, g);
        app.mouse(MouseEventKind::Down(MouseButton::Left), p.0, p.1);
    }
    fn drag_to(app: &mut App, p: (u16, u16)) {
        app.mouse(MouseEventKind::Drag(MouseButton::Left), p.0, p.1);
    }
    fn release(app: &mut App, p: (u16, u16)) {
        app.mouse(MouseEventKind::Up(MouseButton::Left), p.0, p.1);
    }
    fn redraw(app: &mut App) -> Terminal<TestBackend> {
        draw(app, 100, 40)
    }

    /// The screen text of the shell running `run`, wherever it is.
    fn run_text(app: &App, run: RunId) -> String {
        app.groups
            .shell_tabs()
            .chain(app.terminals.shell_tabs())
            .find(|s| s.run.id == run)
            .map(|s| s.run.screen().screen().contents())
            .unwrap_or_default()
    }

    /// `line` typed into the focused shell, then Enter.
    fn type_line(app: &mut App, line: &str) {
        app.type_text(line);
        app.press(KeyCode::Enter, KeyModifiers::NONE);
    }

    /// Before the move: the editor group's shell (focused after `setup`) prints 42.
    async fn print_42(app: &mut App, run: RunId) {
        assert!(app.group().active_shell().is_some_and(|s| s.run.id == run));
        type_line(app, "echo $((6*7))");
        assert!(
            app.settle(|a| run_text(a, run).contains("42")).await,
            "{}",
            run_text(app, run)
        );
    }

    /// After the move: the docked shell kept its screen and still runs, taking the keys.
    async fn still_runs(app: &mut App, run: RunId) {
        assert!(
            run_text(app, run).contains("42"),
            "the output came along: {}",
            run_text(app, run)
        );
        type_line(app, "echo $((7*8))");
        assert!(
            app.settle(|a| run_text(a, run).contains("56")).await,
            "{}",
            run_text(app, run)
        );
    }

    /// The shell with `run` lives in the area, only there, its source group is gone and the area
    /// is shown and focused.
    fn docked(app: &App, run: RunId) {
        assert!(app.terminals.shell_tabs().any(|s| s.run.id == run), "same run");
        assert_eq!(app.groups.shell_tabs().count(), 0, "moved, not copied");
        assert_eq!(app.groups.len(), 1, "the source group closed");
        assert_eq!(app.ui.focus, Focus::Terminal);
        assert!(app.ui.terminal_visible);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn drag_to_terminal_area_bar_gap() {
        let (_d, root, state) = dirs();
        let (mut app, src, run) = setup(&root, &state, 1);
        let tg = app.terminals.active;
        let hit = app.hits.group(tg).unwrap();
        let (tab_x, y) = (hit.tabs[0].x0, hit.tab_bar.y);
        let end = (hit.tab_bar.x + hit.tab_bar.width - 2, y);
        press_tab(&mut app, src);
        drag_to(&mut app, (tab_x, y));
        assert_eq!(app.tab_drop_in(tg), Some(0), "marker at the first gap");
        drag_to(&mut app, end);
        assert_eq!(app.tab_drop_in(tg), Some(1), "marker at the end");
        release(&mut app, end);
        redraw(&mut app);
        docked(&app, run);
        let tabs = &app.terminals.get(tg).unwrap().tabs;
        assert_eq!(tabs.len(), 2);
        assert!(matches!(&tabs[1], Tab::Shell(s) if s.run.id == run), "at the gap");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn drag_to_terminal_area_centre() {
        let (_d, root, state) = dirs();
        let (mut app, src, run) = setup(&root, &state, 1);
        print_42(&mut app, run).await;
        let tg = app.terminals.active;
        let screen = app.hits.group(tg).unwrap().editor;
        press_tab(&mut app, src);
        drag_to(&mut app, centre(screen));
        let term = redraw(&mut app);
        assert!(shaded_cells(&app, &term, screen) > 0, "the screen is shaded");
        release(&mut app, centre(screen));
        redraw(&mut app);
        docked(&app, run);
        assert_eq!(app.terminals.len(), 1, "no split");
        assert_eq!(app.terminals.get(tg).unwrap().active_shell().unwrap().run.id, run);
        still_runs(&mut app, run).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn drag_to_terminal_area_each_edge() {
        for side in [DropSide::Left, DropSide::Right, DropSide::Up, DropSide::Down] {
            let (_d, root, state) = dirs();
            let (mut app, src, run) = setup(&root, &state, 1);
            let tg = app.terminals.active;
            let screen = app.hits.group(tg).unwrap().editor;
            let p = edge_point(screen, side);
            press_tab(&mut app, src);
            drag_to(&mut app, p);
            let term = redraw(&mut app);
            assert!(
                shaded_cells(&app, &term, half(screen, side)) > 0,
                "{side:?} half shaded"
            );
            release(&mut app, p);
            redraw(&mut app);
            docked(&app, run);
            assert_eq!(app.terminals.len(), 2, "{side:?}: the area's group split");
            let new = app.terminals.active;
            assert_ne!(new, tg);
            assert_eq!(app.terminals.get(new).unwrap().active_shell().unwrap().run.id, run);
            assert_eq!(app.terminals.get(tg).unwrap().tabs.len(), 1);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn drag_to_terminal_area_refuses_other_tabs() {
        let (_d, root, state) = dirs();
        let (mut app, _src, _run) = setup(&root, &state, 1);
        let tg = app.terminals.active;
        let eg = app.groups.ids()[0];
        let screen = app.hits.group(tg).unwrap().editor;
        let bar = app.hits.group(tg).unwrap().tab_bar;
        press_tab(&mut app, eg);
        for p in [
            centre(screen),
            edge_point(screen, DropSide::Left),
            (bar.x + bar.width - 2, bar.y),
        ] {
            drag_to(&mut app, p);
            let term = redraw(&mut app);
            assert_eq!(shaded_cells(&app, &term, screen), 0, "no shade at {p:?}");
            assert_eq!(app.tab_drop_in(tg), None);
        }
        release(&mut app, centre(screen));
        assert_eq!(app.terminals.get(tg).unwrap().tabs.len(), 1);
        assert_eq!(app.groups.get(eg).unwrap().tabs.len(), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn drag_to_terminal_area_hidden_strip() {
        let (_d, root, state) = dirs();
        let (mut app, src, run) = setup(&root, &state, 0);
        print_42(&mut app, run).await;
        redraw(&mut app);
        assert!(!app.ui.terminal_visible);
        let strip = app.hits.terminal_strip.expect("a strip while hidden");
        let inside = (strip.x + strip.width / 2, strip.y + strip.height / 2);
        // A text tab: no strip shade, a release does nothing.
        let eg = app.groups.ids()[0];
        press_tab(&mut app, eg);
        drag_to(&mut app, inside);
        redraw(&mut app);
        assert_eq!(app.drawn_terminal_strip_shade(), None, "text tabs get no strip");
        release(&mut app, inside);
        assert!(!app.ui.terminal_visible);
        assert_eq!(app.terminals.shell_tabs().count(), 0);
        redraw(&mut app);
        // A shell: the strip shades, the release shows the area and docks.
        press_tab(&mut app, src);
        drag_to(&mut app, inside);
        let term = redraw(&mut app);
        assert_eq!(app.drawn_terminal_strip_shade(), Some(strip));
        assert!(shaded_cells(&app, &term, strip) > 0, "the strip is shaded");
        release(&mut app, inside);
        redraw(&mut app);
        docked(&app, run);
        assert_eq!(app.hits.terminal_strip, None, "the strip is gone with the area shown");
        still_runs(&mut app, run).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn drag_to_terminal_area_cancel_and_stale() {
        let (_d, root, state) = dirs();
        let (mut app, src, run) = setup(&root, &state, 1);
        let tg = app.terminals.active;
        let screen = app.hits.group(tg).unwrap().editor;
        // Esc cancels.
        press_tab(&mut app, src);
        drag_to(&mut app, centre(screen));
        app.press(KeyCode::Esc, KeyModifiers::NONE);
        release(&mut app, centre(screen));
        assert_eq!(app.groups.shell_tabs().count(), 1);
        // A release outside any target does nothing.
        press_tab(&mut app, src);
        drag_to(&mut app, centre(screen));
        drag_to(&mut app, (0, 0));
        release(&mut app, (0, 0));
        assert_eq!(app.groups.shell_tabs().count(), 1);
        // The dragged shell closed mid-drag and another shell took its place: the release
        // moves neither (the tab at the drag's index is no longer the one it started on).
        press_tab(&mut app, src);
        drag_to(&mut app, centre(screen));
        app.new_shell_in_editor();
        let other = app.groups.get(src).unwrap().tabs.len() - 1;
        let fresh = app.groups.take_tab(src, other).unwrap();
        assert!(matches!(fresh, Tab::Shell(_)));
        assert!(app.groups.put_tab(src, fresh, Some(0)));
        let closed = app.groups.take_tab(src, 1).unwrap();
        assert!(matches!(&closed, Tab::Shell(s) if s.run.id == run));
        release(&mut app, centre(screen));
        assert_eq!(app.terminals.shell_tabs().count(), 1, "nothing docked");
        assert_eq!(app.groups.shell_tabs().count(), 1, "the new shell stays in its group");
        assert_ne!(app.ui.focus, Focus::Terminal);
    }
}

/// word_drag_select: after a double-click, a drag in an editor extends word by word.
mod word_drag_select {
    use crossterm::event::{MouseButton, MouseEventKind as K};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::milestone_tests::test_app;

    fn setup(dir: &std::path::Path) -> (App, u16, u16) {
        let mut app = test_app(dir, Buffer::from_str("aaa bbb ccc ddd\nsecond line\nthird\n"));
        let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
        term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
        let g = app.hits.group(app.groups.active).unwrap().clone();
        (app, g.text.x, g.text.y)
    }

    fn sel(app: &mut App) -> (usize, usize) {
        let s = app.active_mut().unwrap().1.selections.primary();
        (s.anchor.0, s.head.0)
    }

    /// Presses `clicks` times at `from` (the last held), drags to `to` and releases.
    fn press_drag(app: &mut App, clicks: usize, from: (u16, u16), to: (u16, u16)) {
        for _ in 0..clicks - 1 {
            app.mouse(K::Down(MouseButton::Left), from.0, from.1);
            app.mouse(K::Up(MouseButton::Left), from.0, from.1);
        }
        app.mouse(K::Down(MouseButton::Left), from.0, from.1);
        app.mouse(K::Drag(MouseButton::Left), to.0, to.1);
        app.mouse(K::Up(MouseButton::Left), to.0, to.1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn word_drag_select_editor() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, x, y) = setup(dir.path());
        // Double-click "bbb" (4..7), drag right into the middle of "ddd" (12..15).
        press_drag(&mut app, 2, (x + 5, y), (x + 13, y));
        assert_eq!(sel(&mut app), (4, 15), "through the end of the word under the pointer");
        // Drag left into the middle of "aaa" (0..3).
        press_drag(&mut app, 2, (x + 9, y), (x + 1, y));
        assert_eq!(sel(&mut app), (11, 0), "from the start of the word, keeping the first");
        // Dragging inside the anchor word keeps it whole.
        press_drag(&mut app, 2, (x + 10, y), (x + 8, y));
        assert_eq!(sel(&mut app), (8, 11));
        // A single-click drag ends exactly at the pointer.
        press_drag(&mut app, 1, (x + 5, y), (x + 13, y));
        assert_eq!(sel(&mut app), (5, 13));
        // Across lines: double-click "ccc" (8..11), drag into "second" (16..22) on the next line.
        press_drag(&mut app, 2, (x + 9, y), (x + 3, y + 1));
        assert_eq!(sel(&mut app), (8, 22), "through the end of the word on the next line");
        // A triple-click drag selects whole lines.
        press_drag(&mut app, 3, (x + 2, y), (x + 3, y + 1));
        assert_eq!(
            sel(&mut app),
            (0, 19),
            "the anchor line stays whole, the head is the pointer (unchanged)"
        );
    }
}

/// Search ignored files: the explorer lists gitignored entries (drawn dimmer, a folder's subtree
/// too, `.git/` and `.jed/` still hidden), and the Search view's `Ig` toggle (button and palette
/// command) makes the workspace search walk what `.gitignore` leaves out.
mod search_ignored_files {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind as Mouse};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::search_view::DEBOUNCE;
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};
    use crate::workspace_search::reference;

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
    }

    fn project() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&state).unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        for (rel, text) in [
            (".gitignore", "target/\n*.log\n"),
            ("README.md", "a needle in the readme\n"),
            ("src/main.rs", "fn main() { needle(); }\n"),
            ("debug.log", "needle log\n"),
            ("target/out/built.rs", "needle built\n"),
            (".git/inner.txt", "needle git\n"),
            (".jed/state.txt", "needle jed\n"),
        ] {
            write(&root, rel, text);
        }
        (dir, root, state)
    }

    async fn open_app(root: &Path, state: &Path) -> App {
        open_app_with(root, state, false).await
    }

    async fn open_app_with(root: &Path, state: &Path, watch: bool) -> App {
        let ws = Workspace::load(root.to_path_buf());
        let trust = TrustStore::load(state.join("trust.toml"));
        let buffer = Buffer::open(&root.join("README.md")).unwrap();
        let initial = crate::app::InitialFile { buffer, goto: None };
        let mut app = App::new(ws, trust, Some(initial), true);
        if watch {
            app.enable_file_watching();
        }
        app.test_start();
        app.test_plain_whitespace();
        assert!(app.settle(|a| a.explorer.row_count() > 0).await);
        app
    }

    fn draw(app: &mut App) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    /// The screen row and foreground of the explorer row naming `name`.
    fn row_of(term: &Terminal<TestBackend>, name: &str) -> Option<(u16, ratatui::style::Color)> {
        let buf = term.backend().buffer();
        for y in 0..buf.area.height {
            let line: String = (0..32).map(|x| buf[(x, y)].symbol()).collect();
            if let Some(i) = line.find(&format!(" {name}")) {
                let x = line[..i + 1].chars().count() as u16;
                return Some((y, buf[(x, y)].fg));
            }
        }
        None
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_explorer_lists_ignored_entries_dimmer() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state).await;
        let dim = app.theme.get("explorer.ignored").fg.expect("the key has a colour");
        let term = draw(&mut app);
        let (_, normal) = row_of(&term, "README.md").expect("normal file listed");
        assert_ne!(normal, dim);
        assert_eq!(row_of(&term, "debug.log").expect("ignored file listed").1, dim);
        let (target_y, fg) = row_of(&term, "target").expect("ignored folder listed");
        assert_eq!(fg, dim);
        assert!(
            app.explorer
                .rows()
                .iter()
                .all(|r| r.entry.name != ".git" && r.entry.name != ".jed")
        );
        // Expanding the ignored folder lists its subtree, all ignored.
        app.mouse(Mouse::Down(MouseButton::Left), 12, target_y);
        app.mouse(Mouse::Up(MouseButton::Left), 12, target_y);
        assert!(
            app.settle(|a| a.explorer.rows().iter().any(|r| r.entry.name == "out"))
                .await
        );
        let term = draw(&mut app);
        assert_eq!(row_of(&term, "out").expect("child listed").1, dim);
    }

    fn ignored(app: &App, path: &Path) -> Option<bool> {
        app.explorer.find(path).map(|e| e.ignored)
    }

    /// The ignored state follows ignore file edits with the live refresh: a pattern matching a
    /// file inside an expanded folder, then the folder itself (its loaded subtree too), then
    /// back; the folder stays expanded throughout.
    #[tokio::test(flavor = "multi_thread")]
    async fn ignored_state_follows_ignore_file_edits() {
        let (_dir, root, state) = project();
        write(&root, "src/deep/f.rs", "x\n");
        let mut app = open_app_with(&root, &state, true).await;
        let (src, main, deep_f) = (root.join("src"), root.join("src/main.rs"), root.join("src/deep/f.rs"));
        let deep = root.join("src/deep");
        let term = draw(&mut app);
        let (y, _) = row_of(&term, "src").expect("src listed");
        app.mouse(Mouse::Down(MouseButton::Left), 12, y);
        app.mouse(Mouse::Up(MouseButton::Left), 12, y);
        assert!(app.settle(|a| a.explorer.is_loaded(&src)).await);
        let term = draw(&mut app);
        let (y, _) = row_of(&term, "deep").expect("deep listed");
        app.mouse(Mouse::Down(MouseButton::Left), 12, y);
        app.mouse(Mouse::Up(MouseButton::Left), 12, y);
        assert!(app.settle(|a| a.explorer.is_loaded(&deep)).await);
        assert_eq!(ignored(&app, &main), Some(false));

        // A root pattern matching inside the expanded folder.
        write(&root, ".gitignore", "target/\n*.log\nmain.rs\n");
        assert!(app.settle(|a| ignored(a, &main) == Some(true)).await);
        assert_eq!(ignored(&app, &src), Some(false));

        // The folder itself: its whole loaded subtree.
        write(&root, ".gitignore", "target/\n*.log\nsrc/\n");
        assert!(
            app.settle(|a| ignored(a, &src) == Some(true) && ignored(a, &deep_f) == Some(true))
                .await
        );
        assert!(app.explorer.find(&src).unwrap().expanded && app.explorer.find(&deep).unwrap().expanded);

        // And back: nothing ignored there any more.
        write(&root, ".gitignore", "target/\n*.log\n");
        assert!(
            app.settle(|a| [&src, &main, &deep, &deep_f]
                .iter()
                .all(|p| ignored(a, p) == Some(false)))
                .await
        );
        assert!(app.explorer.find(&deep).unwrap().expanded);
    }

    /// Git status colouring wins over the ignored grey: a tracked, modified file under an
    /// ignored folder is drawn in the modified colour.
    #[tokio::test(flavor = "multi_thread")]
    async fn git_decoration_wins_over_ignored() {
        let (_dir, root, state) = project();
        fs::remove_dir_all(root.join(".git")).unwrap();
        let repo = git2::Repository::init(&root).unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("README.md")).unwrap();
        // Force-tracked though ignored (`git add -f`).
        index.add_path(Path::new("debug.log")).unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = git2::Signature::now("t", "t@t").unwrap();
        repo.commit(Some("HEAD"), &sig, &sig, "init", &tree, &[]).unwrap();
        fs::write(root.join("debug.log"), "needle log changed\n").unwrap();

        let mut app = open_app(&root, &state).await;
        let log = root.join("debug.log");
        assert!(
            app.settle(|a| a.git.status.as_ref().is_some_and(|s| s.decoration(&log).is_some()))
                .await
        );
        assert_eq!(ignored(&app, &log), Some(true));
        let modified = app.theme.get("gitDecoration.modifiedResourceForeground").fg.unwrap();
        let dim = app.theme.get("explorer.ignored").fg.unwrap();
        let term = draw(&mut app);
        assert_eq!(row_of(&term, "debug.log").unwrap().1, modified);
        assert_eq!(row_of(&term, "target").unwrap().1, dim, "untracked ignored stays grey");
    }

    /// Waits for a search newer than `old` to finish; its hits.
    async fn next_search(app: &mut App, old: u64) -> Vec<String> {
        app.search_tick(Instant::now() + DEBOUNCE);
        assert!(
            app.settle(|a| a.search.as_ref().is_some_and(|r| r.done && r.generation > old))
                .await
        );
        reference::hits(app.search.as_ref().unwrap())
    }

    fn paths(hits: &[String]) -> Vec<&str> {
        let mut p: Vec<&str> = hits.iter().map(|h| h.split(':').next().unwrap()).collect();
        p.sort();
        p.dedup();
        p
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn search_walks_ignored_files_only_when_asked() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state).await;
        app.test_execute(Command::FindInFiles);
        app.type_text("needle");
        let hits = next_search(&mut app, 0).await;
        assert_eq!(paths(&hits), vec!["README.md", "src/main.rs"]);
        assert!(!app.search_view.include_ignored);

        // The toggle button.
        let term = draw(&mut app);
        let r = app.hits.search.as_ref().unwrap().toggles[3];
        drop(term);
        let old = app.search.as_ref().unwrap().generation;
        app.mouse(Mouse::Down(MouseButton::Left), r.x, r.y);
        app.mouse(Mouse::Up(MouseButton::Left), r.x, r.y);
        assert!(app.search_view.include_ignored);
        let hits = next_search(&mut app, old).await;
        assert_eq!(
            paths(&hits),
            vec!["README.md", "debug.log", "src/main.rs", "target/out/built.rs"],
            ".git/ and .jed/ stay skipped"
        );

        // The palette command turns it off again.
        let old = app.search.as_ref().unwrap().generation;
        app.test_execute(Command::ShowCommands);
        app.type_text("Search: Toggle Include Ignored Files");
        app.press(K::Enter, M::NONE);
        assert!(!app.search_view.include_ignored);
        let hits = next_search(&mut app, old).await;
        assert_eq!(paths(&hits), vec!["README.md", "src/main.rs"]);
    }
}

mod explorer_path_commands {
    use std::fs;
    use std::path::Path;

    use crossterm::event::{KeyCode as K, KeyModifiers as M};

    use crate::app::{App, Focus, InitialFile, Level};
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::layout::SidePanel;
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    fn palette_command(app: &mut App, title: &str) {
        app.test_execute(Command::ShowCommands);
        app.type_text(title);
        let p = app.palette.as_ref().unwrap();
        assert_eq!(p.rows[p.selected].label, title);
        app.press(K::Enter, M::NONE);
        assert!(app.palette.is_none());
    }

    fn open_app(root: &Path, file: &Path) -> App {
        let initial = InitialFile {
            buffer: Buffer::open(file).unwrap(),
            goto: None,
        };
        let trust = TrustStore::load(root.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.to_path_buf()), trust, Some(initial), true);
        app.test_start();
        app
    }

    fn project() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = workspace::normalize(dir.path()).join("proj");
        fs::create_dir_all(root.join("src/deep")).unwrap();
        let file = root.join("src/deep/a.rs");
        fs::write(&file, "fn main() {}\n").unwrap();
        (dir, root, file)
    }

    /// Waits for the start's own reveal of the active file, then collapses the tree so the
    /// file's row is hidden and the selection is elsewhere: a later Reveal Active File has
    /// work to do.
    async fn collapsed(app: &mut App, root: &Path, file: &Path) {
        assert!(app.settle(|a| a.explorer.selected.as_deref() == Some(file)).await);
        app.explorer.collapse_all();
        assert_eq!(app.explorer.selected, Some(root.join("src")));
        assert!(app.explorer.rows().iter().all(|r| r.entry.path != file));
    }

    fn message(app: &App) -> (String, Option<Level>) {
        let m = app.message.as_ref();
        (m.map(|m| m.text.clone()).unwrap_or_default(), m.map(|m| m.level))
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reveal_active_selects_the_row_and_copy_commands_use_it() {
        let (_d, root, file) = project();
        let mut app = open_app(&root, &file);
        collapsed(&mut app, &root, &file).await;
        app.ui.focus = Focus::Editor;
        app.ui.side_panel = SidePanel::Search;

        palette_command(&mut app, "Explorer: Reveal Active File");
        assert!(
            app.settle(|a| a.explorer.selected.as_deref() == Some(file.as_path()))
                .await
        );
        assert_eq!(app.ui.focus, Focus::SidePanel);
        assert_eq!(app.ui.side_panel, SidePanel::Explorer);
        assert!(app.explorer.find(&root.join("src/deep")).unwrap().expanded);
        assert!(app.explorer.rows().iter().any(|r| r.entry.path == file));

        palette_command(&mut app, "Explorer: Copy Path");
        let abs = file.display().to_string();
        assert_eq!(app.clipboard.read().unwrap(), abs);
        assert_eq!(message(&app), (format!("Copied path: {abs}"), Some(Level::Info)));
        palette_command(&mut app, "Explorer: Copy Relative Path");
        assert_eq!(app.clipboard.read().unwrap(), "src/deep/a.rs");
        assert_eq!(message(&app).0, "Copied path: src/deep/a.rs");

        // A folder row works too.
        app.explorer.selected = Some(root.join("src/deep"));
        palette_command(&mut app, "Explorer: Copy Relative Path");
        assert_eq!(app.clipboard.read().unwrap(), "src/deep");
        palette_command(&mut app, "Explorer: Copy Path");
        assert_eq!(
            app.clipboard.read().unwrap(),
            root.join("src/deep").display().to_string()
        );

        // Nothing selected: the clipboard and the message are left alone.
        app.explorer.selected = None;
        app.message = None;
        palette_command(&mut app, "Explorer: Copy Relative Path");
        assert_eq!(
            app.clipboard.read().unwrap(),
            root.join("src/deep").display().to_string()
        );
        assert!(app.message.is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reveal_active_works_for_a_diff_tab() {
        let (_d, root, file) = project();
        let mut app = open_app(&root, &file);
        collapsed(&mut app, &root, &file).await;
        app.open_diff(file.clone(), crate::diff_view::Pair::SAVED);
        assert!(app.group().active_diff().is_some());
        assert_eq!(app.explorer.selected, Some(root.join("src")));
        palette_command(&mut app, "Explorer: Reveal Active File");
        assert!(
            app.settle(|a| a.explorer.selected.as_deref() == Some(file.as_path()))
                .await
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reveal_active_without_a_file_does_nothing() {
        let (_d, root, _file) = project();
        let trust = TrustStore::load(root.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.to_path_buf()), trust, None, true);
        app.test_start();
        assert!(app.settle(|a| !a.explorer.rows().is_empty()).await);
        app.ui.focus = Focus::Editor;
        app.explorer.selected = None;
        palette_command(&mut app, "Explorer: Reveal Active File");
        assert_eq!(app.ui.focus, Focus::Editor);
        assert_eq!(app.explorer.selected, None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn collapse_folders_closes_everything_and_selects_the_top_level_row() {
        let (_d, root, file) = project();
        fs::write(root.join("top.txt"), "").unwrap();
        let mut app = open_app(&root, &file);
        assert!(
            app.settle(|a| a.explorer.selected.as_deref() == Some(file.as_path())
                && a.explorer.rows().iter().any(|r| r.entry.name == "top.txt"))
                .await
        );
        assert!(app.explorer.rows().iter().any(|r| r.depth == 2));

        palette_command(&mut app, "Explorer: Collapse Folders");
        assert_eq!(app.explorer.selected, Some(root.join("src")));
        let rows: Vec<_> = app.explorer.rows().iter().map(|r| r.entry.name.clone()).collect();
        assert_eq!(rows, ["src", "top.txt"]);
        assert!(!app.explorer.find(&root.join("src/deep")).unwrap().expanded);

        // A top-level file's row keeps the selection.
        app.explorer.selected = Some(root.join("top.txt"));
        palette_command(&mut app, "Explorer: Collapse Folders");
        assert_eq!(app.explorer.selected, Some(root.join("top.txt")));
    }

    /// Opens the real desktop file manager, so it does nothing unless `JED_TEST_REVEAL` is set
    /// (`reveal_in_finder` skips the launch under `cfg!(test)` otherwise). Run it with
    /// `JED_TEST_REVEAL=1 cargo test reveal_opens_the_file_manager -- --nocapture`:
    /// a window should show `src/deep` with `a.rs`, and no warning may be reported.
    #[tokio::test(flavor = "multi_thread")]
    async fn reveal_opens_the_file_manager() {
        if std::env::var_os("JED_TEST_REVEAL").is_none() {
            eprintln!("skipped: set JED_TEST_REVEAL=1 to open the real file manager");
            return;
        }
        let (_d, root, file) = project();
        let mut app = open_app(&root, &file);
        assert!(
            app.settle(|a| a.explorer.selected.as_deref() == Some(file.as_path()))
                .await
        );

        palette_command(&mut app, "File: Reveal in Finder");
        palette_command(&mut app, "Explorer: Reveal in Finder");
        // A failed launch comes back as a warning; wait for one (settle gives up after 5 s).
        let failed = app
            .settle(|a| a.message.as_ref().is_some_and(|m| m.level == Level::Warning))
            .await;
        assert!(!failed, "launch failed: {:?}", message(&app));
    }
}

/// file_info-a: the tab tooltip. The pointer resting on a tab for `tab_tip::DELAY` draws a line
/// under it with the file's path (relative to the workspace and `/`-separated, the full path
/// outside it; nothing for an untitled buffer or a shell; a diff or hex tab shows its file's),
/// gone on a move off the tab, a click, a key or the wheel, kept inside the screen; the same text
/// as Copy Relative Path.
mod file_info {
    use std::fs;
    use std::time::Instant;

    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::tab_tip::DELAY;
    use crate::app::{App, InitialFile};
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::diff_view::Pair;
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    fn palette_command(app: &mut App, title: &str) {
        app.test_execute(Command::ShowCommands);
        app.type_text(title);
        app.press(K::Enter, M::NONE);
        assert!(app.palette.is_none());
    }

    /// A workspace with `src/a.rs`, opened in the app, and a file outside it.
    fn setup() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf, App) {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let root = base.join("proj");
        fs::create_dir_all(root.join("src")).unwrap();
        let file = root.join("src/a.rs");
        fs::write(&file, "fn main() {}\n").unwrap();
        let outside = base.join("outside.txt");
        fs::write(&outside, "x\n").unwrap();
        let initial = InitialFile {
            buffer: Buffer::open(&file).unwrap(),
            goto: None,
        };
        let trust = TrustStore::load(base.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.clone()), trust, Some(initial), true);
        app.test_start();
        app.test_plain_whitespace();
        (dir, root, outside, app)
    }

    fn draw(app: &mut App, width: u16) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(width, 30)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    fn row(term: &Terminal<TestBackend>, y: u16) -> String {
        let buf = term.backend().buffer();
        (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
    }

    /// A cell on tab `i` and the bar's row.
    fn tab_pos(app: &mut App, width: u16, i: usize) -> (u16, u16) {
        draw(app, width);
        let g = app.hits.group(app.groups.active).unwrap();
        (g.tabs.iter().find(|t| t.index == i).unwrap().x0 + 1, g.tab_bar.y)
    }

    /// Rests the pointer on tab `i` and fires the timer; the screen after a draw.
    fn rest_on(app: &mut App, width: u16, i: usize) -> Terminal<TestBackend> {
        let (x, y) = tab_pos(app, width, i);
        app.mouse(MouseEventKind::Moved, x, y);
        app.test_tab_tip_tick(Instant::now() + DELAY);
        draw(app, width)
    }

    /// The screen row under the tab bar.
    fn tip_row(term: &Terminal<TestBackend>, app: &App) -> String {
        row(term, app.hits.group(app.groups.active).unwrap().tab_bar.y + 1)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn rested_tab_shows_the_workspace_relative_path_under_it() {
        let (_d, _root, _o, mut app) = setup();
        // Before the delay: nothing.
        let (x, y) = tab_pos(&mut app, 100, 0);
        app.mouse(MouseEventKind::Moved, x, y);
        app.test_tab_tip_tick(Instant::now());
        let term = draw(&mut app, 100);
        assert!(!tip_row(&term, &app).contains("src/a.rs"));
        assert!(app.tab_tip.deadline().is_some());
        // After it: the path on the row under the tab.
        app.test_tab_tip_tick(Instant::now() + DELAY);
        let term = draw(&mut app, 100);
        assert!(tip_row(&term, &app).contains(" src/a.rs "), "{}", tip_row(&term, &app));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn tooltip_text_is_what_copy_relative_path_copies() {
        let (_d, _root, _o, mut app) = setup();
        let term = rest_on(&mut app, 100, 0);
        assert!(tip_row(&term, &app).contains("src/a.rs"));
        palette_command(&mut app, "File: Copy Relative Path of Active File");
        assert_eq!(app.message.as_ref().unwrap().text, "Copied path: src/a.rs");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn file_outside_the_workspace_shows_its_full_path() {
        let (_d, _root, outside, mut app) = setup();
        app.test_open_file(outside.clone());
        assert!(app.settle(|a| a.group().tabs.len() == 2).await);
        let term = rest_on(&mut app, 200, 1);
        assert!(tip_row(&term, &app).contains(&outside.display().to_string()));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn untitled_buffer_shows_no_tooltip() {
        let (_d, _root, _o, mut app) = setup();
        palette_command(&mut app, "File: New Untitled File");
        assert_eq!(app.group().tabs.len(), 2);
        let _ = rest_on(&mut app, 100, 1);
        assert!(app.tab_tip.shown.is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn shell_tab_shows_no_tooltip() {
        let (_d, _root, _o, mut app) = setup();
        app.new_shell_in_editor();
        assert_eq!(app.group().tabs.len(), 2);
        let _ = rest_on(&mut app, 100, 1);
        assert!(app.tab_tip.shown.is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn diff_and_hex_tabs_show_their_files_path() {
        let (_d, root, _o, mut app) = setup();
        app.open_diff(root.join("src/a.rs"), Pair::SAVED);
        assert!(app.group().active_diff().is_some());
        let i = app.group().active;
        let term = rest_on(&mut app, 100, i);
        assert!(tip_row(&term, &app).contains("src/a.rs"));

        app.mouse(MouseEventKind::Moved, 90, 20);
        app.groups.active_group_mut().active = 0;
        palette_command(&mut app, "View: Reopen as Hex");
        assert!(app.settle(|a| a.group().active_hex().is_some()).await);
        let i = app.group().active;
        let term = rest_on(&mut app, 100, i);
        assert!(tip_row(&term, &app).contains("src/a.rs"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn tooltip_goes_on_a_move_off_the_tab_a_click_a_key_or_the_wheel() {
        let (_d, _root, _o, mut app) = setup();
        let shown = |app: &mut App| {
            let _ = rest_on(app, 100, 0);
            assert!(app.tab_tip.shown.is_some());
        };
        shown(&mut app);
        app.mouse(MouseEventKind::Moved, 60, 15);
        assert!(app.tab_tip.shown.is_none());

        shown(&mut app);
        let (x, y) = tab_pos(&mut app, 100, 0);
        app.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
        assert!(app.tab_tip.shown.is_none());
        app.mouse(MouseEventKind::Up(MouseButton::Left), x, y);

        shown(&mut app);
        app.press(K::Char('a'), M::NONE);
        assert!(app.tab_tip.shown.is_none());

        shown(&mut app);
        app.mouse(MouseEventKind::ScrollDown, x, y);
        assert!(app.tab_tip.shown.is_none());
        assert!(app.tab_tip.deadline().is_none());

        // A move off before the delay cancels the timer.
        app.mouse(MouseEventKind::Moved, x, y);
        assert!(app.tab_tip.deadline().is_some());
        app.mouse(MouseEventKind::Moved, 60, 15);
        assert!(app.tab_tip.deadline().is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn tooltip_stays_on_screen_near_the_right_edge() {
        let (_d, root, _o, mut app) = setup();
        let long = root.join("src/a_rather_long_file_name.rs");
        fs::write(&long, "x").unwrap();
        app.test_open_file(long.clone());
        assert!(app.settle(|a| a.group().tabs.len() == 2).await);
        // A narrow screen: the second tab starts far right, the tip is moved left to fit.
        let width = 44;
        let text = "src/a_rather_long_file_name.rs";
        let (x, _) = tab_pos(&mut app, width, 1);
        assert!(
            x - 1 + text.len() as u16 + 2 > width,
            "the tab must start too far right to fit"
        );
        let term = rest_on(&mut app, width, 1);
        let line = tip_row(&term, &app);
        // Moved left so its right edge is the screen's: the whole path, then the padding.
        assert!(line.ends_with(&format!(" {text} ")), "{line:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_event_loops_timer_shows_the_tooltip_after_the_delay_not_before() {
        let (_d, _root, _o, mut app) = setup();
        let (x, y) = tab_pos(&mut app, 100, 0);
        let start = Instant::now();
        app.mouse(MouseEventKind::Moved, x, y);
        // `settle` sleeps on `next_timer` and runs `on_timer`, as `run` does.
        assert!(app.settle(|a| a.tab_tip.shown.is_some()).await);
        assert!(start.elapsed() >= DELAY, "shown after {:?}", start.elapsed());
        let term = draw(&mut app, 100);
        assert!(tip_row(&term, &app).contains(" src/a.rs "));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn moves_on_the_same_tab_keep_the_tooltip_another_tab_restarts_it() {
        let (_d, _root, outside, mut app) = setup();
        app.test_open_file(outside.clone());
        assert!(app.settle(|a| a.group().tabs.len() == 2).await);
        // Moving within the resting tab keeps the deadline.
        let (x, y) = tab_pos(&mut app, 200, 0);
        app.mouse(MouseEventKind::Moved, x, y);
        let due = app.tab_tip.deadline().unwrap();
        app.mouse(MouseEventKind::Moved, x + 1, y);
        assert_eq!(app.tab_tip.deadline(), Some(due));
        // Shown, then moves within the tab keep it.
        app.test_tab_tip_tick(due);
        assert!(app.tab_tip.shown.is_some());
        app.mouse(MouseEventKind::Moved, x, y);
        assert!(app.tab_tip.shown.is_some());
        assert!(app.tab_tip.deadline().is_none());
        // Another tab: the old tip goes, a new rest starts, and it shows that tab's path.
        let (x1, _) = tab_pos(&mut app, 200, 1);
        app.mouse(MouseEventKind::Moved, x1, y);
        assert!(app.tab_tip.shown.is_none());
        let due = app.tab_tip.deadline().unwrap();
        app.test_tab_tip_tick(due);
        let term = draw(&mut app, 200);
        assert!(tip_row(&term, &app).contains(&outside.display().to_string()));
    }
}

/// file_info-b: the context menu widget, opened with a hand-built item list: drawing, placement,
/// keys, mouse and dismissal.
mod file_info_menu {
    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::command::{Command, ContextMenuCommand};
    use crate::context_menu::MenuItem;
    use crate::workspace::Workspace;
    use crate::workspace::trust::TrustStore;

    fn app() -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let trust = TrustStore::load(root.join("trust.toml"));
        let mut app = App::new(Workspace::load(root), trust, None, true);
        app.test_start();
        // Truecolor whatever `COLORTERM` says: on 256 colours the menu and editor backgrounds
        // round to the same index, so CI (no `COLORTERM`) could not tell them apart.
        app.theme = crate::theme::Theme::dark_plus(true);
        (dir, app)
    }

    fn draw(app: &mut App) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    fn items() -> Vec<MenuItem> {
        vec![
            MenuItem::new("Toggle Panel", Command::TogglePanel),
            MenuItem::Separator,
            MenuItem::new("Off", Command::ToggleProblems).disabled(),
            MenuItem::new("Copy", Command::Copy),
        ]
    }

    /// Opens the menu at (x, y) and draws it; returns its rect.
    fn open(app: &mut App, x: u16, y: u16) -> (ratatui::layout::Rect, Terminal<TestBackend>) {
        app.open_context_menu((x, y), items());
        let term = draw(app);
        (app.hits.context_menu.expect("menu drawn").rect, term)
    }

    fn row(term: &Terminal<TestBackend>, r: ratatui::layout::Rect, i: u16) -> String {
        let b = term.backend().buffer();
        (r.x..r.right()).map(|x| b[(x, r.y + i)].symbol()).collect()
    }

    #[tokio::test]
    async fn file_info_menu_draws_padded_rows_hint_separator_and_colours() {
        let (_d, mut app) = app();
        let (r, term) = open(&mut app, 10, 5);
        assert_eq!((r.x, r.y, r.height), (10, 5, 4));
        assert!(row(&term, r, 0).starts_with(" Toggle Panel"));
        assert!(row(&term, r, 1).trim().chars().all(|c| c == '─') && row(&term, r, 1).contains('─'));
        let copy = row(&term, r, 3);
        let hint = app.keymap.binding_for(Command::Copy).unwrap().label();
        assert!(
            copy.starts_with(" Copy") && copy.ends_with(&format!("{hint} ")),
            "{copy:?}"
        );
        let b = term.backend().buffer();
        let t = &app.theme;
        // Selected row filled, others on the menu background, disabled dimmed.
        assert_eq!(b[(r.x, r.y)].bg, t.get("menu.selectionBackground").bg.unwrap());
        assert_eq!(b[(r.x, r.y + 3)].bg, t.get("menu.background").bg.unwrap());
        assert_ne!(t.get("menu.background").bg, t.get("editor").bg);
        assert_eq!(b[(r.x + 1, r.y + 2)].fg, t.get("menu.disabledForeground").fg.unwrap());
    }

    #[tokio::test]
    async fn file_info_menu_stays_inside_the_screen_at_every_edge() {
        let (_d, mut app) = app();
        for (x, y) in [(0, 0), (99, 0), (0, 29), (99, 29), (50, 28)] {
            let (r, _) = open(&mut app, x, y);
            assert!(r.right() <= 100 && r.bottom() <= 30, "{x},{y}: {r:?}");
            assert_eq!(r.height, 4);
        }
        let (r, _) = open(&mut app, 99, 29);
        assert_eq!((r.right(), r.bottom()), (99, 29), "flipped left and up of the anchor");
    }

    #[tokio::test]
    async fn file_info_menu_keys_skip_disabled_enter_runs_and_others_are_swallowed() {
        let (_d, mut app) = app();
        open(&mut app, 10, 5);
        assert_eq!(app.context_menu.as_ref().unwrap().selected, 0);
        app.press(K::Down, M::NONE);
        assert_eq!(
            app.context_menu.as_ref().unwrap().selected,
            3,
            "separator and disabled skipped"
        );
        app.press(K::Down, M::NONE);
        assert_eq!(app.context_menu.as_ref().unwrap().selected, 0, "wraps");
        // Typing and other bound keys do nothing to the editor or the menu.
        app.type_text("zz");
        app.press_bound(Command::ShowCommands);
        assert!(app.palette.is_none() && app.context_menu.is_some());
        assert!(!app.ui.panel_visible);
        let before = app.ui.panel_visible;
        app.press(K::Enter, M::NONE);
        assert!(app.context_menu.is_none());
        assert_ne!(app.ui.panel_visible, before, "Toggle Panel ran");
    }

    #[tokio::test]
    async fn file_info_menu_escape_closes_and_runs_nothing() {
        let (_d, mut app) = app();
        open(&mut app, 10, 5);
        app.press(K::Esc, M::NONE);
        assert!(app.context_menu.is_none() && !app.ui.panel_visible);
        draw(&mut app);
        assert!(app.hits.context_menu.is_none());
        // A keymap binding, so also rebindable.
        assert!(
            app.keymap
                .binding_for(Command::ContextMenu(ContextMenuCommand::Close))
                .is_some()
        );
    }

    #[tokio::test]
    async fn file_info_menu_hover_selects_click_runs_disabled_and_separator_do_nothing() {
        let (_d, mut app) = app();
        let (r, _) = open(&mut app, 10, 5);
        let (x, y) = (r.x + 2, r.y);
        app.mouse(MouseEventKind::Moved, x, y + 3);
        assert_eq!(app.context_menu.as_ref().unwrap().selected, 3);
        app.mouse(MouseEventKind::Moved, x, y + 2);
        app.mouse(MouseEventKind::Moved, x, y + 1);
        assert_eq!(
            app.context_menu.as_ref().unwrap().selected,
            3,
            "disabled / separator not hovered"
        );
        app.mouse(MouseEventKind::Down(MouseButton::Left), x, y + 2);
        app.mouse(MouseEventKind::Down(MouseButton::Left), x, y + 1);
        assert!(app.context_menu.is_some());
        app.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
        assert!(app.context_menu.is_none());
        assert!(app.ui.panel_visible, "Toggle Panel ran");
    }

    #[tokio::test]
    async fn file_info_menu_outside_click_closes_and_is_consumed() {
        let (_d, mut app) = app();
        open(&mut app, 10, 5);
        app.mouse(MouseEventKind::Down(MouseButton::Left), 60, 15);
        assert!(app.context_menu.is_none());
        assert!(!app.ui.panel_visible);
        assert!(app.palette.is_none() && app.prompt.is_none());
        // Right-click outside closes too.
        open(&mut app, 10, 5);
        app.mouse(MouseEventKind::Down(MouseButton::Right), 60, 15);
        assert!(app.context_menu.is_none());
    }

    #[tokio::test]
    async fn file_info_menu_wheel_and_focus_loss_close_it() {
        let (_d, mut app) = app();
        open(&mut app, 10, 5);
        app.mouse(MouseEventKind::ScrollDown, 60, 15);
        assert!(app.context_menu.is_none());
        open(&mut app, 10, 5);
        app.test_focus_lost();
        assert!(app.context_menu.is_none());
        open(&mut app, 10, 5);
        app.mouse(MouseEventKind::ScrollUp, 11, 5);
        assert!(app.context_menu.is_none());
    }

    #[tokio::test]
    async fn file_info_menu_closes_when_another_command_runs() {
        let (_d, mut app) = app();
        open(&mut app, 10, 5);
        app.test_execute(Command::ToggleProblems);
        assert!(app.context_menu.is_none());
    }
}

/// file_info-b, validator's additions: keys, pastes and an outside click never reach the editor
/// under the menu; the hint and the keys follow `keybindings.toml`; empty and all-disabled menus;
/// the item's command runs after the menu has closed.
mod file_info_menu_more {
    use crossterm::event::{Event, KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::command::{Command, ContextMenuCommand};
    use crate::config::keymap::{self, Keymap, Platform};
    use crate::context_menu::MenuItem;
    use crate::workspace::Workspace;
    use crate::workspace::trust::TrustStore;

    fn app(text: &str) -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        std::fs::write(root.join("a.txt"), text).unwrap();
        let trust = TrustStore::load(root.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.clone()), trust, None, true);
        app.test_start();
        app.test_open(Buffer::open(&root.join("a.txt")).unwrap());
        (dir, app)
    }

    fn draw(app: &mut App) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    fn text(app: &App) -> String {
        app.active_buffer().unwrap().rope.to_string()
    }

    fn head(app: &App) -> usize {
        app.group().active_tab().unwrap().view.selections.primary().head.0
    }

    fn row(term: &Terminal<TestBackend>, r: ratatui::layout::Rect, i: u16) -> String {
        let b = term.backend().buffer();
        (r.x..r.right()).map(|x| b[(x, r.y + i)].symbol()).collect()
    }

    #[tokio::test]
    async fn file_info_menu_keys_pastes_and_outside_clicks_never_reach_the_editor() {
        let (_d, mut app) = app("abc\nxyz\n");
        draw(&mut app);
        let editor = app.hits.group(app.groups.active).unwrap().editor;
        app.open_context_menu((60, 20), vec![MenuItem::new("Copy", Command::Copy)]);
        draw(&mut app);
        app.type_text("zz");
        for code in [K::Backspace, K::Delete, K::Tab, K::Right, K::End] {
            app.press(code, M::NONE);
        }
        app.press(K::Char('a'), M::CONTROL); // select all in the editor
        app.handle_test_event(Event::Paste("pasted".into()));
        assert!(app.context_menu.is_some(), "unbound keys leave the menu open");
        assert_eq!(text(&app), "abc\nxyz\n");
        assert_eq!(head(&app), 0);
        assert!(app.group().active_tab().unwrap().view.selections.primary().is_empty());
        // A press on the editor's second line closes the menu and moves no cursor ...
        let (x, y) = (editor.x + 2, editor.y + 1);
        app.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
        app.mouse(MouseEventKind::Up(MouseButton::Left), x, y);
        assert!(app.context_menu.is_none());
        assert_eq!(head(&app), 0, "the closing click is consumed");
        // ... though the same press with no menu does.
        draw(&mut app);
        app.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
        app.mouse(MouseEventKind::Up(MouseButton::Left), x, y);
        assert_ne!(head(&app), 0);
    }

    #[tokio::test]
    async fn file_info_menu_hint_and_keys_follow_keybindings_toml() {
        let (dir, mut app) = app("abc\n");
        assert!(app.keymap.binding_for(Command::ReopenAsHex).is_none());
        let config = dir.path().join(keymap::FILE_NAME);
        let toml = format!(
            "[[binding]]\nkey = \"ctrl+alt+y\"\ncommand = \"{}\"\n\n\
             [[binding]]\nkey = \"j\"\ncommand = \"contextMenu.down\"\ncontext = \"contextMenu\"\n",
            Command::Copy.name()
        );
        std::fs::write(&config, toml).unwrap();
        let (km, errors) = Keymap::load(&config, Platform::current());
        assert!(errors.is_empty(), "{errors:?}");
        app.set_keymap(km, errors);
        let hint = app.keymap.binding_for(Command::Copy).unwrap().label();
        assert!(hint.to_lowercase().contains('y'), "{hint}");
        app.open_context_menu(
            (10, 5),
            vec![
                MenuItem::new("Copy", Command::Copy),
                MenuItem::new("Hex", Command::ReopenAsHex),
            ],
        );
        let term = draw(&mut app);
        let r = app.hits.context_menu.unwrap().rect;
        assert!(
            row(&term, r, 0).ends_with(&format!("{hint} ")),
            "{:?}",
            row(&term, r, 0)
        );
        assert_eq!(row(&term, r, 1).trim_end(), " Hex", "an unbound command has no hint");
        // `j` is now Down; Down itself lost its key (a rebound command loses its defaults).
        app.press(K::Down, M::NONE);
        assert_eq!(app.context_menu.as_ref().unwrap().selected, 0);
        app.press(K::Char('j'), M::NONE);
        assert_eq!(app.context_menu.as_ref().unwrap().selected, 1);
        assert_eq!(text(&app), "abc\n");
    }

    #[tokio::test]
    async fn file_info_menu_empty_or_all_disabled_runs_nothing_and_still_closes() {
        let (_d, mut app) = app("abc\n");
        // Empty: nothing drawn, keys swallowed, Esc closes.
        app.open_context_menu((10, 5), vec![]);
        draw(&mut app);
        assert!(app.hits.context_menu.is_none());
        app.press(K::Enter, M::NONE);
        app.press(K::Down, M::NONE);
        assert!(app.context_menu.is_some());
        assert_eq!(text(&app), "abc\n");
        app.press(K::Esc, M::NONE);
        assert!(app.context_menu.is_none());
        // All disabled: drawn dimmed, Enter and clicks run nothing and keep it open.
        app.open_context_menu(
            (10, 5),
            vec![
                MenuItem::new("Panel", Command::TogglePanel).disabled(),
                MenuItem::Separator,
            ],
        );
        let term = draw(&mut app);
        let r = app.hits.context_menu.unwrap().rect;
        let b = term.backend().buffer();
        assert_eq!(
            b[(r.x + 1, r.y)].fg,
            app.theme.get("menu.disabledForeground").fg.unwrap()
        );
        assert_ne!(b[(r.x, r.y)].bg, app.theme.get("menu.selectionBackground").bg.unwrap());
        app.press(K::Down, M::NONE);
        app.press(K::Enter, M::NONE);
        app.mouse(MouseEventKind::Moved, r.x + 1, r.y);
        app.mouse(MouseEventKind::Down(MouseButton::Left), r.x + 1, r.y);
        assert!(app.context_menu.is_some() && !app.ui.panel_visible);
        // A click outside still closes it.
        app.mouse(MouseEventKind::Down(MouseButton::Left), 80, 25);
        assert!(app.context_menu.is_none() && !app.ui.panel_visible);
    }

    #[tokio::test]
    async fn file_info_menu_item_runs_after_the_menu_has_closed() {
        let (_d, mut app) = app("abc\n");
        // An item opening the palette: it ends up open with the menu gone, keys going to it.
        app.open_context_menu((10, 5), vec![MenuItem::new("Commands", Command::ShowCommands)]);
        draw(&mut app);
        app.press(K::Enter, M::NONE);
        assert!(app.context_menu.is_none());
        assert!(
            app.palette.is_some(),
            "the palette opened and was not closed by the menu"
        );
        app.press(K::Esc, M::NONE);
        assert!(app.palette.is_none());
        // Likewise by a click.
        app.open_context_menu((10, 5), vec![MenuItem::new("Commands", Command::ShowCommands)]);
        draw(&mut app);
        let r = app.hits.context_menu.unwrap().rect;
        app.mouse(MouseEventKind::Down(MouseButton::Left), r.x + 1, r.y);
        assert!(app.context_menu.is_none() && app.palette.is_some());
        // The menu's own commands do nothing once it is closed (e.g. from the palette).
        app.press(K::Esc, M::NONE);
        app.test_execute(Command::ContextMenu(ContextMenuCommand::Accept));
        assert!(app.palette.is_none() && app.context_menu.is_none());
    }
}

/// file_info-c: the tab menu (`menu_for(MenuTarget::Tab)`, a tab right-click opening it at the
/// pointer after activating the tab), its path items on the clipboard, disabled items on an
/// untitled tab, File History through the menu, dismissal and replacement.
mod file_info_tab_menu {
    use std::fs;

    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    /// Workspace `proj` with `src/a.rs` and `src/b.rs` open (b active), a file outside it.
    fn setup() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf, App) {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let root = base.join("proj");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/a.rs"), "fn a() {}\n").unwrap();
        fs::write(root.join("src/b.rs"), "fn b() {}\n").unwrap();
        let outside = base.join("outside.txt");
        fs::write(&outside, "x\n").unwrap();
        let trust = TrustStore::load(base.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.clone()), trust, None, true);
        app.test_start();
        app.test_open(Buffer::open(&root.join("src/a.rs")).unwrap());
        app.test_open(Buffer::open(&root.join("src/b.rs")).unwrap());
        (dir, root, outside, app)
    }

    fn draw_w(app: &mut App, width: u16) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(width, 30)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    fn draw(app: &mut App) -> Terminal<TestBackend> {
        draw_w(app, 100)
    }

    fn right_click_tab_w(app: &mut App, i: usize, width: u16) -> (u16, u16) {
        draw_w(app, width);
        let g = app.hits.groups[0].clone();
        let at = (g.tabs.iter().find(|t| t.index == i).unwrap().x0 + 1, g.tab_bar.y);
        app.mouse(MouseEventKind::Down(MouseButton::Right), at.0, at.1);
        at
    }

    fn right_click_tab(app: &mut App, i: usize) -> (u16, u16) {
        right_click_tab_w(app, i, 100)
    }

    /// The tab menu's rows above its file items: Close, Close Others, Close All, Close Saved, a separator.
    const CLOSE_ROWS: u16 = 5;

    /// Left-clicks the tab menu's file item row `i` (the separator counts), below the close rows.
    fn click_row(app: &mut App, i: u16) {
        draw(app);
        let r = app.hits.context_menu.expect("menu open").rect;
        app.mouse(MouseEventKind::Down(MouseButton::Left), r.x + 1, r.y + CLOSE_ROWS + i);
    }

    fn row_text(term: &Terminal<TestBackend>, y: u16) -> String {
        let b = term.backend().buffer();
        (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
    }

    #[tokio::test]
    async fn file_info_tab_right_click_opens_the_menu_at_the_pointer_and_activates_the_tab() {
        let (_d, _root, _o, mut app) = setup();
        assert_eq!(app.group().active, 1);
        let at = right_click_tab(&mut app, 0);
        assert_eq!(app.group().active, 0);
        assert!(app.palette.is_none());
        let term = draw(&mut app);
        let r = app.hits.context_menu.expect("menu").rect;
        // At the pointer's column, on the row below it: the tab bar stays drawn.
        assert_eq!((r.x, r.y), (at.0, at.1 + 1));
        let bar = row_text(&term, at.1);
        assert!(bar.contains("a.rs") && bar.contains("b.rs"), "{bar}");
        let all: String = (r.y..r.bottom()).map(|y| row_text(&term, y)).collect();
        let reveal = if cfg!(target_os = "macos") {
            "Reveal in Finder"
        } else {
            "Open Containing Folder"
        };
        for label in ["Copy Relative Path", "Copy Path", reveal, "File History: Compare"] {
            assert!(all.contains(label), "{label}");
        }
        // The text is untouched.
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "fn a() {}\n");
    }

    #[tokio::test]
    async fn file_info_tab_menu_copies_the_relative_and_the_full_path() {
        let (_d, root, _o, mut app) = setup();
        right_click_tab(&mut app, 0);
        click_row(&mut app, 0);
        assert!(app.context_menu.is_none());
        assert_eq!(app.clipboard.read().unwrap(), "src/a.rs");
        right_click_tab(&mut app, 1);
        click_row(&mut app, 1);
        assert_eq!(app.clipboard.read().unwrap(), root.join("src/b.rs").to_string_lossy());
    }

    #[tokio::test]
    async fn file_info_tab_menu_outside_the_workspace_copies_the_full_path_for_both() {
        let (_d, _root, outside, mut app) = setup();
        app.test_open(Buffer::open(&outside).unwrap());
        let i = app.group().active;
        for row in [0, 1] {
            right_click_tab(&mut app, i);
            click_row(&mut app, row);
            assert_eq!(app.clipboard.read().unwrap(), outside.to_string_lossy());
        }
    }

    #[tokio::test]
    async fn file_info_tab_menu_reveal_runs_the_command_and_closes_the_menu() {
        let (_d, _root, _o, mut app) = setup();
        right_click_tab(&mut app, 0);
        // Seventh item (third file item) by keys; the real file manager is skipped in tests
        // (`JED_TEST_REVEAL`), and its failure message is `side.rs`'s `RevealFailed` test.
        for _ in 0..6 {
            app.press(K::Down, M::NONE);
        }
        assert_eq!(
            app.context_menu.as_ref().unwrap().selected_command(),
            Some(crate::command::Command::RevealInFinder)
        );
        let before = app.clipboard.read().ok();
        app.press(K::Enter, M::NONE);
        assert!(app.context_menu.is_none());
        assert_eq!(app.clipboard.read().ok(), before);
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "fn a() {}\n");
    }

    #[tokio::test]
    async fn file_info_tab_menu_items_are_disabled_on_an_untitled_tab() {
        let dir = tempfile::tempdir().unwrap();
        let root = workspace::normalize(dir.path());
        let trust = TrustStore::load(root.join("trust.toml"));
        let mut app = App::new(Workspace::load(root), trust, None, true);
        app.test_start();
        app.test_open(Buffer::untitled(1));
        right_click_tab(&mut app, 0);
        assert!(app.context_menu.is_some());
        let before = app.clipboard.read().ok();
        for row in [0, 1, 2, 4] {
            click_row(&mut app, row);
            assert!(app.context_menu.is_some(), "row {row} closed the menu");
        }
        assert_eq!(app.clipboard.read().ok(), before);
        app.press(K::Enter, M::NONE);
        assert!(app.palette.is_none());
    }

    #[tokio::test]
    async fn file_info_tab_menu_file_history_show_runs_for_that_tab() {
        let (_d, _root, _o, mut app) = setup();
        right_click_tab(&mut app, 0);
        click_row(&mut app, 4);
        assert!(app.context_menu.is_none());
        assert_eq!(app.group().active, 0);
        // No history yet: the command ran (off-thread listing) and says so for a.rs.
        assert!(
            app.settle(|a| a.message.as_ref().is_some_and(|m| m.text.contains("src/a.rs")))
                .await
        );
    }

    #[tokio::test]
    async fn file_info_tab_menu_escape_and_outside_click_dismiss_and_a_second_tab_replaces() {
        let (_d, _root, _o, mut app) = setup();
        right_click_tab(&mut app, 0);
        app.press(K::Esc, M::NONE);
        assert!(app.context_menu.is_none());
        right_click_tab(&mut app, 0);
        draw(&mut app);
        app.mouse(MouseEventKind::Down(MouseButton::Left), 90, 20);
        assert!(app.context_menu.is_none());
        // The menu opens below the tab bar, so a tab right of the first one is still reachable.
        let first = right_click_tab(&mut app, 0);
        let second = right_click_tab(&mut app, 1);
        assert_ne!(first, second);
        let menu = app.context_menu.as_ref().expect("replaced");
        assert_eq!(menu.anchor, (second.0, second.1 + 1));
        assert_eq!(app.group().active, 1);
        click_row(&mut app, 0);
        assert_eq!(app.clipboard.read().unwrap(), "src/b.rs");
    }

    #[tokio::test]
    async fn file_info_tab_menu_on_a_narrow_screen_stays_inside_it() {
        let (_d, _root, _o, mut app) = setup();
        right_click_tab_w(&mut app, 1, 30);
        draw_w(&mut app, 30);
        let r = app.hits.context_menu.unwrap().rect;
        assert!(r.right() <= 30 && r.bottom() <= 30, "{r:?}");
        assert!(r.y > app.hits.groups[0].tab_bar.y, "{r:?} covers the tab bar");
    }

    /// The menu acts on the right-clicked tab of an unfocused group, not the focused one's.
    #[tokio::test]
    async fn file_info_tab_menu_acts_on_a_tab_of_another_group() {
        let (_d, _root, _o, mut app) = setup();
        app.test_execute(crate::command::Command::SplitRight);
        let ids = app.groups.ids();
        assert_eq!(app.groups.active, ids[1]);
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "fn b() {}\n");
        right_click_tab(&mut app, 0);
        assert_eq!(app.groups.active, ids[0]);
        click_row(&mut app, 0);
        assert_eq!(app.clipboard.read().unwrap(), "src/a.rs");
    }

    /// A right-click on a tab's close button opens the menu; it doesn't close the tab.
    #[tokio::test]
    async fn file_info_tab_menu_from_the_close_button() {
        let (_d, _root, _o, mut app) = setup();
        draw(&mut app);
        let g = app.hits.groups[0].clone();
        let t = g.tabs.iter().find(|t| t.index == 0).unwrap();
        app.mouse(MouseEventKind::Down(MouseButton::Right), t.close_x0, g.tab_bar.y);
        assert_eq!(app.group().tabs.len(), 2);
        assert_eq!(app.group().active, 0);
        assert_eq!(
            app.context_menu.as_ref().expect("menu").anchor,
            (t.close_x0, g.tab_bar.y + 1)
        );
        click_row(&mut app, 0);
        assert_eq!(app.clipboard.read().unwrap(), "src/a.rs");
    }

    /// A hex tab has a file: its items are enabled and act on it.
    #[tokio::test]
    async fn file_info_tab_menu_on_a_hex_tab_copies_its_path() {
        let (_d, root, _o, mut app) = setup();
        let bin = root.join("src/bin.dat");
        fs::write(&bin, [0u8, 1, 2]).unwrap();
        app.open_initial_hex(bin, crate::hex::HexDoc::new(vec![0, 1, 2]));
        let i = app.group().active;
        right_click_tab(&mut app, i);
        click_row(&mut app, 0);
        assert!(app.context_menu.is_none());
        assert_eq!(app.clipboard.read().unwrap(), "src/bin.dat");
    }

    /// A shell tab in an editor group has no file: every item is disabled.
    #[tokio::test(flavor = "multi_thread")]
    async fn file_info_tab_menu_items_are_disabled_on_a_shell_tab() {
        let (_d, _root, _o, mut app) = setup();
        app.tasks.shell = jterm::testing::fake_shell();
        app.new_shell_in_editor();
        assert!(app.group().active_shell().is_some());
        let i = app.group().active;
        right_click_tab(&mut app, i);
        let menu = app.context_menu.as_ref().expect("menu");
        assert!(menu.items.iter().skip(CLOSE_ROWS as usize).all(|it| match it {
            crate::context_menu::MenuItem::Item { enabled, .. } => !enabled,
            crate::context_menu::MenuItem::Separator => true,
        }));
        click_row(&mut app, 0);
        assert!(app.context_menu.is_some());
    }
}

/// file_info-d: the editor menu (`MenuTarget::Editor`): a right-click in a text tab's text opens the
/// tab menu's items at the pointer for the active file without touching the selection; and
/// `file_info_done_when`, one walk through the whole task's "Done when" on one app.
mod file_info_editor_menu {
    use std::fs;
    use std::time::Instant;

    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::app::tab_tip::DELAY;
    use crate::buffer::Buffer;
    use crate::buffer::pos::ByteIdx;
    use crate::selection::{Selection, Selections};
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    /// Workspace `proj` with `src/a.rs` and `src/b.rs` (several lines) open (b active), a file outside it.
    fn setup() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf, App) {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let root = base.join("proj");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/a.rs"), "fn a() {}\nsecond line\nthird line\n").unwrap();
        fs::write(root.join("src/b.rs"), "fn b() {}\nsecond line\nthird line\n").unwrap();
        let outside = base.join("outside.txt");
        fs::write(&outside, "x\n").unwrap();
        let trust = TrustStore::load(base.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.clone()), trust, None, true);
        app.test_start();
        app.test_open(Buffer::open(&root.join("src/a.rs")).unwrap());
        app.test_open(Buffer::open(&root.join("src/b.rs")).unwrap());
        (dir, root, outside, app)
    }

    fn draw_w(app: &mut App, w: u16, h: u16) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    fn draw(app: &mut App) -> Terminal<TestBackend> {
        draw_w(app, 100, 30)
    }

    fn row_text(term: &Terminal<TestBackend>, y: u16) -> String {
        let b = term.backend().buffer();
        (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
    }

    /// A cell in the text on line `line` (relative to the text area), a few columns in.
    fn text_cell(app: &mut App, line: u16) -> (u16, u16) {
        draw(app);
        let t = app.hits.groups[0].text;
        (t.x + 3, t.y + line)
    }

    fn right_click(app: &mut App, at: (u16, u16)) {
        draw(app);
        app.mouse(MouseEventKind::Down(MouseButton::Right), at.0, at.1);
    }

    fn click_row(app: &mut App, i: u16) {
        draw(app);
        let r = app.hits.context_menu.expect("menu open").rect;
        app.mouse(MouseEventKind::Down(MouseButton::Left), r.x + 1, r.y + i);
    }

    fn selection_dump(app: &App) -> String {
        format!("{:?}", app.group().active_tab().unwrap().view.selections)
    }

    fn select_range(app: &mut App, a: usize, b: usize) {
        let (buf, view) = app.active_mut().unwrap();
        buf.seal_undo();
        view.selections = Selections::single(Selection::new(ByteIdx(a), ByteIdx(b)));
    }

    #[tokio::test]
    async fn file_info_editor_right_click_opens_the_menu_at_the_pointer_and_keeps_the_selection() {
        let (_d, _root, _o, mut app) = setup();
        select_range(&mut app, 2, 15);
        let before = selection_dump(&app);
        let at = text_cell(&mut app, 2);
        right_click(&mut app, at);
        assert!(app.context_menu.is_some());
        assert_eq!(selection_dump(&app), before);
        assert_eq!(
            app.active_buffer().unwrap().rope.to_string(),
            "fn b() {}\nsecond line\nthird line\n"
        );
        let term = draw(&mut app);
        let r = app.hits.context_menu.unwrap().rect;
        assert_eq!((r.x, r.y), at, "opens at the pointer cell");
        let all: String = (r.y..r.bottom()).map(|y| row_text(&term, y)).collect();
        for label in ["Copy Relative Path", "Copy Path", "File History: Compare"] {
            assert!(all.contains(label), "{label}");
        }
        app.press(K::Esc, M::NONE);
        assert_eq!(selection_dump(&app), before);
    }

    #[tokio::test]
    async fn file_info_editor_menu_acts_on_the_active_file() {
        let (_d, root, _o, mut app) = setup();
        let at = text_cell(&mut app, 0);
        right_click(&mut app, at);
        click_row(&mut app, 0);
        assert_eq!(app.clipboard.read().unwrap(), "src/b.rs");
        right_click(&mut app, at);
        click_row(&mut app, 1);
        assert_eq!(app.clipboard.read().unwrap(), root.join("src/b.rs").to_string_lossy());
    }

    #[tokio::test]
    async fn file_info_editor_menu_in_an_unfocused_group_focuses_it_for_its_file() {
        let (_d, _root, _o, mut app) = setup();
        app.test_execute(crate::command::Command::SplitRight);
        // The left group shows a.rs, the focused right one b.rs.
        let ids = app.groups.ids();
        app.groups.active = ids[0];
        app.group_mut().active = 0;
        app.groups.active = ids[1];
        draw(&mut app);
        let t = app.hits.group(ids[0]).unwrap().text;
        app.mouse(MouseEventKind::Down(MouseButton::Right), t.x + 3, t.y);
        assert_eq!(app.groups.active, ids[0]);
        click_row(&mut app, 0);
        assert_eq!(app.clipboard.read().unwrap(), "src/a.rs");
    }

    #[tokio::test]
    async fn file_info_editor_menu_outside_the_workspace_and_untitled() {
        let (_d, _root, outside, mut app) = setup();
        app.test_open(Buffer::open(&outside).unwrap());
        let at = text_cell(&mut app, 0);
        right_click(&mut app, at);
        click_row(&mut app, 0);
        assert_eq!(app.clipboard.read().unwrap(), outside.to_string_lossy());

        app.test_open(Buffer::untitled(1));
        let before = app.clipboard.read().ok();
        right_click(&mut app, at);
        assert!(app.context_menu.is_some());
        for row in [0, 1, 2, 4] {
            click_row(&mut app, row);
            assert!(app.context_menu.is_some(), "row {row}");
        }
        assert_eq!(app.clipboard.read().ok(), before);
    }

    #[tokio::test]
    async fn file_info_editor_menu_escape_and_outside_click_dismiss() {
        let (_d, _root, _o, mut app) = setup();
        let at = text_cell(&mut app, 0);
        right_click(&mut app, at);
        app.press(K::Esc, M::NONE);
        assert!(app.context_menu.is_none());
        right_click(&mut app, at);
        let before = selection_dump(&app);
        app.mouse(MouseEventKind::Down(MouseButton::Left), 90, 25);
        assert!(app.context_menu.is_none());
        // The dismissing click didn't reach the editor.
        assert_eq!(selection_dump(&app), before);
    }

    #[tokio::test]
    async fn file_info_editor_right_click_replaces_a_tab_menu() {
        let (_d, _root, _o, mut app) = setup();
        draw(&mut app);
        let g = app.hits.groups[0].clone();
        let tab = (g.tabs[0].x0 + 1, g.tab_bar.y);
        app.mouse(MouseEventKind::Down(MouseButton::Right), tab.0, tab.1);
        assert_eq!(app.group().active, 0);
        assert_eq!(app.context_menu.as_ref().unwrap().anchor, (tab.0, tab.1 + 1));
        let at = text_cell(&mut app, 10);
        right_click(&mut app, at);
        assert_eq!(app.context_menu.as_ref().expect("replaced").anchor, at);
        click_row(&mut app, 0);
        assert_eq!(app.clipboard.read().unwrap(), "src/a.rs");
    }

    #[tokio::test]
    async fn file_info_editor_menu_not_on_the_gutter_or_scroll_bar() {
        let (_d, _root, _o, mut app) = setup();
        draw(&mut app);
        let g = app.hits.groups[0].clone();
        assert!(g.text.x > g.editor.x, "a gutter is drawn");
        app.mouse(MouseEventKind::Down(MouseButton::Right), g.editor.x, g.text.y);
        assert!(app.context_menu.is_none(), "gutter");
        let bar = g.scrollbar.expect("scroll bar").track;
        app.mouse(MouseEventKind::Down(MouseButton::Right), bar.x, bar.y);
        assert!(app.context_menu.is_none(), "scroll bar");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn file_info_editor_menu_not_on_a_shell_tab() {
        let (_d, _root, _o, mut app) = setup();
        app.tasks.shell = jterm::testing::fake_shell();
        app.new_shell_in_editor();
        assert!(app.group().active_shell().is_some());
        draw(&mut app);
        let t = app.hits.groups[0].editor;
        app.mouse(MouseEventKind::Down(MouseButton::Right), t.x + 3, t.y + 2);
        assert!(app.context_menu.is_none());
    }

    #[tokio::test]
    async fn file_info_editor_menu_near_the_corner_stays_on_screen() {
        let (_d, _root, _o, mut app) = setup();
        draw_w(&mut app, 40, 12);
        let t = app.hits.groups[0].text;
        app.mouse(MouseEventKind::Down(MouseButton::Right), t.right() - 1, t.bottom() - 1);
        draw_w(&mut app, 40, 12);
        let r = app.hits.context_menu.expect("menu").rect;
        assert!(r.right() <= 40 && r.bottom() <= 12, "{r:?}");
    }

    /// The whole task's "Done when" on one app.
    #[tokio::test]
    async fn file_info_done_when() {
        let (_d, root, outside, mut app) = setup();
        app.test_open(Buffer::open(&outside).unwrap());
        // Resting on a workspace tab: the relative path; on the outside file: its full path; gone on moving.
        draw(&mut app);
        let g = app.hits.groups[0].clone();
        let tab = |i| (g.tabs.iter().find(|t| t.index == i).unwrap().x0 + 1, g.tab_bar.y);
        let under = |app: &mut App| row_text(&draw(app), g.tab_bar.y + 1);
        let (x, y) = tab(0);
        app.mouse(MouseEventKind::Moved, x, y);
        app.test_tab_tip_tick(Instant::now() + DELAY);
        assert!(under(&mut app).contains(" src/a.rs "));
        let (x, y) = tab(2);
        app.mouse(MouseEventKind::Moved, x, y);
        app.test_tab_tip_tick(Instant::now() + DELAY);
        assert!(under(&mut app).contains(&outside.to_string_lossy().to_string()));
        app.mouse(MouseEventKind::Moved, 50, 15);
        assert!(!under(&mut app).contains("outside.txt"));
        // Right-click a tab: the menu; the two copies reach the clipboard.
        let (x, y) = tab(0);
        // (Its path items come after Close, Close Others, Close All, Close Saved and a separator.)
        app.mouse(MouseEventKind::Down(MouseButton::Right), x, y);
        assert!(app.context_menu.is_some());
        click_row(&mut app, 5);
        assert_eq!(app.clipboard.read().unwrap(), "src/a.rs");
        app.mouse(MouseEventKind::Down(MouseButton::Right), x, y);
        click_row(&mut app, 6);
        assert_eq!(app.clipboard.read().unwrap(), root.join("src/a.rs").to_string_lossy());
        // Right-click in the editor: the same menu, selection kept; Escape / a click outside dismiss.
        select_range(&mut app, 1, 8);
        let before = selection_dump(&app);
        let at = text_cell(&mut app, 2);
        right_click(&mut app, at);
        assert!(app.context_menu.is_some());
        assert_eq!(selection_dump(&app), before);
        click_row(&mut app, 0);
        assert_eq!(app.clipboard.read().unwrap(), "src/a.rs");
        right_click(&mut app, at);
        app.press(K::Esc, M::NONE);
        assert!(app.context_menu.is_none());
        right_click(&mut app, at);
        app.mouse(MouseEventKind::Down(MouseButton::Left), 90, 25);
        assert!(app.context_menu.is_none());
        assert_eq!(selection_dump(&app), before);
        // An untitled buffer's items are disabled.
        app.test_open(Buffer::untitled(1));
        right_click(&mut app, at);
        click_row(&mut app, 0);
        assert!(app.context_menu.is_some());
        // The commands run from the palette and are unbound by default on both platforms
        // (`terminal_docs_list_every_cmd_binding` checks the docs table).
        use crate::command::Command;
        use crate::config::keymap::{Keymap, Platform};
        app.press(K::Esc, M::NONE);
        assert!(app.context_menu.is_none());
        draw(&mut app);
        let g = app.hits.groups[0].clone();
        let (x, y) = (g.tabs.iter().find(|t| t.index == 0).unwrap().x0 + 1, g.tab_bar.y);
        app.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
        app.mouse(MouseEventKind::Up(MouseButton::Left), x, y);
        assert_eq!(app.active_buffer().unwrap().path, root.join("src/a.rs"));
        for (title, want) in [
            ("File: Copy Relative Path of Active File", "src/a.rs".to_string()),
            (
                "File: Copy Path of Active File",
                root.join("src/a.rs").to_string_lossy().to_string(),
            ),
        ] {
            app.clipboard.write(crate::clipboard::Copied {
                text: "stale".into(),
                ..Default::default()
            });
            app.test_execute(Command::ShowCommands);
            app.type_text(title);
            let p = app.palette.as_ref().unwrap();
            assert_eq!(p.rows[p.selected].label, title);
            app.press(K::Enter, M::NONE);
            assert_eq!(app.clipboard.read().unwrap(), want, "{title}");
        }
        for platform in [Platform::MacOs, Platform::Linux] {
            let km = Keymap::default_for(platform);
            for c in [Command::CopyRelativePath, Command::CopyPath, Command::RevealInFinder] {
                assert!(Command::all().contains(&c));
                assert_eq!(km.binding_for(c), None, "{c:?}");
            }
        }
    }

    /// Several cursors, a scrolled view and an edit just made: the right-click (and the dismissal)
    /// moves no cursor, scrolls nothing and adds no undo step.
    #[tokio::test]
    async fn file_info_editor_right_click_keeps_cursors_viewport_and_undo() {
        let (_d, root, _o, mut app) = setup();
        let text: String = (0..200).map(|i| format!("line {i}\n")).collect();
        fs::write(root.join("src/long.rs"), &text).unwrap();
        app.test_open(Buffer::open(&root.join("src/long.rs")).unwrap());
        // Cursors on lines 1 and 3 ("line 1\n" is 7 bytes), then real typing at both.
        {
            let (buf, view) = app.active_mut().unwrap();
            buf.seal_undo();
            view.selections = Selections::new(
                vec![
                    Selection::new(ByteIdx(7), ByteIdx(7)),
                    Selection::new(ByteIdx(21), ByteIdx(21)),
                ],
                0,
            );
        }
        app.type_text("Q");
        let edited = app.active_buffer().unwrap().rope.to_string();
        assert!(edited.starts_with("line 0\nQline 1\nline 2\nQline 3\n"));
        let before = selection_dump(&app);
        assert!(
            before.contains("ByteIdx(8)") && before.contains("ByteIdx(23)"),
            "{before}"
        );
        // Scroll away from the cursors with the wheel.
        let at = text_cell(&mut app, 4);
        for _ in 0..5 {
            app.mouse(MouseEventKind::ScrollDown, at.0, at.1);
        }
        draw(&mut app);
        let top = app.group().active_tab().unwrap().view.top_line();
        assert!(top > 10, "scrolled: {top}");

        right_click(&mut app, at);
        assert!(app.context_menu.is_some());
        assert_eq!(selection_dump(&app), before);
        draw(&mut app);
        assert_eq!(app.group().active_tab().unwrap().view.top_line(), top, "no scroll");
        app.press(K::Esc, M::NONE);
        draw(&mut app);
        assert_eq!(app.group().active_tab().unwrap().view.top_line(), top, "no scroll");
        assert_eq!(selection_dump(&app), before);
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), edited);

        // One undo takes the typing back; there's nothing before it.
        app.test_execute(crate::command::Command::Undo);
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), text);
        app.test_execute(crate::command::Command::Undo);
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), text);
    }
}

/// conf_files: `.conf` / `.config` / `.ini` / `.cfg` open as INI (status bar, colours) and Comment
/// Line toggles `#` (and uncomments `;` lines).
mod conf_files {
    use std::fs;

    use crossterm::event::{KeyCode as K, KeyModifiers as M};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::buffer::pos::ByteIdx;
    use crate::command::Command;
    use crate::milestone_tests::test_app;
    use crate::selection::{Selection, Selections};
    use crate::syntax::Language;

    const SAMPLE: &str = "# top\n[core]\nname = jed\n; semi\nport: 80\n";

    fn open(name: &str, text: &str) -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let path = root.join(name);
        fs::write(&path, text).unwrap();
        let mut app = test_app(&root, Buffer::open(&path).unwrap());
        app.test_start();
        app.test_plain_whitespace();
        (dir, app)
    }

    fn text(app: &App) -> String {
        app.active_buffer().unwrap().rope.to_string()
    }

    fn select(app: &mut App, ranges: &[(usize, usize)]) {
        let list = ranges
            .iter()
            .map(|&(a, b)| Selection::new(ByteIdx(a), ByteIdx(b)))
            .collect();
        app.active_mut().unwrap().1.selections = Selections::new(list, 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn extensions_open_as_ini_with_colours_and_status() {
        for name in ["x.conf", "x.config", "x.ini", "x.cfg"] {
            let (_d, mut app) = open(name, SAMPLE);
            assert_eq!(app.active_buffer().unwrap().syntax.language(), Language::Ini, "{name}");
            assert!(
                app.settle(|a| a.active_buffer().is_some_and(|b| b.syntax.tree().is_some()))
                    .await
            );
            let mut term = Terminal::new(TestBackend::new(100, 12)).unwrap();
            term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
            let buf = term.backend().buffer();
            let rows: Vec<String> = (0..12)
                .map(|y| (0..100).map(|x| buf[(x, y)].symbol()).collect())
                .collect();
            assert!(rows.iter().any(|r| r.contains("INI")), "{name}: status bar");
            let fg_of = |needle: &str| {
                let (y, row) = rows.iter().enumerate().find(|(_, r)| r.contains(needle)).unwrap();
                let x = row.find(needle).map(|i| row[..i].chars().count()).unwrap();
                buf[(x as u16, y as u16)].fg
            };
            let (comment, ty, prop) = (fg_of("# top"), fg_of("core"), fg_of("name"));
            assert!(
                comment != ty && ty != prop && comment != prop,
                "{name}: distinct colours"
            );
            assert_eq!(fg_of("; semi"), comment, "{name}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn comment_line_toggles_hash_and_uncomments_semicolon() {
        let (_d, mut app) = open("x.ini", SAMPLE);
        select(&mut app, &[(6, 6)]);
        app.test_execute(Command::CommentLine);
        assert_eq!(text(&app), "# top\n# [core]\nname = jed\n; semi\nport: 80\n");
        app.test_execute(Command::CommentLine);
        assert_eq!(text(&app), SAMPLE);
        // A `;` line uncomments by itself.
        let semi = SAMPLE.find("; semi").unwrap();
        select(&mut app, &[(semi, semi)]);
        app.test_execute(Command::CommentLine);
        assert_eq!(text(&app), "# top\n[core]\nname = jed\nsemi\nport: 80\n");
        app.test_execute(Command::Undo);
        // A `#` line and a `;` line, two selections: each uncomments.
        select(&mut app, &[(0, 2), (semi, semi + 1)]);
        app.test_execute(Command::CommentLine);
        assert_eq!(text(&app), "top\n[core]\nname = jed\nsemi\nport: 80\n");
        app.test_execute(Command::Undo);
        // `#` and `;` lines in one selection all count as commented.
        app.test_execute(Command::SelectAll);
        app.type_text("# a\n; b\n");
        select(&mut app, &[(0, 8)]);
        app.test_execute(Command::CommentLine);
        assert_eq!(text(&app), "a\nb\n");
        // Now plain: commented with `#`.
        app.test_execute(Command::CommentLine);
        assert_eq!(text(&app), "# a\n# b\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn comment_line_mixed_blank_and_indented_lines() {
        // Mixed: one plain line, so every non-blank line gets `# ` (a `;` line too); the blank
        // line stays blank.
        let (_d, mut app) = open("x.ini", "; a\n\nb = 1\n");
        select(&mut app, &[(0, 9)]);
        app.test_execute(Command::CommentLine);
        assert_eq!(text(&app), "# ; a\n\n# b = 1\n");
        // Now all commented: only the `#` comes off, the `;` stays.
        app.test_execute(Command::CommentLine);
        assert_eq!(text(&app), "; a\n\nb = 1\n");
        // Indented `;` lines (no space after one) with a blank line: all uncomment.
        app.test_execute(Command::SelectAll);
        app.type_text("  ;x\n\n  ; y\n");
        select(&mut app, &[(0, 12)]);
        app.test_execute(Command::CommentLine);
        assert_eq!(text(&app), "  x\n\n  y\n");
        // A `;` mid-line isn't a comment: the line is commented.
        app.test_execute(Command::SelectAll);
        app.type_text("k = v ; c");
        app.test_execute(Command::CommentLine);
        assert_eq!(text(&app), "# k = v ; c");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn semicolon_is_only_a_comment_in_ini() {
        // Python's token is `#` too, but a `;` line is code there: commented, not uncommented.
        let (_d, mut app) = open("x.py", ";x\n");
        app.test_execute(Command::CommentLine);
        assert_eq!(text(&app), "# ;x\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn quotes_and_square_brackets_close_nothing_indents() {
        let (_d, mut app) = open("x.ini", "");
        app.type_text("[");
        assert_eq!(text(&app), "[]");
        app.test_execute(Command::SelectAll);
        app.press(K::Backspace, M::NONE);
        app.type_text("k = \"");
        assert_eq!(text(&app), "k = \"\"");
        app.test_execute(Command::SelectAll);
        app.press(K::Backspace, M::NONE);
        app.type_text("k = '");
        assert_eq!(text(&app), "k = ''");
        app.test_execute(Command::SelectAll);
        app.press(K::Backspace, M::NONE);
        app.type_text("({");
        assert_eq!(text(&app), "({");
        // No auto-indent after a line: Enter after a section starts at column 0 (its `]`
        // overtyped).
        app.test_execute(Command::SelectAll);
        app.press(K::Backspace, M::NONE);
        app.type_text("[core]\nk = 1\n");
        assert_eq!(text(&app), "[core]\nk = 1\n");
    }
}

mod open_workspace_settings {
    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crossterm::event::{KeyCode as K, KeyModifiers as M};

    fn open_app(dir: &tempfile::TempDir) -> (App, std::path::PathBuf) {
        let root = crate::workspace::normalize(dir.path());
        let path = root.join("a.txt");
        std::fs::write(&path, "abc\n").unwrap();
        let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&path).unwrap());
        app.test_start();
        (app, root.join(crate::workspace::FILE_NAME))
    }

    fn opened(path: std::path::PathBuf) -> impl Fn(&App) -> bool {
        move |a| a.active_buffer().is_some_and(|b| b.path == path)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn creates_the_workspace_file_from_the_template_and_opens_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = open_app(&dir);
        assert!(!path.exists());
        // Through the palette, by its title.
        app.test_execute(Command::ShowCommands);
        app.type_text("Open Workspace Settings");
        app.press(K::Enter, M::NONE);
        assert!(app.settle(opened(path.clone())).await);
        let text = app.active_buffer().unwrap().rope.to_string();
        assert_eq!(text, crate::workspace::config::TEMPLATE);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }

    /// Cmd+Alt+, (Ctrl+Alt+, on Linux) through the platform's keymap.
    #[tokio::test(flavor = "multi_thread")]
    async fn cmd_alt_comma_opens_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = open_app(&dir);
        app.test_execute(Command::OpenWorkspaceSettings);
        assert!(app.settle(opened(path.clone())).await);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            crate::workspace::config::TEMPLATE
        );
    }

    /// Cmd+, (Ctrl+, on Linux) creates `settings.toml` in the config dir from the template.
    #[tokio::test(flavor = "multi_thread")]
    async fn cmd_comma_creates_and_opens_the_user_settings() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, ws) = open_app(&dir);
        let config_dir = dir.path().join("cfg");
        app.config_dir = config_dir.clone();
        let path = config_dir.join(crate::config::settings::FILE_NAME);
        app.test_execute(Command::OpenUserSettings);
        assert!(app.settle(opened(path.clone())).await);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            crate::config::settings::TEMPLATE
        );
        assert!(!ws.exists(), "Cmd+, is the user settings, not the workspace's");
    }

    /// Both commands are in the cheat sheet with their keys.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_cheat_sheet_lists_both_commands_with_keys() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _) = open_app(&dir);
        app.press(K::F(1), M::SHIFT);
        assert!(app.cheat_sheet.is_some());
        let mut term = Terminal::new(TestBackend::new(200, 60)).unwrap();
        term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
        let buf = term.backend().buffer();
        let screen: Vec<String> = (0..60)
            .map(|y| (0..200).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect();
        for cmd in [Command::OpenUserSettings, Command::OpenWorkspaceSettings] {
            let key = app.keymap.binding_for(cmd).unwrap().label();
            let title = crate::cheatsheet::short_title(cmd);
            let line = screen
                .iter()
                .find(|l| l.contains(&title))
                .unwrap_or_else(|| panic!("{title}: {screen:#?}"));
            let at = line.find(&title).unwrap();
            assert!(line[..at].trim_end().ends_with(&key), "{line}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn opens_an_existing_workspace_file_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = open_app(&dir);
        std::fs::write(&path, "[files]\nexclude = [\"x/\"]\n").unwrap();
        app.test_execute(Command::OpenWorkspaceSettings);
        assert!(app.settle(opened(path.clone())).await);
        assert_eq!(
            app.active_buffer().unwrap().rope.to_string(),
            "[files]\nexclude = [\"x/\"]\n"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[files]\nexclude = [\"x/\"]\n");
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_file_that_cant_be_created_is_an_error_and_opens_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = open_app(&dir);
        let root = path.parent().unwrap().to_path_buf();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::write(root.join("probe"), "").is_ok() {
            return; // running as root: permissions don't stop the write
        }
        app.test_execute(Command::OpenWorkspaceSettings);
        let settled = app
            .settle(|a| a.message.as_ref().is_some_and(|m| m.text.contains("Can't create")))
            .await;
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(settled);
        assert!(!path.exists());
        assert!(app.active_buffer().is_some_and(|b| b.path == root.join("a.txt")));
    }
}

/// settings-d: `Buffer::config_file` is set by path for the three config files, and follows a
/// Save As.
mod settings_schema {
    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::config::schema::ConfigFile;
    use crossterm::event::{KeyCode as K, KeyModifiers as M};

    fn make_app(dir: &tempfile::TempDir) -> (App, std::path::PathBuf, std::path::PathBuf) {
        let root = crate::workspace::normalize(dir.path());
        let config_dir = root.join("cfg");
        std::fs::create_dir_all(&config_dir).unwrap();
        let path = root.join("Cargo.toml");
        std::fs::write(&path, "[package]\n").unwrap();
        let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&path).unwrap());
        app.config_dir = config_dir.clone();
        app.test_start();
        (app, root, config_dir)
    }

    async fn open(app: &mut App, path: &std::path::Path) {
        app.test_open_file(path.to_path_buf());
        let want = path.to_path_buf();
        assert!(
            app.settle(move |a| a.active_buffer().is_some_and(|b| b.path == want))
                .await
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn buffers_are_flagged_by_path() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root, cfg) = make_app(&dir);
        assert_eq!(app.active_buffer().unwrap().config_file, None, "Cargo.toml");
        for (path, want) in [
            (cfg.join("settings.toml"), ConfigFile::Settings),
            (cfg.join("keybindings.toml"), ConfigFile::Keybindings),
            (root.join(".workspace"), ConfigFile::Workspace),
        ] {
            std::fs::write(&path, "\n").unwrap();
            open(&mut app, &path).await;
            assert_eq!(app.active_buffer().unwrap().config_file, Some(want), "{path:?}");
        }
        let elsewhere = root.join("settings.toml");
        std::fs::write(&elsewhere, "\n").unwrap();
        open(&mut app, &elsewhere).await;
        assert_eq!(app.active_buffer().unwrap().config_file, None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_open_commands_flag_their_buffers_and_save_as_clears_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root, cfg) = make_app(&dir);
        app.test_execute(Command::OpenWorkspaceSettings);
        let want = root.join(".workspace");
        assert!(
            app.settle(move |a| a.active_buffer().is_some_and(|b| b.path == want))
                .await
        );
        assert_eq!(app.active_buffer().unwrap().config_file, Some(ConfigFile::Workspace));
        app.test_execute(Command::OpenUserSettings);
        let want = cfg.join("settings.toml");
        assert!(
            app.settle(move |a| a.active_buffer().is_some_and(|b| b.path == want))
                .await
        );
        assert_eq!(app.active_buffer().unwrap().config_file, Some(ConfigFile::Settings));
        // Save As to another name clears the flag.
        app.test_execute(crate::command::Command::SaveAs);
        app.test_execute(Command::SelectAll);
        app.type_text("copy.toml");
        app.press(K::Enter, M::NONE);
        let want = root.join("copy.toml");
        assert!(
            app.settle(move |a| a.active_buffer().is_some_and(|b| b.path == want))
                .await
        );
        assert_eq!(app.active_buffer().unwrap().config_file, None);
    }

    /// An untitled buffer saved as the config dir's keybindings.toml becomes that file.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_untitled_saved_into_the_config_dir_is_flagged() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _root, cfg) = make_app(&dir);
        app.test_execute(crate::command::Command::NewUntitledFile);
        assert!(app.active_buffer().is_some_and(|b| b.is_untitled()));
        assert_eq!(app.active_buffer().unwrap().config_file, None, "untitled");
        app.test_execute(crate::command::Command::SaveAs);
        app.test_execute(Command::SelectAll);
        let want = cfg.join("keybindings.toml");
        app.type_text(want.to_str().unwrap());
        app.press(K::Enter, M::NONE);
        assert!(
            app.settle(move |a| a.active_buffer().is_some_and(|b| b.path == want && !b.is_untitled()))
                .await
        );
        assert_eq!(app.active_buffer().unwrap().config_file, Some(ConfigFile::Keybindings));
    }

    /// An explorer rename re-flags the open buffer: Cargo.toml renamed to .workspace is one.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_explorer_rename_reflags_the_buffer() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root, _cfg) = make_app(&dir);
        assert_eq!(app.active_buffer().unwrap().config_file, None);
        app.test_execute(Command::FocusExplorer);
        let from = root.join("Cargo.toml");
        assert!(app.settle(|a| a.explorer.find(&from).is_some()).await, "root listed");
        app.explorer.selected = Some(from.clone());
        app.press(K::F(2), M::NONE);
        for _ in 0.."Cargo.toml".len() {
            app.press(K::Backspace, M::NONE);
        }
        app.type_text(".workspace");
        app.press(K::Enter, M::NONE);
        let to = root.join(".workspace");
        assert!(
            app.settle(move |a| a.active_buffer().unwrap().path == to).await,
            "the buffer follows the rename"
        );
        assert_eq!(app.active_buffer().unwrap().config_file, Some(ConfigFile::Workspace));
    }
}

/// settings-e: the settings highlighting of `settings.toml` and `.workspace` (unknown keys and bad
/// values `invalid`), and none for any other TOML file.
mod settings_highlight {
    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crossterm::event::{KeyCode as K, KeyModifiers as M};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::Color;

    const TEXT: &str = "bogus = 1\n[settings]\ntab_width = \"wide\"\ninsert_spaces = true\n";

    fn make_app(dir: &tempfile::TempDir) -> (App, std::path::PathBuf, std::path::PathBuf) {
        let root = crate::workspace::normalize(dir.path());
        let config_dir = root.join("cfg");
        std::fs::create_dir_all(&config_dir).unwrap();
        let path = root.join("Cargo.toml");
        std::fs::write(&path, TEXT).unwrap();
        let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&path).unwrap());
        app.config_dir = config_dir.clone();
        app.test_start();
        (app, root, config_dir)
    }

    async fn open(app: &mut App, path: &std::path::Path) {
        app.test_open_file(path.to_path_buf());
        let want = path.to_path_buf();
        assert!(
            app.settle(move |a| a.active_buffer().is_some_and(|b| b.path == want))
                .await
        );
        assert!(app.settle(|a| a.active_buffer().unwrap().syntax.tree().is_some()).await);
    }

    /// The foreground of the first `n` cells of buffer line `line`.
    fn fgs(app: &mut App, line: u16, n: u16) -> Vec<Color> {
        let mut term = Terminal::new(TestBackend::new(80, 12)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        let text = app.hits.groups[0].text;
        (0..n)
            .map(|x| term.backend().buffer()[(text.x + x, text.y + line)].fg)
            .collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn config_files_mark_what_the_schema_rejects() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root, cfg) = make_app(&dir);
        let invalid = app.theme.get("invalid").fg.unwrap();
        let property = app.theme.get("property").fg.unwrap();
        // Cargo.toml: plain TOML colours.
        assert!(app.settle(|a| a.active_buffer().unwrap().syntax.tree().is_some()).await);
        assert_eq!(fgs(&mut app, 0, 5), vec![property; 5]);
        assert_ne!(fgs(&mut app, 2, 20)[12], invalid);
        for path in [cfg.join("settings.toml"), root.join(".workspace")] {
            std::fs::write(&path, TEXT).unwrap();
            open(&mut app, &path).await;
            assert_eq!(fgs(&mut app, 0, 5), vec![invalid; 5], "{path:?}: the unknown key");
            let value = fgs(&mut app, 2, 20);
            assert_eq!(value[0], property, "a known key");
            assert_eq!(value[12], invalid, "the bad value");
            assert!(!fgs(&mut app, 1, 10).contains(&invalid), "a known table header");
            let valid = fgs(&mut app, 3, 20);
            assert_eq!(valid[0], property, "a known key");
            assert!(!valid[..20].contains(&invalid), "a valid row: {valid:?}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn save_as_recolours() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root, _cfg) = make_app(&dir);
        let invalid = app.theme.get("invalid").fg.unwrap();
        assert!(app.settle(|a| a.active_buffer().unwrap().syntax.tree().is_some()).await);
        assert_ne!(fgs(&mut app, 0, 1)[0], invalid);
        app.test_execute(crate::command::Command::SaveAs);
        app.press_bound(Command::SelectAll);
        app.type_text(".workspace");
        app.press(K::Enter, M::NONE);
        let want = root.join(".workspace");
        assert!(
            app.settle(move |a| a.active_buffer().is_some_and(|b| b.path == want))
                .await
        );
        assert!(app.settle(|a| a.active_buffer().unwrap().syntax.tree().is_some()).await);
        assert_eq!(fgs(&mut app, 0, 1)[0], invalid);
    }
}

/// Settings files (settings-f): completion without a server in `settings.toml`, `.workspace` and
/// `keybindings.toml` (keys and values from the schema, `[[binding]]`'s keys, command and
/// context names), inserted at every cursor; Ctrl+Space and quick suggestions; never in a
/// `Cargo.toml`. This is the task's done-when for completion, driven by real keys.
mod settings_completion {
    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::buffer::pos::ByteIdx;
    use crate::command::Command;
    use crate::selection::{Selection, Selections};
    use crossterm::event::{KeyCode as K, KeyModifiers as M};
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    struct Env {
        app: App,
        root: PathBuf,
        cfg: PathBuf,
        _dir: tempfile::TempDir,
    }

    fn make_env() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let cfg = root.join("cfg");
        std::fs::create_dir_all(&cfg).unwrap();
        let path = root.join("plain.txt");
        std::fs::write(&path, "").unwrap();
        let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&path).unwrap());
        app.config_dir = cfg.clone();
        app.test_start();
        // These are about the config files; words would be offered in other files.
        app.settings.word_based_suggestions = false;
        Env {
            app,
            root,
            cfg,
            _dir: dir,
        }
    }

    /// Writes `marked` to `path` (each `|` removed), opens it and puts a cursor at each `|`.
    async fn open(app: &mut App, path: &Path, marked: &str) {
        let at: Vec<usize> = marked.match_indices('|').enumerate().map(|(i, (p, _))| p - i).collect();
        std::fs::write(path, marked.replace('|', "")).unwrap();
        app.test_open(Buffer::open(path).unwrap());
        let (buf, view) = app.active_mut().unwrap();
        assert_eq!(buf.rope.to_string(), marked.replace('|', ""), "the file as written");
        let list = at.iter().map(|&p| Selection::cursor(ByteIdx(p))).collect();
        view.selections = Selections::new(list, 0);
    }

    fn labels(app: &App) -> Vec<String> {
        app.completion.popup.as_ref().map_or_else(Vec::new, |p| {
            p.shown.iter().map(|&i| p.items[i].label.clone()).collect()
        })
    }

    fn text(app: &App) -> String {
        app.active_buffer().unwrap().rope.to_string()
    }

    fn ctrl_space(app: &mut App) {
        app.test_execute(Command::TriggerSuggest);
    }

    fn quick(app: &mut App) {
        app.pump();
        app.test_completion_tick(Instant::now() + crate::completion::QUICK_DELAY);
    }

    fn message(app: &App) -> Option<String> {
        app.message.as_ref().map(|m| m.text.clone())
    }

    fn put_cursor(app: &mut App, at: usize) {
        let (_, view) = app.active_mut().unwrap();
        view.selections = Selections::single(Selection::cursor(ByteIdx(at)));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn values_insert_at_every_cursor() {
        let mut e = make_env();
        for path in [e.cfg.join("settings.toml"), e.root.join(".workspace")] {
            let line = "render_whitespace = |\n";
            open(&mut e.app, &path, &format!("[settings]\n{line}{line}{line}")).await;
            let app = &mut e.app;
            ctrl_space(app);
            let got = labels(app);
            for want in ["\"none\"", "\"all\""] {
                assert!(got.iter().any(|l| l == want), "{path:?}: {got:?}");
            }
            // Filtered by what is typed, then inserted at the three cursors.
            app.type_text("\"al");
            assert_eq!(labels(app)[0], "\"all\"");
            app.press(K::Tab, M::NONE);
            let one = "render_whitespace = \"all\"\n";
            assert_eq!(text(app), format!("[settings]\n{one}{one}{one}"), "{path:?}");
            assert!(app.completion.popup.is_none());
        }
        // Booleans and powers of two.
        let path = e.cfg.join("settings.toml");
        open(
            &mut e.app,
            &path,
            "[settings]\ncursor_blinking = |\nhex_bytes_per_line = ",
        )
        .await;
        ctrl_space(&mut e.app);
        assert_eq!(labels(&e.app), ["true", "false"]);
        e.app.press(K::Esc, M::NONE);
        let end = text(&e.app).len();
        put_cursor(&mut e.app, end);
        ctrl_space(&mut e.app);
        assert_eq!(labels(&e.app), ["1", "2", "4", "8", "16", "32", "64"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn quick_suggestions_offer_keys() {
        let mut e = make_env();
        let path = e.root.join(".workspace");
        open(&mut e.app, &path, "[tasks.build]\nco|\n").await;
        e.app.type_text("m");
        assert!(e.app.completion.quick.is_some());
        quick(&mut e.app);
        let got = labels(&e.app);
        assert!(
            got.contains(&"command".to_string()) && !got.contains(&"tab_width".to_string()),
            "{got:?}"
        );
        e.app.press(K::Tab, M::NONE);
        assert_eq!(text(&e.app), "[tasks.build]\ncommand = \n");
        // A comment line offers nothing.
        open(&mut e.app, &path, "[settings]\n# ren|\n").await;
        ctrl_space(&mut e.app);
        assert_eq!(message(&e.app).as_deref(), Some("No suggestions."));
        // `quick_suggestions` off: nothing on typing, Ctrl+Space works.
        e.app.settings.quick_suggestions = false;
        open(&mut e.app, &path, "[settings]\nren|\n").await;
        e.app.type_text("d");
        assert!(e.app.completion.quick.is_none());
        ctrl_space(&mut e.app);
        assert!(labels(&e.app).contains(&"render_whitespace".to_string()));
        e.app.press(K::Esc, M::NONE);
        // A finished value offers nothing.
        open(&mut e.app, &path, "[settings]\nrender_whitespace = \"all\"|\n").await;
        ctrl_space(&mut e.app);
        assert!(labels(&e.app).is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn keybindings_offer_keys_commands_and_contexts() {
        let mut e = make_env();
        let path = e.cfg.join("keybindings.toml");
        let name = Command::Undo.name();
        let head = name.split('.').next().unwrap().to_string();
        open(&mut e.app, &path, "[[binding]]\n|").await;
        ctrl_space(&mut e.app);
        assert_eq!(labels(&e.app), ["key", "command", "context"]);
        e.app.press(K::Esc, M::NONE);
        // `command = "` as typed (the editor may close the quote): the names; `.` and `-` typed
        // into the filter don't close the list.
        e.app.type_text("command = \"");
        quick(&mut e.app);
        assert!(labels(&e.app).contains(&name), "{}", labels(&e.app).len());
        e.app.type_text(&format!("{head}."));
        assert!(!labels(&e.app).is_empty(), "the list stays open past the dot");
        let rest = name[head.len() + 1..].to_string();
        e.app.type_text(&rest);
        assert_eq!(labels(&e.app)[0], name);
        e.app.press(K::Tab, M::NONE);
        let t = text(&e.app);
        assert!(
            t == format!("[[binding]]\ncommand = \"{name}\"\n") || t == format!("[[binding]]\ncommand = \"{name}\""),
            "{t:?}"
        );
        // With a closing quote after the cursor it stays single.
        open(&mut e.app, &path, &format!("[[binding]]\ncommand = \"{head}.|\"\n")).await;
        ctrl_space(&mut e.app);
        e.app.type_text(&rest);
        e.app.press(K::Tab, M::NONE);
        assert_eq!(text(&e.app), format!("[[binding]]\ncommand = \"{name}\"\n"));
        // Contexts and key pieces.
        open(&mut e.app, &path, "[[binding]]\ncontext = \"|\"\n").await;
        ctrl_space(&mut e.app);
        assert!(labels(&e.app).contains(&"editor".to_string()));
        e.app.press(K::Esc, M::NONE);
        open(&mut e.app, &path, "[[binding]]\nkey = \"ctrl+|\"\n").await;
        ctrl_space(&mut e.app);
        let got = labels(&e.app);
        assert!(
            got.contains(&"shift+".to_string()) && got.contains(&"enter".to_string()),
            "{got:?}"
        );
        assert!(!got.contains(&name));
        e.app.press(K::Esc, M::NONE);
        // The name goes in at every cursor.
        let two = "[[binding]]\ncommand = \"|\"\n[[binding]]\ncommand = \"|\"\n";
        open(&mut e.app, &path, two).await;
        ctrl_space(&mut e.app);
        e.app.type_text(&name);
        e.app.press(K::Tab, M::NONE);
        let want = format!("command = \"{name}\"");
        assert_eq!(text(&e.app).matches(&want).count(), 2, "{}", text(&e.app));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn other_files_get_nothing() {
        let mut e = make_env();
        let path = e.root.join("Cargo.toml");
        open(&mut e.app, &path, "[settings]\nrender_whitespace = |\n").await;
        ctrl_space(&mut e.app);
        assert_eq!(message(&e.app).as_deref(), Some("No suggestions."));
        assert!(e.app.completion.popup.is_none());
        e.app.type_text("a");
        assert!(e.app.completion.quick.is_none());
        // Save As a config file turns it on.
        e.app.test_execute(Command::SaveAs);
        e.app.press_bound(Command::SelectAll);
        e.app.type_text(".workspace");
        e.app.press(K::Enter, M::NONE);
        let want = e.root.join(".workspace");
        assert!(
            e.app
                .settle(move |a| a.active_buffer().is_some_and(|b| b.path == want))
                .await
        );
        e.app.press(K::Backspace, M::NONE);
        ctrl_space(&mut e.app);
        assert!(labels(&e.app).iter().any(|l| l == "\"all\""), "{:?}", labels(&e.app));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_typed_quote_opens_values_and_save_as_away_stops() {
        let mut e = make_env();
        let path = e.root.join(".workspace");
        open(&mut e.app, &path, "[settings]\nrender_whitespace = |\n").await;
        e.app.type_text("\"");
        assert!(e.app.completion.quick.is_some());
        quick(&mut e.app);
        assert!(labels(&e.app).iter().any(|l| l == "\"all\""), "{:?}", labels(&e.app));
        e.app.type_text("al");
        e.app.press(K::Tab, M::NONE);
        assert_eq!(text(&e.app), "[settings]\nrender_whitespace = \"all\"\n");
        // Saved as another name: a plain TOML file, no completion.
        e.app.test_execute(Command::SaveAs);
        e.app.press_bound(Command::SelectAll);
        e.app.type_text("other.toml");
        e.app.press(K::Enter, M::NONE);
        let want = e.root.join("other.toml");
        assert!(
            e.app
                .settle(move |a| a.active_buffer().is_some_and(|b| b.path == want))
                .await
        );
        assert!(e.app.active_buffer().unwrap().config_file.is_none());
        put_cursor(&mut e.app, "[settings]\nrender_whitespace = ".len());
        ctrl_space(&mut e.app);
        assert_eq!(message(&e.app).as_deref(), Some("No suggestions."));
        e.app.type_text("\"");
        assert!(e.app.completion.quick.is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cargo_toml_with_binding_lines_gets_nothing() {
        let mut e = make_env();
        let path = e.root.join("Cargo.toml");
        open(&mut e.app, &path, "[[binding]]\ncommand = \"|\"\n").await;
        ctrl_space(&mut e.app);
        assert_eq!(message(&e.app).as_deref(), Some("No suggestions."));
        e.app.type_text("e");
        assert!(e.app.completion.quick.is_none());
        open(&mut e.app, &path, "[[binding]]\n|\n").await;
        e.app.type_text("[");
        assert!(e.app.completion.quick.is_none());
        assert!(e.app.completion.popup.is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn key_pieces_insert_at_every_cursor() {
        let mut e = make_env();
        let path = e.cfg.join("keybindings.toml");
        let marked = "[[binding]]\nkey = \"ctrl+|\"\n[[binding]]\n  key = \"alt+|\"\n";
        open(&mut e.app, &path, marked).await;
        ctrl_space(&mut e.app);
        e.app.type_text("ente");
        assert_eq!(labels(&e.app)[0], "enter");
        e.app.press(K::Tab, M::NONE);
        assert_eq!(
            text(&e.app),
            "[[binding]]\nkey = \"ctrl+enter\"\n[[binding]]\n  key = \"alt+enter\"\n"
        );
        // A modifier goes in without a closing quote, at both cursors; then the table headers.
        let marked = "[[binding]]\nkey = \"|\n[[binding]]\nkey = \"|\n";
        open(&mut e.app, &path, marked).await;
        ctrl_space(&mut e.app);
        e.app.type_text("shi");
        e.app.press(K::Tab, M::NONE);
        assert_eq!(
            text(&e.app),
            "[[binding]]\nkey = \"shift+\n[[binding]]\nkey = \"shift+\n"
        );
        open(&mut e.app, &path, "[[binding]]\nkey = \"a\"\n|\n").await;
        e.app.type_text("[");
        quick(&mut e.app);
        assert_eq!(labels(&e.app), ["[binding]]"]);
        e.app.press(K::Tab, M::NONE);
        assert_eq!(text(&e.app), "[[binding]]\nkey = \"a\"\n[[binding]]\n");
        // In settings.toml a table name, the auto-closed `]` replaced.
        open(&mut e.app, &e.cfg.join("settings.toml"), "|\n").await;
        e.app.type_text("[");
        quick(&mut e.app);
        e.app.type_text("sett");
        assert_eq!(labels(&e.app)[0], "settings");
        e.app.press(K::Tab, M::NONE);
        assert_eq!(text(&e.app), "[settings]\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn comment_lines_offer_nothing() {
        let mut e = make_env();
        let files = [
            (e.cfg.join("settings.toml"), "[settings]\n"),
            (e.root.join(".workspace"), "[settings]\n"),
            (e.cfg.join("keybindings.toml"), "[[binding]]\n"),
        ];
        for (path, head) in files {
            for line in ["# ren|", "#render_whitespace|", "  # command = \"|", "#[|"] {
                open(&mut e.app, &path, &format!("{head}{line}\n")).await;
                let before = text(&e.app);
                ctrl_space(&mut e.app);
                assert!(
                    e.app.completion.popup.is_none(),
                    "{path:?} {line:?}: {:?}",
                    labels(&e.app)
                );
                assert_eq!(message(&e.app).as_deref(), Some("No suggestions."), "{path:?} {line:?}");
                // A keystroke there: the quick-suggestion timer fires and opens nothing.
                e.app.type_text("e");
                quick(&mut e.app);
                assert!(
                    e.app.completion.popup.is_none(),
                    "{path:?} {line:?}: {:?}",
                    labels(&e.app)
                );
                assert!(text(&e.app).len() == before.len() + 1, "{path:?} {line:?}");
            }
        }
    }
}

mod title_bar {
    use std::fs;

    use crossterm::event::{MouseButton, MouseEventKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::workspace::Workspace;
    use crate::workspace::trust::TrustStore;

    fn open_app(dir: &tempfile::TempDir, config: &str) -> App {
        let base = crate::workspace::normalize(dir.path());
        let root = base.join("ws");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(".workspace"), config).unwrap();
        let path = root.join("a.txt");
        fs::write(&path, "ab\n").unwrap();
        let ws = Workspace::load(root);
        let trust = TrustStore::load(base.join("trust.toml"));
        let initial = crate::app::InitialFile {
            buffer: Buffer::open(&path).unwrap(),
            goto: None,
        };
        let mut app = App::new(ws, trust, Some(initial), true);
        app.test_start();
        app
    }

    fn draw(app: &mut App) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(80, 20)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    fn row(term: &Terminal<TestBackend>, y: u16) -> String {
        let buf = term.backend().buffer();
        (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn off_by_default_and_on_draws_the_title_and_buttons() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open_app(&dir, "");
        let term = draw(&mut app);
        assert!(!row(&term, 0).contains("jed "));
        assert!(app.hits.regions.title.is_none());

        let dir = tempfile::tempdir().unwrap();
        let mut app = open_app(
            &dir,
            "[window]\ntitle_bar = true\n[[window.buttons]]\ncommand = \"file.save\"\nlabel = \"S\"\n\
             [[window.buttons]]\ncommand = \"file.save\"\n",
        );
        let term = draw(&mut app);
        let top = row(&term, 0);
        assert!(top.starts_with(" J\u{1d49}\u{1d48} "), "{top:?}");
        // The row is cut to fit 80 columns (a long macOS temp path loses its tail), so check the text itself.
        assert!(
            app.identity
                .title_text()
                .contains(&app.workspace.root.file_name().unwrap().to_string_lossy().to_string())
        );
        assert!(
            top.ends_with(&format!(
                " S   {} ",
                crate::command::Command::from_name("file.save").unwrap().title()
            )),
            "{top:?}"
        );
        assert_eq!(
            term.backend().buffer()[(0, 0)].bg,
            app.theme.get("titleBar").bg.unwrap()
        );
        // The other bars are one row lower: the status bar is still the last row.
        assert_eq!(app.hits.regions.status.y, 19);
        assert_eq!(app.hits.regions.activity.y, 1);
        assert_eq!(app.hits.title_buttons.len(), 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn title_bar_greys_while_the_window_is_unfocused() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open_app(&dir, "[window]\ntitle_bar = true\n");
        let bg = |app: &mut App| draw(app).backend().buffer()[(0, 0)].bg;
        assert_eq!(bg(&mut app), app.theme.get("titleBar").bg.unwrap());
        app.test_focus_lost();
        assert!(!app.window_focused);
        assert_eq!(bg(&mut app), app.theme.get("titleBar.inactive").bg.unwrap());
        app.test_focus_gained();
        assert_eq!(bg(&mut app), app.theme.get("titleBar").bg.unwrap());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn title_override_and_click_run_the_command() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open_app(
            &dir,
            "[window]\ntitle = \"api\"\ntitle_bar = true\n[[window.buttons]]\ncommand = \"view.toggleSidebar\"\nlabel = \"E\"\n",
        );
        let term = draw(&mut app);
        assert!(row(&term, 0).starts_with(" J\u{1d49}\u{1d48} api"));
        let before = app.ui.side_visible;
        let (rect, i) = app.hits.title_buttons[0];
        assert_eq!(i, 0);
        app.mouse(MouseEventKind::Down(MouseButton::Left), rect.x, 0);
        app.mouse(MouseEventKind::Up(MouseButton::Left), rect.x, 0);
        assert_ne!(app.ui.side_visible, before);
    }
}

mod task_environments {
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::command::Command;
    use crate::milestone12_tests::{dirs, open_app, settle_ended};

    const TOML: &str = r#"
[tasks.build]
command = "echo build {{PROFILE}} end"

[environments.Debug]
PROFILE = "dbg"

[environments.Release]
PROFILE = "--release"
"#;

    fn status_row(app: &mut crate::app::App) -> String {
        let mut term = Terminal::new(TestBackend::new(100, 20)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        let buf = term.backend().buffer();
        (0..buf.area.width).map(|x| buf[(x, 19)].symbol().to_string()).collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn pick_an_environment_and_run_a_task_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = dirs(&dir);
        let mut app = open_app(&root, &state, Some(TOML));

        // None selected: the run is refused and says why.
        assert_eq!(app.run_task("build"), None);
        let msg = app.message.as_ref().unwrap().text.clone();
        assert!(
            msg.contains("{{PROFILE}}") && msg.contains("no environment selected"),
            "{msg}"
        );
        assert!(status_row(&mut app).trim_end().ends_with("Env: none"));

        // The status bar item opens the picker; the rows are (none) then the environments.
        let r = app.hits.status_environment.expect("the item is clickable");
        app.mouse(MouseEventKind::Down(MouseButton::Left), r.x, r.y);
        app.mouse(MouseEventKind::Up(MouseButton::Left), r.x, r.y);
        let labels: Vec<_> = app
            .palette
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .map(|r| r.label.clone())
            .collect();
        assert_eq!(labels, ["(none)", "Debug", "Release"]);
        app.type_text("rel");
        app.press(KeyCode::Enter, KeyModifiers::NONE);
        assert!(app.palette.is_none());
        assert_eq!(app.environment.as_deref(), Some("Release"));
        assert!(status_row(&mut app).trim_end().ends_with("Env: Release"));

        let id = app.run_task("build").unwrap();
        assert!(settle_ended(&mut app, id).await);
        let out = app.tasks.get(id).unwrap().screen().screen().contents();
        assert!(out.starts_with("build --release end\n"), "{out}");

        // The session keeps it.
        assert_eq!(app.session_snapshot().environment.as_deref(), Some("Release"));

        // Back to none through the command and the picker's first row.
        app.test_execute(Command::SelectEnvironment);
        app.press(KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(app.environment, None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_name_the_environment_lacks_stops_the_run() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = dirs(&dir);
        let mut app = open_app(
            &root,
            &state,
            Some("[tasks.t]\ncommand = \"echo {{NOPE}}\"\n[environments.A]\nX = \"1\"\n"),
        );
        app.select_environment(Some("A".into()));
        assert_eq!(app.run_task("t"), None);
        assert!(app.tasks.runs().is_empty());
        let msg = app.message.as_ref().unwrap().text.clone();
        assert!(
            msg.contains("{{NOPE}}") && msg.contains("not set in environment 'A'"),
            "{msg}"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn no_environments_no_status_item_and_a_hint() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state) = dirs(&dir);
        let mut app = open_app(&root, &state, None);
        assert!(!status_row(&mut app).contains("Env:"));
        assert!(app.hits.status_environment.is_none());
        app.test_execute(Command::SelectEnvironment);
        assert!(app.palette.is_none());
        assert!(app.message.as_ref().unwrap().text.contains("[environments."));
    }
}

/// `tabs_at_bottom`: the group's tab bar is drawn on the group's last row, the editor above it.
mod tabs_at_bottom {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::buffer::Buffer;

    #[tokio::test(flavor = "multi_thread")]
    async fn tab_bar_docks_at_the_bottom_of_the_group() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let path = root.join("a.txt");
        std::fs::write(&path, "hello\n").unwrap();
        let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&path).unwrap());
        app.test_start();
        let draw = |app: &mut crate::app::App| {
            let mut term = Terminal::new(TestBackend::new(80, 12)).unwrap();
            term.draw(|f| crate::ui::render(f, app)).unwrap();
            app.hits.group(app.groups.active).unwrap().clone()
        };
        let top = draw(&mut app);
        assert_eq!(top.tab_bar.y, 0);
        assert_eq!(top.editor.y, 1);

        app.settings.tabs_at_bottom = true;
        let bottom = draw(&mut app);
        assert_eq!(bottom.editor.y, 0);
        assert_eq!(bottom.tab_bar.y, bottom.editor.y + bottom.editor.height);
        assert_eq!(bottom.tab_bar.height, 1);
    }
}

mod reopen_closed_tab {
    use std::path::{Path, PathBuf};

    use crossterm::event::{KeyCode as K, KeyModifiers as M};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::command::Command;

    fn write(root: &Path, name: &str, text: &str) -> PathBuf {
        let p = root.join(name);
        std::fs::write(&p, text).unwrap();
        p
    }

    fn lines() -> String {
        (0..100).map(|i| format!("line {i}\n")).collect()
    }

    /// An app on `a.txt`, with `b.txt` and `c.txt` opened too (c active).
    async fn app3(root: &Path) -> App {
        let a = write(root, "a.txt", &lines());
        let b = write(root, "b.txt", &lines());
        let c = write(root, "c.txt", &lines());
        let mut app = crate::milestone_tests::test_app(root, Buffer::open(&a).unwrap());
        app.test_start();
        for p in [b, c] {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            app.test_open_file(p);
            assert!(app.settle(|a| active_name(a) == name).await);
        }
        app
    }

    fn draw(app: &mut App) {
        let mut term = Terminal::new(TestBackend::new(80, 12)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
    }

    fn open_names(app: &App) -> Vec<String> {
        app.group()
            .tabs
            .iter()
            .filter_map(|t| t.text())
            .filter_map(|t| app.buffers.get(t.buffer))
            .map(|b| b.name().to_string())
            .collect()
    }

    fn active_name(app: &App) -> String {
        match app.group().active_tab() {
            Some(t) => app.buffers.get(t.buffer).unwrap().name().to_string(),
            None => String::new(),
        }
    }

    fn message(app: &App) -> String {
        app.message.as_ref().map(|m| m.text.clone()).unwrap_or_default()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn close_then_reopen_restores_file_cursor_and_scroll() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let mut app = app3(&root).await;
        draw(&mut app);
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        draw(&mut app);
        let (head, top) = {
            let t = app.group().active_tab().unwrap();
            (t.view.selections.primary().head, t.view.top_line())
        };
        assert!(top > 0);
        app.test_execute(Command::CloseTab);
        assert_eq!(open_names(&app), ["a.txt", "b.txt"]);
        // Cmd+Shift+T (Ctrl+Shift+T on Linux).
        app.test_execute(Command::ReopenClosedTab);
        assert!(app.settle(|a| open_names(a).len() == 3).await);
        assert_eq!(active_name(&app), "c.txt");
        let t = app.group().active_tab().unwrap();
        assert_eq!(t.view.selections.primary().head, head);
        assert_eq!(t.view.top_line(), top);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reopens_newest_first_and_skips_deleted_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let mut app = app3(&root).await;
        app.test_execute(Command::CloseTab); // c
        app.test_execute(Command::CloseTab); // b
        app.test_execute(Command::CloseTab); // a
        assert_eq!(app.closed.len(), 3);
        // The newest is a; b (gone) is skipped when it comes up.
        std::fs::remove_file(root.join("b.txt")).unwrap();
        app.test_execute(Command::ReopenClosedTab);
        assert!(app.settle(|a| open_names(a) == ["a.txt"]).await);
        app.test_execute(Command::ReopenClosedTab);
        assert!(app.settle(|a| open_names(a) == ["a.txt", "c.txt"]).await);
        assert_eq!(app.closed.len(), 0);
        app.test_execute(Command::ReopenClosedTab);
        assert_eq!(message(&app), "No closed editors to reopen");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn empty_stack_notifies() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let a = write(&root, "a.txt", "x\n");
        let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&a).unwrap());
        app.test_start();
        app.test_execute(Command::ReopenClosedTab);
        assert_eq!(message(&app), "No closed editors to reopen");
        assert_eq!(open_names(&app), ["a.txt"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn closing_through_the_save_prompt_is_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let mut app = app3(&root).await;
        app.type_text("zz");
        app.test_execute(Command::CloseTab);
        assert!(matches!(app.prompt, Some(crate::app::Prompt::SaveBeforeClose { .. })));
        assert_eq!(app.closed.len(), 0);
        // Discard.
        app.press(K::Char('d'), M::NONE);
        assert_eq!(open_names(&app), ["a.txt", "b.txt"]);
        assert_eq!(app.closed.len(), 1);
        app.test_execute(Command::ReopenClosedTab);
        assert!(app.settle(|a| open_names(a).len() == 3).await);
        // From disk: the discarded edit is gone.
        let t = app.group().active_tab().unwrap();
        assert!(!app.buffers.get(t.buffer).unwrap().rope.to_string().contains("zz"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn untitled_tabs_are_not_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let a = write(&root, "a.txt", "x\n");
        let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&a).unwrap());
        app.test_start();
        app.test_execute(Command::NewUntitledFile);
        app.test_execute(Command::CloseTab);
        assert_eq!(app.closed.len(), 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_open_file_is_only_activated() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let mut app = app3(&root).await;
        app.test_execute(Command::CloseTab); // c
        app.test_open_file(root.join("c.txt"));
        assert!(app.settle(|a| open_names(a).len() == 3).await);
        app.test_execute(Command::ReopenClosedTab);
        assert_eq!(open_names(&app), ["a.txt", "b.txt", "c.txt"]);
        assert_eq!(active_name(&app), "c.txt");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn palette_command_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let mut app = app3(&root).await;
        app.test_execute(Command::CloseTab);
        app.test_execute(Command::ShowCommands);
        app.type_text("Reopen Closed Editor");
        let p = app.palette.as_ref().unwrap();
        assert_eq!(p.rows[p.selected].label, "View: Reopen Closed Editor");
        app.press(K::Enter, M::NONE);
        assert!(app.settle(|a| open_names(a).len() == 3).await);
        assert_eq!(active_name(&app), "c.txt");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn closing_a_file_twice_keeps_one_entry_and_the_newest_place() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let mut app = app3(&root).await;
        app.test_execute(Command::CloseTab); // c
        app.test_open_file(root.join("c.txt"));
        assert!(app.settle(|a| active_name(a) == "c.txt").await);
        app.press(K::Down, M::NONE);
        app.press(K::Down, M::NONE);
        let head = app.group().active_tab().unwrap().view.selections.primary().head;
        app.test_execute(Command::CloseTab); // c again
        assert_eq!(app.closed.len(), 1);
        app.test_execute(Command::ReopenClosedTab);
        assert!(app.settle(|a| open_names(a).len() == 3).await);
        let t = app.group().active_tab().unwrap();
        assert_eq!(t.view.selections.primary().head, head);
        assert_eq!(app.closed.len(), 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn hex_tabs_are_not_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let a = write(&root, "a.txt", "x\n");
        let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&a).unwrap());
        let bytes = vec![0x7f, b'E', b'L', b'F', 0, 1, 2, 3];
        let bin = root.join("x.bin");
        std::fs::write(&bin, &bytes).unwrap();
        app.open_initial_hex(bin, crate::hex::HexDoc::new(bytes));
        app.test_start();
        assert!(matches!(
            app.group().tabs[app.group().active],
            crate::group::Tab::Hex(_)
        ));
        let n = app.group().tabs.len();
        app.test_execute(Command::CloseTab);
        assert_eq!(app.group().tabs.len(), n - 1);
        assert_eq!(app.closed.len(), 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reopens_in_its_group_when_it_still_exists() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let mut app = app3(&root).await;
        app.test_execute(Command::SplitRight);
        let other = app.groups.active;
        // A second tab, so the right group survives closing it.
        write(&root, "d.txt", &lines());
        app.test_open_file(root.join("d.txt"));
        assert!(app.settle(|a| active_name(a) == "d.txt").await);
        app.test_execute(Command::CloseTab);
        assert_eq!(app.closed.len(), 1);
        app.test_execute(Command::FocusGroup(1));
        assert_ne!(app.groups.active, other);
        app.test_execute(Command::ReopenClosedTab);
        assert!(app.settle(|a| active_name(a) == "d.txt").await);
        assert_eq!(app.groups.active, other);
        assert_eq!(open_names(&app), ["c.txt", "d.txt"]);
    }
}

/// More line commands: delete line, select line, join lines, insert line below / above, each at
/// every selection and one undo step.
mod more_line_commands {
    use std::time::{Duration, Instant};

    use crossterm::event::{KeyCode as K, KeyModifiers as M};

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::buffer::pos::ByteIdx;
    use crate::command::Command;
    use crate::config::keymap::{Keymap, Platform};
    use crate::milestone_tests::test_app;
    use crate::pairs::tests::show;
    use crate::selection::{Selection, Selections};

    /// The app on `marked`'s text (`|` cursors, `«…»` selections).
    fn open(dir: &tempfile::TempDir, marked: &str) -> App {
        let (mut text, mut list, mut anchor) = (String::new(), Vec::new(), None);
        for c in marked.chars() {
            match c {
                '|' => list.push(Selection::cursor(ByteIdx(text.len()))),
                '«' => anchor = Some(text.len()),
                '»' => list.push(Selection::new(ByteIdx(anchor.take().unwrap()), ByteIdx(text.len()))),
                c => text.push(c),
            }
        }
        let mut app = test_app(dir.path(), Buffer::from_str(&text));
        app.active_mut().unwrap().1.selections = Selections::new(list, 0);
        app
    }

    fn shown(app: &mut App) -> String {
        let (buf, view) = app.active_mut().unwrap();
        show(buf, view)
    }

    fn text(app: &App) -> String {
        app.active_buffer().unwrap().rope.to_string()
    }

    fn undo(app: &mut App) {
        app.test_execute(Command::Undo);
    }

    fn delete_line(app: &mut App) {
        app.test_execute(Command::DeleteLine);
    }

    #[test]
    fn delete_line_removes_the_lines_and_keeps_the_column() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "one\nt|wo\nthree\nfour\n");
        delete_line(&mut app);
        assert_eq!(shown(&mut app), "one\nt|hree\nfour\n");
        // Two cursors on one line and neighbouring lines make one block; another block below.
        let mut app = open(&dir, "a|a\nb|b|b\nc|c\nd\ne|e\nf\n");
        delete_line(&mut app);
        assert_eq!(shown(&mut app), "d|\nf|\n");
        // A selection over lines deletes each line it touches.
        let mut app = open(&dir, "a\n«b\nc»\nd\n");
        delete_line(&mut app);
        assert_eq!(shown(&mut app), "a\nd|\n");
    }

    #[test]
    fn delete_last_line_takes_the_break_before_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "abc\nde|f");
        delete_line(&mut app);
        assert_eq!(shown(&mut app), "ab|c");
        let mut app = open(&dir, "only|");
        delete_line(&mut app);
        assert_eq!(shown(&mut app), "|");
    }

    #[test]
    fn delete_line_is_one_undo_step_and_leaves_read_only_alone() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "a|\nb|\nc\n");
        delete_line(&mut app);
        assert_eq!(text(&app), "c\n");
        undo(&mut app);
        assert_eq!(shown(&mut app), "a|\nb|\nc\n");
        let mut app = open(&dir, "a|\nb\n");
        app.active_mut().unwrap().0.read_only = Some("test".into());
        delete_line(&mut app);
        app.test_execute(Command::JoinLines);
        app.test_execute(Command::InsertLineBelow);
        app.test_execute(Command::InsertLineAbove);
        assert_eq!(shown(&mut app), "a|\nb\n");
        assert!(!app.active_buffer().unwrap().is_dirty());
    }

    #[test]
    fn select_line_grows_by_a_line_each_time() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "one\nt|wo\nthree\nfour");
        app.test_execute(Command::SelectLine);
        assert_eq!(shown(&mut app), "one\n«two\n»three\nfour");
        app.test_execute(Command::SelectLine);
        assert_eq!(shown(&mut app), "one\n«two\nthree\n»four");
        app.test_execute(Command::SelectLine);
        assert_eq!(shown(&mut app), "one\n«two\nthree\nfour»");
        assert!(!app.active_buffer().unwrap().is_dirty());
        // Two cursors on one line and one further down.
        let mut app = open(&dir, "a|b|c\nd\ne|f\n");
        app.test_execute(Command::SelectLine);
        assert_eq!(shown(&mut app), "«abc\n»d\n«ef\n»");
    }

    #[test]
    fn join_lines_replaces_the_break_and_indent_with_one_space() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "foo|\n    bar\nbaz\n");
        app.test_execute(Command::JoinLines);
        assert_eq!(shown(&mut app), "foo| bar\nbaz\n");
        // No space before ')', after an empty line, or before an empty one.
        for (marked, want) in [("f(a|\n  )\n", "f(a)\n"), ("|\nb\n", "b\n"), ("b|\n\nc", "b\nc")] {
            let mut app = open(&dir, marked);
            app.test_execute(Command::JoinLines);
            assert_eq!(text(&app), want, "{marked:?}");
        }
    }

    #[test]
    fn join_lines_over_a_selection_joins_everything_it_spans() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "«a\n b\n\tc»\nd\n");
        app.test_execute(Command::JoinLines);
        assert_eq!(text(&app), "a b c\nd\n");
        undo(&mut app);
        assert_eq!(text(&app), "a\n b\n\tc\nd\n");
        // On the last line there is nothing to join.
        let mut app = open(&dir, "a\nb|");
        app.test_execute(Command::JoinLines);
        assert_eq!(shown(&mut app), "a\nb|");
        assert!(!app.active_buffer().unwrap().is_dirty());
    }

    #[test]
    fn join_lines_at_many_cursors_is_one_step() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "a|\nb\n\nc|\nd\ne\n");
        app.test_execute(Command::JoinLines);
        assert_eq!(shown(&mut app), "a| b\n\nc| d\ne\n");
        undo(&mut app);
        assert_eq!(text(&app), "a\nb\n\nc\nd\ne\n");
    }

    #[test]
    fn insert_line_below_keeps_indentation_from_any_column() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "fn f() {\n    le|t x;\n}\n");
        app.test_execute(Command::InsertLineBelow);
        assert_eq!(shown(&mut app), "fn f() {\n    let x;\n    |\n}\n");
        undo(&mut app);
        assert_eq!(text(&app), "fn f() {\n    let x;\n}\n");
        // Two cursors on one line make one new line; a selection takes the line it ends on.
        let mut app = open(&dir, "a|b|c\n«d\ne»\nf");
        app.test_execute(Command::InsertLineBelow);
        assert_eq!(shown(&mut app), "abc\n|\nd\ne\n|\nf");
    }

    #[test]
    fn insert_line_below_copies_indentation_with_auto_indent_off() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "fn f() {\n    le|t x;\n}\n");
        app.settings.auto_indent = false;
        app.test_execute(Command::InsertLineBelow);
        assert_eq!(shown(&mut app), "fn f() {\n    let x;\n    |\n}\n");
        undo(&mut app);
        assert_eq!(text(&app), "fn f() {\n    let x;\n}\n");
        // After a bracket, auto-indent would add a level; off, only the copy.
        let mut app = open(&dir, "a {|\n\tb|\n");
        app.settings.auto_indent = false;
        app.test_execute(Command::InsertLineBelow);
        assert_eq!(shown(&mut app), "a {\n|\n\tb\n\t|\n");
    }

    #[test]
    fn select_line_edge_cases() {
        let dir = tempfile::tempdir().unwrap();
        // Starting mid-line and ending at a line start doesn't take that last line.
        let mut app = open(&dir, "a«bc\n»def\n");
        app.test_execute(Command::SelectLine);
        assert_eq!(shown(&mut app), "«abc\n»def\n");
        // A selection of a whole line plus its break grows by the next.
        app.test_execute(Command::SelectLine);
        assert_eq!(shown(&mut app), "«abc\ndef\n»");
    }

    #[test]
    fn join_lines_adds_no_space_after_a_trailing_blank() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "a |\n  b\n");
        app.test_execute(Command::JoinLines);
        assert_eq!(text(&app), "a b\n");
    }

    #[test]
    fn insert_line_below_a_selection_ending_at_line_start_skips_that_line() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "«a\nb\n»c\n");
        app.test_execute(Command::InsertLineBelow);
        assert_eq!(shown(&mut app), "a\nb\n|\nc\n");
    }

    #[test]
    fn insert_line_above_keeps_indentation_and_is_one_step() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open(&dir, "fn f() {\n\tle|t x;\n}\n");
        app.test_execute(Command::InsertLineAbove);
        assert_eq!(shown(&mut app), "fn f() {\n\t|\n\tlet x;\n}\n");
        undo(&mut app);
        assert_eq!(shown(&mut app), "fn f() {\n\tle|t x;\n}\n");
        let mut app = open(&dir, "a|\nb\nc|c|\n");
        app.test_execute(Command::InsertLineAbove);
        assert_eq!(shown(&mut app), "|\na\nb\n|\ncc\n");
        let mut app = open(&dir, "  x|");
        app.test_execute(Command::InsertLineAbove);
        assert_eq!(shown(&mut app), "  |\n  x");
    }

    #[test]
    fn delete_line_cursor_positions_after_earlier_blocks_removed_text() {
        let dir = tempfile::tempdir().unwrap();
        // The last block (no line after it) lands on the line before, after the first block's removal.
        let mut app = open(&dir, "a|\nbb\nccc\ndd|d");
        delete_line(&mut app);
        assert_eq!(shown(&mut app), "b|b\ncc|c");
        // Middle blocks land on the line after, keeping the column.
        let mut app = open(&dir, "a|\nbbb\nc|c\ndddd\ne|e\nffff");
        delete_line(&mut app);
        assert_eq!(shown(&mut app), "b|bb\nd|ddd\nf|fff");
    }

    #[test]
    fn select_line_is_its_own_undo_step() {
        let dir = tempfile::tempdir().unwrap();
        // On an empty last line Cmd+L changes nothing in the selection, so only the seal
        // keeps the typing before and after it apart.
        let mut app = open(&dir, "|");
        app.type_text("a");
        app.press(K::Enter, M::NONE);
        app.test_execute(Command::SelectLine);
        app.type_text("b");
        assert_eq!(text(&app), "a\nb");
        undo(&mut app);
        assert_eq!(text(&app), "a\n");
    }

    #[test]
    fn default_bindings() {
        for platform in [Platform::MacOs, Platform::Linux] {
            let km = Keymap::default_for(platform);
            for c in [
                Command::DeleteLine,
                Command::SelectLine,
                Command::InsertLineBelow,
                Command::InsertLineAbove,
            ] {
                assert!(Command::all().contains(&c));
                assert!(km.binding_for(c).is_some(), "{platform:?} {c:?}");
            }
        }
        assert!(
            Keymap::default_for(Platform::MacOs)
                .binding_for(Command::JoinLines)
                .is_some()
        );
        assert!(
            Keymap::default_for(Platform::Linux)
                .binding_for(Command::JoinLines)
                .is_none()
        );
    }

    /// Delete line, join lines and both inserts at 31k cursors (one per line) plus undo: only
    /// catches going quadratic in debug builds.
    #[test]
    fn milestone_more_line_commands_scale_with_many_cursors() {
        let dir = tempfile::tempdir().unwrap();
        let original: String = (0..31_000).map(|i| format!("  line {i}\n")).collect();
        let mut app = test_app(dir.path(), Buffer::from_str(&original));
        let start = Instant::now();
        for c in [
            Command::DeleteLine,
            Command::JoinLines,
            Command::InsertLineBelow,
            Command::InsertLineAbove,
        ] {
            let (buf, view) = app.active_mut().unwrap();
            let mut at = 0;
            let list = buf
                .rope
                .to_string()
                .split_inclusive('\n')
                .map(|l| {
                    at += l.len();
                    Selection::cursor(ByteIdx(at - 2))
                })
                .collect();
            view.selections = Selections::new(list, 0);
            app.test_execute(c);
            undo(&mut app);
            assert_eq!(text(&app), original, "{c:?}");
        }
        assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
    }
}

/// Commit hash in inline blame: the label starts with the commit's 7-character hash, and a
/// click on it opens the commit tab like a Git History row.
mod blame_hash {
    use std::path::Path;

    use crossterm::event::{KeyModifiers as M, MouseButton, MouseEventKind};

    use super::inline_blame::{blamed_project, draw, go_to_line, hash_of, row, settle_blame};
    use crate::app::App;
    use crate::command::Command;

    fn hash_hit(app: &App) -> Option<(ratatui::layout::Rect, String)> {
        app.hits.groups[0].blame_hash.clone()
    }

    fn commit_buffers(app: &App) -> usize {
        app.buffers.iter().filter(|(_, b)| b.commit.is_some()).count()
    }

    fn click(app: &mut App, x: u16, y: u16) {
        app.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
        app.mouse(MouseEventKind::Up(MouseButton::Left), x, y);
    }

    fn primary(app: &mut App) -> usize {
        app.active_mut().unwrap().1.selections.primary().head.0
    }

    fn blame_hash_of_line(root: &Path, line: u32) -> String {
        let out = std::process::Command::new("git")
            .current_dir(root)
            .args(["blame", "-l", "-L", &format!("{line},{line}"), "a.txt"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .trim_start_matches('^')
            .chars()
            .take(7)
            .collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn label_starts_with_the_git_blame_hash_and_uncommitted_has_none() {
        let (_d, root, mut app) = blamed_project().await;
        app.test_execute(Command::ToggleBlame);
        assert!(settle_blame(&mut app).await);
        for (line, summary) in [(0u16, "First commit"), (1, "Second change")] {
            go_to_line(&mut app, line as usize);
            let term = draw(&mut app);
            let hash = hash_of(&root, summary);
            assert_eq!(hash, blame_hash_of_line(&root, line as u32 + 1));
            assert!(
                row(&app, &term, line).contains(&format!("   {hash} ")),
                "{}",
                row(&app, &term, line)
            );
            let (rect, id) = hash_hit(&app).expect("hash hit");
            assert_eq!((rect.width, rect.y), (7, app.hits.groups[0].text.y + line));
            assert!(id.starts_with(&hash) && id.len() == 40);
        }
        app.type_text("!");
        app.test_execute(Command::Save);
        assert!(app.settle(|a| !a.active_buffer().unwrap().is_dirty()).await);
        assert!(settle_blame(&mut app).await);
        let term = draw(&mut app);
        assert!(row(&app, &term, 1).ends_with("   Uncommitted changes"));
        assert!(hash_hit(&app).is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn clicking_the_hash_opens_one_commit_tab_and_keeps_the_cursor() {
        let (_d, _root, mut app) = blamed_project().await;
        app.test_execute(Command::ToggleBlame);
        assert!(settle_blame(&mut app).await);
        go_to_line(&mut app, 1);
        let before = primary(&mut app);
        draw(&mut app);
        let (rect, id) = hash_hit(&app).unwrap();
        click(&mut app, rect.x + 2, rect.y);
        assert!(
            app.settle(|a| a.active_commit().is_some_and(|c| c.commit == id && c.show.is_some()))
                .await
        );
        assert_eq!(commit_buffers(&app), 1);

        // Back on the file: the cursor is where it was; the same hash focuses the same tab.
        app.test_execute(Command::PrevTab);
        assert!(app.active_commit().is_none());
        assert_eq!(primary(&mut app), before);
        draw(&mut app);
        let (rect, _) = hash_hit(&app).unwrap();
        // Press only: the commit is already loaded, so a click falling through to the editor
        // would start a text drag in it (the next drag would select).
        app.mouse(MouseEventKind::Down(MouseButton::Left), rect.x, rect.y);
        assert!(
            app.settle(|a| a.active_commit().is_some_and(|c| c.commit == id && c.show.is_some()))
                .await
        );
        assert_eq!(commit_buffers(&app), 1);
        // ... and it placed no cursor in the commit text (it started at the top, 0).
        assert_eq!(primary(&mut app), 0, "the hash press moved the commit tab's cursor");
        draw(&mut app);
        let t = app.hits.groups[0].text;
        app.mouse(MouseEventKind::Drag(MouseButton::Left), t.x + 6, t.y + 3);
        app.mouse(MouseEventKind::Up(MouseButton::Left), t.x + 6, t.y + 3);
        let sel = app.active_mut().unwrap().1.selections.primary();
        assert_eq!(sel.anchor, sel.head, "no drag started by the hash press");

        // Elsewhere on the label places the cursor as before.
        app.test_execute(Command::PrevTab);
        draw(&mut app);
        let (rect, _) = hash_hit(&app).unwrap();
        click(&mut app, rect.x + 9, rect.y);
        assert!(app.active_commit().is_none());
        assert_eq!(commit_buffers(&app), 1);
        assert_ne!(primary(&mut app), before);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn modified_and_dragged_clicks_on_the_hash_do_not_open_it() {
        let (_d, _root, mut app) = blamed_project().await;
        app.test_execute(Command::ToggleBlame);
        assert!(settle_blame(&mut app).await);
        go_to_line(&mut app, 1);
        draw(&mut app);
        let (rect, _) = hash_hit(&app).unwrap();
        for m in [M::SHIFT, M::ALT, M::CONTROL, M::SUPER] {
            app.mouse_with(MouseEventKind::Down(MouseButton::Left), rect.x + 2, rect.y, m);
            app.mouse_with(MouseEventKind::Up(MouseButton::Left), rect.x + 2, rect.y, m);
            assert_eq!(commit_buffers(&app), 0, "{m:?}");
        }
        // The hash is not text you can select: the default pointer there, the I-beam beside it.
        app.mouse(MouseEventKind::Moved, rect.x + 2, rect.y);
        assert_eq!(app.pointer, crate::terminal::Pointer::Default);
        app.mouse(MouseEventKind::Moved, rect.x + 9, rect.y);
        assert_eq!(app.pointer, crate::terminal::Pointer::Text);
        // Right click and a press-drag-release starting on the hash.
        app.mouse(MouseEventKind::Down(MouseButton::Right), rect.x + 2, rect.y);
        app.mouse(MouseEventKind::Up(MouseButton::Right), rect.x + 2, rect.y);
        app.mouse(MouseEventKind::Down(MouseButton::Left), rect.x + 2, rect.y);
        app.mouse(MouseEventKind::Drag(MouseButton::Left), rect.x + 12, rect.y);
        app.mouse(MouseEventKind::Up(MouseButton::Left), rect.x + 12, rect.y);
        assert_eq!(commit_buffers(&app), 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_git_history_row_of_the_same_commit_focuses_the_blame_opened_tab() {
        let (_d, root, mut app) = blamed_project().await;
        app.test_execute(Command::ToggleBlame);
        assert!(settle_blame(&mut app).await);
        go_to_line(&mut app, 1);
        draw(&mut app);
        let (rect, id) = hash_hit(&app).unwrap();
        click(&mut app, rect.x + 1, rect.y);
        assert!(app.settle(|a| a.active_commit().is_some_and(|c| c.commit == id)).await);
        app.test_execute(Command::PrevTab);
        let path = root.join("a.txt");
        assert!(
            app.settle(|a| {
                !a.git.running()
                    && a.git_history.path.as_deref() == Some(path.as_path())
                    && !a.git_history.loading
                    && a.git_history.commits.iter().any(|c| c.id == id)
            })
            .await
        );
        let row = app.git_history.commits.iter().position(|c| c.id == id).unwrap() as u16;
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 40)).unwrap();
        term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
        let hit = app.hits.history.expect("history drawn");
        click(&mut app, hit.list.x + 2, hit.list.y + row);
        assert!(app.active_commit().is_some_and(|c| c.commit == id));
        assert_eq!(commit_buffers(&app), 1);
        // a.txt and the one commit tab: the row focused it, it did not open another.
        assert_eq!(app.groups.get(app.groups.active).unwrap().tabs.len(), 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_narrow_editor_keeps_the_hash_and_none_fits_below_min_width() {
        let (_d, root, mut app) = blamed_project().await;
        app.test_execute(Command::ToggleBlame);
        assert!(settle_blame(&mut app).await);
        let hash = hash_of(&root, "Second change");
        // 17 cells of room: the hash kept, the rest cut.
        go_to_line(&mut app, 2);
        let term = draw(&mut app);
        assert!(row(&app, &term, 2).contains(&format!("{hash} Bob")));
        assert_eq!(hash_hit(&app).unwrap().0.width, 7);
        // Exactly HASH_LEN cells (no room for hash plus "…"): cut plainly, no panic.
        assert_eq!(
            crate::blame::fit_keeping("7f3a2c1 Bob", 7, 7).as_deref(),
            Some("7f3a2c…")
        );
        // Below MIN_WIDTH: nothing drawn and no hit.
        go_to_line(&mut app, 6);
        draw(&mut app);
        assert!(hash_hit(&app).is_none());
    }
}

/// review_followups-i: "Open Log File" goes through `AppEvent::Logs(LogEvent::FileFound)`: the
/// newest `jed.*.log` opens in a tab; none says so.
mod log_file_found_event {
    use std::fs;

    use crate::app::App;
    use crate::command::Command;
    use crate::workspace::Workspace;
    use crate::workspace::trust::TrustStore;

    fn app(root: &std::path::Path, state: &std::path::Path, log_dir: &std::path::Path) -> App {
        let ws = Workspace::load(root.to_path_buf());
        let trust = TrustStore::load(state.join("trust.toml"));
        let mut app = App::new(ws, trust, None, true);
        app.log_dir = log_dir.to_path_buf();
        app.test_start();
        app
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_newest_log_opens_and_none_is_a_message() {
        let dir = tempfile::tempdir().unwrap();
        let (root, state, logs) = (dir.path().join("w"), dir.path().join("s"), dir.path().join("logs"));
        for d in [&root, &state, &logs] {
            fs::create_dir_all(d).unwrap();
        }
        let mut app = app(&root, &state, &logs);
        app.test_execute(Command::OpenLogFile);
        assert!(
            app.settle(|a| a.message.as_ref().is_some_and(|m| m.text.contains("No log file")))
                .await
        );
        assert!(app.active_buffer().is_none());

        fs::write(logs.join("jed.2026-11-01.log"), "old\n").unwrap();
        fs::write(logs.join("jed.2026-11-02.log"), "new\n").unwrap();
        app.test_execute(Command::OpenLogFile);
        assert!(
            app.settle(|a| a
                .active_buffer()
                .is_some_and(|b| b.path.ends_with("jed.2026-11-02.log")))
                .await
        );
    }
}

/// "Help: About": the version and the zstd-bundled third-party notices in a read-only tab, shown
/// again rather than opened twice.
mod about {
    use crate::app::App;
    use crate::command::Command;
    use crate::workspace::Workspace;
    use crate::workspace::trust::TrustStore;

    #[tokio::test(flavor = "multi_thread")]
    async fn about_shows_the_notices_once_in_a_read_only_tab() {
        let dir = tempfile::tempdir().unwrap();
        let trust = TrustStore::load(dir.path().join("trust.toml"));
        let mut app = App::new(Workspace::load(dir.path().to_path_buf()), trust, None, true);
        app.test_start();
        app.test_execute(Command::About);
        let buf = app.active_buffer().unwrap();
        assert_eq!(buf.name(), "About jed");
        assert!(!buf.has_file() && buf.read_only.is_some());
        let text = buf.rope.to_string();
        assert!(
            text.starts_with("# jed ") && text.contains("Third-party notices"),
            "{text}"
        );
        assert!(text.contains("SCOWL"));
        app.test_execute(Command::About);
        assert_eq!(app.group().tabs.len(), 1, "shown again, not opened twice");
    }
}

mod explorer_drag_drop {
    use crate::app::App;
    use crate::command::Command;
    use crate::workspace::Workspace;
    use crate::workspace::trust::TrustStore;
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn setup() -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("a.txt"), "hello").unwrap();
        let trust = TrustStore::load(dir.path().join("trust.toml"));
        let app = App::new(Workspace::load(dir.path().to_path_buf()), trust, None, true);
        (dir, app)
    }

    fn draw(app: &mut App) {
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
    }

    fn row_of(app: &App, name: &str) -> u16 {
        app.hits.explorer_rows.y + app.explorer.rows().iter().position(|r| r.entry.name == name).unwrap() as u16
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn dragging_a_file_onto_a_folder_moves_it() {
        let (dir, mut app) = setup();
        app.test_start();
        assert!(app.settle(|a| a.explorer.row_count() >= 2).await);
        draw(&mut app);
        let x = app.hits.explorer_rows.x + 4;
        let (from, to) = (row_of(&app, "a.txt"), row_of(&app, "sub"));
        app.mouse(MouseEventKind::Down(MouseButton::Left), x, from);
        app.mouse(MouseEventKind::Drag(MouseButton::Left), x, to);
        assert_eq!(app.explorer_drop_target(), Some(dir.path().join("sub")));
        app.mouse(MouseEventKind::Up(MouseButton::Left), x, to);
        assert!(app.settle(|_| dir.path().join("sub/a.txt").exists()).await);
        assert!(!dir.path().join("a.txt").exists());
        assert_eq!(app.explorer_drop_target(), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn drops_that_do_not_apply_move_nothing() {
        let (dir, mut app) = setup();
        app.test_start();
        assert!(app.settle(|a| a.explorer.row_count() >= 2).await);
        draw(&mut app);
        let x = app.hits.explorer_rows.x + 4;
        let (file, sub) = (row_of(&app, "a.txt"), row_of(&app, "sub"));
        // A folder onto itself, and a file onto a sibling file (its own folder): no target.
        app.mouse(MouseEventKind::Down(MouseButton::Left), x, sub);
        app.mouse(MouseEventKind::Drag(MouseButton::Left), x, sub);
        assert_eq!(app.explorer_drop_target(), None);
        app.mouse(MouseEventKind::Up(MouseButton::Left), x, sub);
        app.mouse(MouseEventKind::Down(MouseButton::Left), x, file);
        app.mouse(MouseEventKind::Drag(MouseButton::Left), x, sub);
        assert!(app.explorer_drop_target().is_some());
        // Esc cancels: the release moves nothing.
        app.press(KeyCode::Esc, KeyModifiers::NONE);
        app.mouse(MouseEventKind::Up(MouseButton::Left), x, sub);
        assert!(dir.path().join("a.txt").exists());
        assert!(!dir.path().join("sub/a.txt").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn f2_renames_in_place_and_esc_or_a_bad_name_keeps_the_file() {
        let (dir, mut app) = setup();
        app.test_start();
        assert!(app.settle(|a| a.explorer.row_count() >= 2).await);
        draw(&mut app);
        app.test_execute(Command::FocusExplorer);
        app.explorer.selected = Some(dir.path().join("a.txt"));
        // Esc cancels.
        app.press(KeyCode::F(2), KeyModifiers::NONE);
        assert!(app.inline_rename.is_some() && app.prompt.is_none());
        app.type_text("zz");
        app.press(KeyCode::Esc, KeyModifiers::NONE);
        assert!(app.inline_rename.is_none() && dir.path().join("a.txt").exists());
        // A path out of its folder (`..`) is refused and the field stays.
        app.press(KeyCode::F(2), KeyModifiers::NONE);
        app.type_text("/..");
        app.press(KeyCode::Enter, KeyModifiers::NONE);
        assert!(app.inline_rename.is_some());
        for _ in 0.."/..".len() {
            app.press(KeyCode::Backspace, KeyModifiers::NONE);
        }
        for _ in 0.."a.txt".len() {
            app.press(KeyCode::Backspace, KeyModifiers::NONE);
        }
        app.type_text("b.txt");
        app.press(KeyCode::Enter, KeyModifiers::NONE);
        assert!(app.inline_rename.is_none());
        assert!(app.settle(|_| dir.path().join("b.txt").exists()).await);
        assert!(!dir.path().join("a.txt").exists());
    }
}

mod selection_highlight {
    use std::fs;

    use crossterm::event::{KeyCode as K, KeyModifiers as M};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::Color;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::command::Command;

    const TEXT: &str = "foo bar foo\nxfoox Foo\n";

    /// An app on `dir` whose `.workspace` holds `workspace`, with `a.txt` (`TEXT`) open and
    /// its first `foo` selected with Shift+Right.
    fn open_app(dir: &tempfile::TempDir, workspace: &str) -> App {
        let root = crate::workspace::normalize(dir.path());
        fs::write(root.join(".workspace"), workspace).unwrap();
        let path = root.join("a.txt");
        fs::write(&path, TEXT).unwrap();
        let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&path).unwrap());
        app.test_plain_whitespace();
        app.test_start();
        for _ in 0..3 {
            app.press(K::Right, M::SHIFT);
        }
        app
    }

    /// Draws a frame: each text cell's background on lines 0 and 1, and the status bar row.
    fn draw(app: &mut App) -> (Vec<Vec<Color>>, String) {
        let mut term = Terminal::new(TestBackend::new(80, 10)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        let text = app.hits.groups[0].text;
        let buf = term.backend().buffer();
        let bgs = (0..2)
            .map(|y| (0..11).map(|x| buf[(text.x + x, text.y + y)].bg).collect())
            .collect();
        (bgs, (0..80).map(|x| buf[(x, 9)].symbol()).collect())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn selection_highlight_marks_other_occurrences_and_counts_them() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open_app(&dir, "");
        let hl = app.theme.get("editor.selectionHighlight").bg.unwrap();
        let sel = app.theme.get("editor.selection").bg.unwrap();
        let (bgs, status) = draw(&mut app);
        // The selection itself, then `foo` at 8 and inside `xfoox`; `Foo` (case) isn't one.
        assert!(bgs[0][0..3].iter().all(|&c| c == sel), "{bgs:?}");
        assert!(bgs[0][3..8].iter().all(|&c| c != hl && c != sel));
        assert!(bgs[0][8..11].iter().all(|&c| c == hl));
        assert!(bgs[1][1..4].iter().all(|&c| c == hl));
        assert!(bgs[1][0] != hl && bgs[1][4..9].iter().all(|&c| c != hl));
        assert!(status.contains("3 occurrences   Ln 1, Col 4"), "{status}");

        // One more char: `foo ` occurs once.
        app.press(K::Right, M::SHIFT);
        let (bgs, status) = draw(&mut app);
        assert!(bgs.iter().flatten().all(|&c| c != hl));
        assert!(status.contains("1 occurrence   Ln 1"), "{status}");

        // The find widget open: its count, not ours (its own highlights stay as they were).
        app.test_execute(Command::OpenFind);
        let (_, status) = draw(&mut app);
        assert!(!status.contains("occurrence"), "{status}");
        app.test_execute(Command::Find(crate::command::FindCommand::Close));
        let (_, status) = draw(&mut app);
        assert!(status.contains("1 occurrence"), "{status}");

        // No selection, or one over a line break: nothing.
        app.press(K::Right, M::NONE);
        let (bgs, status) = draw(&mut app);
        assert!(bgs.iter().flatten().all(|&c| c != hl));
        assert!(!status.contains("occurrence"), "{status}");
        app.press(K::Down, M::SHIFT);
        let (bgs, status) = draw(&mut app);
        assert!(bgs.iter().flatten().all(|&c| c != hl));
        assert!(!status.contains("occurrence"), "{status}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn selection_highlight_follows_edits_and_its_setting() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = open_app(&dir, "");
        let hl = app.theme.get("editor.selectionHighlight").bg.unwrap();
        assert!(draw(&mut app).1.contains("3 occurrences"));
        // A `foo` typed at the end, then the first one selected again: the new text is searched.
        for k in [K::Down, K::Down] {
            app.press(k, M::NONE);
        }
        app.type_text("foo");
        for k in [K::Up, K::Up, K::Home] {
            app.press(k, M::NONE);
        }
        for _ in 0..3 {
            app.press(K::Right, M::SHIFT);
        }
        let (bgs, status) = draw(&mut app);
        assert!(status.contains("4 occurrences"), "{status}");
        assert!(bgs[0][8..11].iter().all(|&c| c == hl));

        let dir = tempfile::tempdir().unwrap();
        let mut app = open_app(&dir, "[settings]\nselection_highlight = false\n");
        let (bgs, status) = draw(&mut app);
        assert!(bgs.iter().flatten().all(|&c| c != hl));
        assert!(!status.contains("occurrence"), "{status}");
    }
}

/// `scons_settings`: `.workspace`'s `[scons]` (`sconstruct`, `scons_path`, `enabled`) shapes ty's
/// `extra-paths` in `initialize` (fake server); a reload changing it restarts ty, an unrelated
/// one doesn't. The real-ty test (skipped without ty) resolves `SCons.Script` in a `site_scons`
/// helper beside a subfolder `SConstruct`.
mod scons_settings {
    use std::fs;
    use std::sync::Arc;

    use serde_json::{Value, json};

    use crate::app::App;
    use crate::lsp::ProcessLauncher;
    use crate::lsp::config::ServerConfig;
    use crate::lsp::fake::{FakeLauncher, FakeOptions};
    use crate::milestone9_tests::{idle, open, open_app_watched, project, real_server_lock, settle_for, which};

    fn extra_paths(init: &Value) -> Value {
        init["initializationOptions"]["configuration"]["environment"]["extra-paths"].clone()
    }

    async fn initializes(app: &mut App, fake: &FakeLauncher, n: usize) -> bool {
        settle_for(app, 10, |_| fake.requests("initialize").len() >= n).await
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn workspace_scons_table_sets_ty_paths_and_a_reload_restarts_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(
            dir.path(),
            &[
                ("build/SConstruct", ""),
                ("build/site_scons/helpers.py", ""),
                ("build/tool.py", "x = 1\n"),
                (".workspace", "[scons]\nsconstruct = \"build/SConstruct\"\n"),
            ],
        );
        let support = dir.path().join("support");
        let fake = FakeLauncher::new(FakeOptions::default());
        let mut app = open_app_watched(&root, fake.clone());
        app.lsp.support_dir = Some(support.clone());
        open(&mut app, &root.join("build/tool.py"));
        assert!(initializes(&mut app, &fake, 1).await);
        let init = fake.requests("initialize").pop().unwrap();
        assert_eq!(
            extra_paths(&init),
            json!([support.join("scons"), root.join("build/site_scons")])
        );

        // A changed [scons] restarts ty with the new paths, and the old ty's requests go.
        let old = app.lsp.servers()[0].id;
        app.test_track_request(old);
        assert_eq!(app.pending_requests().len(), 1);
        let scratch = dir.path().join("scons-install");
        fs::write(
            root.join(".workspace"),
            format!(
                "[scons]\nsconstruct = \"build/SConstruct\"\nscons_path = {:?}\n",
                scratch.to_str().unwrap()
            ),
        )
        .unwrap();
        assert!(initializes(&mut app, &fake, 2).await, "ty restarted");
        assert!(
            app.pending_requests().is_empty(),
            "the old server's requests were dropped"
        );
        let init = fake.requests("initialize").pop().unwrap();
        assert_eq!(
            extra_paths(&init),
            json!([support.join("scons"), root.join("build/site_scons"), scratch])
        );

        // A reload that leaves [scons] alone doesn't.
        fs::write(
            root.join(".workspace"),
            format!(
                "[settings]\ntab_width = 2\n[scons]\nsconstruct = \"build/SConstruct\"\nscons_path = {:?}\n",
                scratch.to_str().unwrap()
            ),
        )
        .unwrap();
        assert!(app.settle(|a| a.settings.tab_width == 2).await);
        idle(&mut app).await;
        assert_eq!(fake.requests("initialize").len(), 2);

        // enabled = false: ty restarts with no SCons paths at all.
        fs::write(
            root.join(".workspace"),
            "[scons]\nenabled = false\nscons_path = \"/x\"\n",
        )
        .unwrap();
        assert!(initializes(&mut app, &fake, 3).await);
        let init = fake.requests("initialize").pop().unwrap();
        assert_eq!(extra_paths(&init), Value::Null);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn disabled_scons_workspace_gets_no_stub() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(
            dir.path(),
            &[
                ("SConstruct", ""),
                ("a.py", "x = 1\n"),
                (".workspace", "[scons]\nenabled = false\n"),
            ],
        );
        let support = dir.path().join("support");
        let fake = FakeLauncher::new(FakeOptions::default());
        let mut app = open_app_watched(&root, fake.clone());
        app.lsp.support_dir = Some(support.clone());
        open(&mut app, &root.join("a.py"));
        assert!(initializes(&mut app, &fake, 1).await);
        assert_eq!(extra_paths(&fake.requests("initialize")[0]), Value::Null);
        assert!(!support.exists());
    }

    const HELPERS: &str = "from SCons.Script import Environment\n\ndef make():\n    return Environment()\n\nzz + 1\n";

    /// Real ty: a subfolder `SConstruct`, a `site_scons` helper importing `SCons.Script`, found
    /// through `scons_path` (a scratch install). Skipped without ty.
    #[tokio::test(flavor = "multi_thread")]
    async fn real_ty_resolves_scons_in_a_site_scons_helper() {
        let venv = crate::test_util::repo_root().join(".venv/bin/ty");
        let Some(ty) = which("ty").or_else(|| venv.is_file().then_some(venv)) else {
            eprintln!("real_ty_resolves_scons_in_a_site_scons_helper: skipped, ty isn't on PATH or in .venv/bin");
            return;
        };
        let _one_at_a_time = real_server_lock("ty").await;
        let dir = tempfile::tempdir().unwrap();
        let install = dir.path().join("install");
        fs::create_dir_all(install.join("SCons/Script")).unwrap();
        fs::write(install.join("SCons/__init__.py"), "").unwrap();
        fs::write(install.join("SCons/Script/__init__.py"), "class Environment: ...\n").unwrap();
        let ws = format!(
            "[scons]\nsconstruct = \"build/SConstruct\"\nscons_path = {:?}\n",
            install.to_str().unwrap()
        );
        let root = project(
            dir.path(),
            &[
                ("build/SConstruct", "import helpers\n"),
                ("build/site_scons/helpers.py", HELPERS),
                (".workspace", &ws),
            ],
        );
        let path = root.join("build/site_scons/helpers.py");
        let mut app = open_app_watched(&root, Arc::new(ProcessLauncher));
        app.lsp.builtins.ty = ServerConfig::new(ty.to_str().unwrap(), &["server"]);
        app.lsp.support_dir = Some(dir.path().join("support"));
        open(&mut app, &path);
        // ty reports the deliberate `zz`; by then it has resolved the imports too.
        let reported = settle_for(&mut app, 60, |a| {
            a.lsp
                .diagnostics
                .get(&path)
                .iter()
                .any(|s| s.items.iter().any(|i| i.diag.message.contains("zz")))
        })
        .await;
        assert!(reported, "ty never reported the undefined name");
        let messages: Vec<String> = app
            .lsp
            .diagnostics
            .get(&path)
            .iter()
            .flat_map(|s| s.items.iter().map(|i| i.diag.message.clone()))
            .collect();
        assert!(!messages.iter().any(|m| m.contains("SCons")), "{messages:?}");
    }
}

/// Done when (conflict_scan): the conflict-marker scan after an edit costs a chunk search, not a
/// walk over every line of the buffer.
mod conflict_scan {
    use std::fs;
    use std::time::{Duration, Instant};

    use crossterm::event::{KeyCode, KeyModifiers};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::{App, InitialFile};
    use crate::buffer::Buffer;
    use crate::workspace::Workspace;
    use crate::workspace::trust::TrustStore;

    fn open(text: &str) -> (tempfile::TempDir, App) {
        let (dir, root, state) = crate::milestone10_tests::dirs();
        fs::write(root.join("a.txt"), text).unwrap();
        let buffer = Buffer::open(&root.join("a.txt")).unwrap();
        let ws = Workspace::load(root);
        let trust = TrustStore::load(state.join("trust.toml"));
        let mut app = App::new(ws, trust, Some(InitialFile { buffer, goto: None }), true);
        app.test_start();
        app.test_plain_whitespace();
        (dir, app)
    }

    /// About 1 MB of lines; with `conflicts`, a conflict every ~100 KB.
    fn big(conflicts: bool) -> (String, usize) {
        let mut text = String::with_capacity(1_100_000);
        let (mut i, mut next, mut count) = (0, 100_000, 0);
        while text.len() < 1_000_000 {
            if conflicts && text.len() >= next {
                text.push_str(concat!("<<<<<<", "< HEAD\n"));
                text.push_str("ours\n");
                text.push_str(concat!("======", "=\n"));
                text.push_str("theirs\n");
                text.push_str(concat!(">>>>>>", "> main\n"));
                next += 100_000;
                count += 1;
            }
            text.push_str(&format!("line {i} of a big file with nothing to merge here\n"));
            i += 1;
        }
        (text, count)
    }

    /// Types 50 characters; returns the average scan right after an edit.
    fn run(what: &str, conflicts: bool) -> Duration {
        let (text, count) = big(conflicts);
        let (_dir, mut app) = open(&text);
        let mut term = Terminal::new(TestBackend::new(160, 50)).unwrap();
        term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
        let (mut scan, mut frame) = (Duration::ZERO, Duration::ZERO);
        let n = 50;
        for k in 0..n {
            app.press(KeyCode::Char((b'a' + (k % 26) as u8) as char), KeyModifiers::NONE);
            app.pump();
            // The scan alone, right after the edit (the revision changed: not cached).
            let (buf, _) = app.active_mut().unwrap();
            let revision = buf.revision();
            let t = Instant::now();
            let found = buf.conflicts.scan(&buf.rope, revision).len();
            scan += t.elapsed();
            assert_eq!(found, count);
            // The frame after another edit, as M1 does.
            app.press(KeyCode::Char('x'), KeyModifiers::NONE);
            app.pump();
            let t = Instant::now();
            term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
            frame += t.elapsed();
        }
        let (scan, frame) = (scan / n, frame / n);
        println!("conflict scan ({what}): scan {scan:?} per edit, frame {frame:?}");
        scan
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn milestone_conflict_scan_budget_typing_in_a_1mb_file() {
        let none = run("no markers", false);
        let some = run("a conflict every 100 KB", true);
        if !cfg!(debug_assertions) {
            let budget = Duration::from_micros(100);
            assert!(none < budget, "marker-free scan took {none:?}, over {budget:?}");
            assert!(some < budget * 2, "scan with markers took {some:?}");
        }
    }
}

/// `live_diagnostics`: pull diagnostics (`textDocument/diagnostic`) against the fake server: asked
/// at open and (once, after the typing rests) after an edit with `previousResultId`; the answer's
/// marks show; `unchanged` keeps them; an answer for an older version than the marks shown is
/// dropped; `workspace/diagnostic/refresh` asks every open document again; related documents and
/// `interFileDependencies` reach the other files.
mod live_diagnostics {
    use std::path::PathBuf;
    use std::sync::Arc;

    use serde_json::{Value, json};

    use crate::app::App;
    use crate::diagnostics::Severity;
    use crate::lsp::fake::{FakeLauncher, FakeOptions};
    use crate::milestone9_tests::{buffer_id, diag, idle, marks, open_app, open_synced, project, publish, uri};
    use crate::syntax::Language;

    const PULL: &str = "textDocument/diagnostic";
    const TEXT: &str = "int foo;\nbar();\n";

    fn full(id: &str, items: Value) -> Value {
        json!({ "kind": "full", "resultId": id, "items": items })
    }

    async fn pull_app(
        inter_file: bool,
        files: &[&str],
        answer: Option<Value>,
    ) -> (App, Arc<FakeLauncher>, Vec<PathBuf>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let list: Vec<(&str, &str)> = files.iter().map(|f| (*f, TEXT)).collect();
        let root = project(dir.path(), &list);
        let fake = FakeLauncher::new(FakeOptions {
            utf8: true,
            pull_diagnostics: true,
            pull_inter_file: inter_file,
            ..Default::default()
        });
        if let Some(a) = answer {
            fake.respond(PULL, a);
        }
        let mut app = open_app(&root, fake.clone());
        let paths: Vec<PathBuf> = files.iter().map(|f| root.join(f)).collect();
        for p in &paths {
            open_synced(&mut app, &fake, p).await;
        }
        (app, fake, paths, dir)
    }

    fn msgs(app: &App, path: &std::path::Path) -> Vec<String> {
        marks(app, path).into_iter().map(|m| m.2).collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn open_asks_at_once_with_the_providers_identifier_and_shows_the_answer() {
        let report = full("r1", json!([diag(0, 0, 3, 1, "bad int")]));
        let (mut app, fake, paths, _dir) = pull_app(false, &["a.cpp"], Some(report)).await;
        assert!(app.settle(|_| !fake.requests(PULL).is_empty()).await);
        let first = &fake.requests(PULL)[0];
        assert_eq!(first["textDocument"]["uri"], json!(uri(&paths[0])));
        assert_eq!(first["identifier"], json!("fake"));
        assert!(first.get("previousResultId").is_none());
        assert!(app.settle(|a| !marks(a, &paths[0]).is_empty()).await);
        assert_eq!(
            marks(&app, &paths[0]),
            vec![("int".to_string(), Severity::Error, "bad int".to_string())]
        );
        assert_eq!(app.lsp.diagnostics.counts().of(Severity::Error), 1);
        assert_eq!(app.test_pull_result_id(buffer_id(&app, &paths[0])), Some("r1"));
        app.shutdown_servers().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_burst_of_typing_asks_once_after_the_rest_with_the_previous_result_id() {
        let report = full("r1", json!([diag(0, 0, 3, 1, "first")]));
        let (mut app, fake, paths, _dir) = pull_app(false, &["a.cpp"], Some(report)).await;
        assert!(app.settle(|a| !marks(a, &paths[0]).is_empty()).await);
        fake.respond(PULL, full("r2", json!([diag(0, 0, 3, 2, "second")])));
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        app.type_text("// a comment");
        assert!(app.settle(|_| fake.requests(PULL).len() >= 2).await);
        assert!(app.settle(|a| msgs(a, &paths[0]) == ["second"]).await);
        idle(&mut app).await;
        assert_eq!(fake.requests(PULL).len(), 2, "one request for the whole burst");
        assert_eq!(fake.requests(PULL)[1]["previousResultId"], json!("r1"));
        // It was asked for the version the server had, so the document the mark was computed in
        // is the one it holds now.
        let id = buffer_id(&app, &paths[0]);
        let u = uri(&paths[0]);
        let text = app.buffers.get(id).unwrap().rope.to_string();
        assert_eq!(fake.document(&u).unwrap().text, text);
        assert_eq!(marks(&app, &paths[0])[0].0, "int");
        app.shutdown_servers().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn unchanged_keeps_the_marks() {
        let report = full("r1", json!([diag(0, 0, 3, 1, "kept")]));
        let (mut app, fake, paths, _dir) = pull_app(false, &["a.cpp"], Some(report)).await;
        assert!(app.settle(|a| !marks(a, &paths[0]).is_empty()).await);
        fake.respond(PULL, json!({ "kind": "unchanged", "resultId": "r1" }));
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        app.type_text("x");
        assert!(app.settle(|_| fake.requests(PULL).len() >= 2).await);
        idle(&mut app).await;
        assert_eq!(msgs(&app, &paths[0]), ["kept"]);
        assert_eq!(app.test_pull_result_id(buffer_id(&app, &paths[0])), Some("r1"));
        app.shutdown_servers().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn published_and_pulled_sets_are_both_shown_and_replace_only_their_own() {
        let report = full("p1", json!([diag(0, 0, 3, 1, "pulled")]));
        let (mut app, fake, paths, _dir) = pull_app(false, &["a.cpp"], Some(report)).await;
        let path = &paths[0];
        assert!(app.settle(|a| msgs(a, path) == ["pulled"]).await);
        publish(&app, Language::Cpp, path, None, json!([diag(1, 0, 3, 2, "pushed")]));
        assert!(app.settle(|a| msgs(a, path).len() == 2).await);
        assert_eq!(
            msgs(&app, path),
            ["pulled", "pushed"],
            "the publish didn't remove the pulled mark"
        );
        assert_eq!(app.lsp.diagnostics.counts().of(Severity::Error), 1);
        assert_eq!(app.lsp.diagnostics.counts().of(Severity::Warning), 1);
        // A new pull replaces only the pulled set.
        fake.respond(PULL, full("p2", json!([diag(0, 4, 7, 1, "pulled again")])));
        app.lsp
            .server_for(Language::Cpp)
            .unwrap()
            .notify("test/diag_refresh", Value::Null);
        assert!(
            app.settle(|a| msgs(a, path).contains(&"pulled again".to_string()))
                .await
        );
        assert_eq!(msgs(&app, path), ["pulled again", "pushed"]);
        // A new publish replaces only the published set (and the pull is not asked again).
        let asked = fake.requests(PULL).len();
        publish(&app, Language::Cpp, path, None, json!([]));
        assert!(app.settle(|a| msgs(a, path) == ["pulled again"]).await);
        idle(&mut app).await;
        assert_eq!(fake.requests(PULL).len(), asked);
        app.shutdown_servers().await;
    }

    /// The pulled answer is drawn as a squiggle under the words it names, and nowhere else.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_pulled_answer_is_drawn_as_a_squiggle() {
        use crate::milestone9_tests::{draw, find_cells, squiggle, terminal};
        let report = full("r1", json!([diag(0, 0, 3, 1, "bad int")]));
        let (mut app, fake, paths, _dir) = pull_app(false, &["a.cpp"], Some(report)).await;
        assert!(app.settle(|a| !marks(a, &paths[0]).is_empty()).await);
        let mut term = terminal();
        draw(&mut term, &mut app);
        let (x, y) = find_cells(&term, "int foo;").expect("the text is drawn");
        assert!((0..3).all(|i| squiggle(&term, x + i, y).is_some()), "under `int`");
        assert!(squiggle(&term, x + 4, y).is_none(), "not under `foo`");
        // After typing and resting, the new answer's squiggle replaces the old one.
        fake.respond(PULL, full("r2", json!([diag(0, 4, 7, 1, "bad foo")])));
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        app.type_text("// c");
        assert!(app.settle(|_| fake.requests(PULL).len() >= 2).await);
        assert!(app.settle(|a| msgs(a, &paths[0]) == ["bad foo"]).await);
        draw(&mut term, &mut app);
        let (x, y) = find_cells(&term, "int foo;").unwrap();
        assert!(squiggle(&term, x, y).is_none(), "`int` is clean again");
        assert!((4..7).all(|i| squiggle(&term, x + i, y).is_some()), "under `foo`");
        app.shutdown_servers().await;
    }

    /// A request still waiting when the document changes again is cancelled by the next one, so
    /// its (older) answer never reaches the marks: only the newest request's does.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_older_request_is_cancelled_and_only_the_newest_answer_is_shown() {
        let (mut app, fake, paths, _dir) = pull_app(false, &["a.cpp"], Some(full("r0", json!([])))).await;
        assert!(app.settle(|_| fake.requests(PULL).len() == 1).await);
        idle(&mut app).await;
        fake.hold(PULL, true);
        fake.respond(PULL, full("old", json!([diag(0, 0, 3, 1, "old answer")])));
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        app.type_text("a");
        assert!(app.settle(|_| fake.requests(PULL).len() == 2).await);
        fake.respond(PULL, full("new", json!([diag(1, 0, 3, 2, "new answer")])));
        app.type_text("b");
        assert!(app.settle(|_| fake.requests(PULL).len() == 3).await);
        assert!(
            app.settle(|_| fake.cancelled().len() == 1).await,
            "the older was cancelled"
        );
        assert!(msgs(&app, &paths[0]).is_empty(), "nothing answered yet");
        app.lsp
            .server_for(Language::Cpp)
            .unwrap()
            .notify("test/flush", Value::Null);
        assert!(app.settle(|a| msgs(a, &paths[0]) == ["new answer"]).await);
        idle(&mut app).await;
        assert_eq!(msgs(&app, &paths[0]), ["new answer"]);
        assert_eq!(fake.requests(PULL).len(), 3, "the cancellation isn't retried");
        assert_eq!(app.test_pull_result_id(buffer_id(&app, &paths[0])), Some("new"));
        app.shutdown_servers().await;
    }

    /// Quick fixes ask with the server's published and pulled diagnostics both.
    #[tokio::test(flavor = "multi_thread")]
    async fn code_actions_send_the_published_and_the_pulled_diagnostics() {
        use crate::command::Command;
        let report = full("p1", json!([diag(0, 0, 3, 1, "pulled")]));
        let (mut app, fake, paths, _dir) = pull_app(false, &["a.cpp"], Some(report)).await;
        let path = &paths[0];
        publish(&app, Language::Cpp, path, None, json!([diag(0, 0, 8, 2, "pushed")]));
        assert!(app.settle(|a| msgs(a, path).len() == 2).await);
        crate::milestone9_tests::put_cursor(&mut app, 1);
        app.test_execute(Command::QuickFix);
        assert!(
            app.settle(|_| !fake.requests("textDocument/codeAction").is_empty())
                .await
        );
        let sent: Vec<String> = fake.requests("textDocument/codeAction")[0]["context"]["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["message"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert!(sent.contains(&"pulled".to_string()) && sent.contains(&"pushed".to_string()));
        app.shutdown_servers().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn refresh_is_answered_and_every_open_document_asks_again() {
        let report = full("r1", json!([diag(0, 0, 3, 1, "one")]));
        let (mut app, fake, paths, _dir) = pull_app(false, &["a.cpp", "b.cpp"], Some(report)).await;
        assert!(app.settle(|_| fake.requests(PULL).len() == 2).await);
        fake.respond(PULL, full("r2", json!([diag(0, 0, 3, 1, "two")])));
        app.lsp
            .server_for(Language::Cpp)
            .unwrap()
            .notify("test/diag_refresh", Value::Null);
        assert!(app.settle(|_| fake.requests(PULL).len() == 4).await);
        assert!(app.settle(|_| fake.answers().contains_key("diag_refresh")).await);
        assert!(
            app.settle(|a| msgs(a, &paths[0]) == ["two"] && msgs(a, &paths[1]) == ["two"])
                .await
        );
        let asked: Vec<Value> = fake.requests(PULL)[2..]
            .iter()
            .map(|r| r["textDocument"]["uri"].clone())
            .collect();
        assert!(asked.contains(&json!(uri(&paths[0]))) && asked.contains(&json!(uri(&paths[1]))));
        app.shutdown_servers().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn related_documents_and_file_dependencies_reach_the_other_files() {
        let (mut app, fake, paths, _dir) = pull_app(true, &["a.cpp", "b.cpp"], Some(full("r1", json!([])))).await;
        // Edit a.cpp. Opening b.cpp made a.cpp due again (its answer to the open): count the
        // requests from after the start's have all been answered.
        app.test_execute(crate::command::Command::PrevTab);
        assert_eq!(app.active_buffer().unwrap().path, paths[0]);
        assert!(
            app.settle(|a| fake.requests(PULL).len() >= 2 && a.test_pulls_idle())
                .await
        );
        let base = fake.requests(PULL).len();
        let b = uri(&paths[1]);
        let mut report = full("r2", json!([diag(0, 0, 3, 1, "in a")]));
        report["relatedDocuments"] = json!({ b.clone(): full("b1", json!([diag(1, 0, 3, 2, "in b")])) });
        fake.respond(PULL, report);
        app.test_execute(crate::command::Command::Move {
            motion: crate::command::Motion::DocEnd,
            select: false,
        });
        app.type_text("x");
        assert!(app.settle(|a| msgs(a, &paths[1]) == ["in b"]).await);
        // The edited file asked; its answer made the other open file due, and that one's answer
        // doesn't spread back: no ping-pong.
        assert!(
            app.settle(|a| fake.requests(PULL).len() >= base + 2 && a.test_pulls_idle())
                .await
        );
        let asked = fake.requests(PULL);
        assert_eq!(asked.len(), base + 2);
        assert_eq!(asked[base]["textDocument"]["uri"], json!(uri(&paths[0])));
        assert_eq!(asked[base + 1]["textDocument"]["uri"], json!(uri(&paths[1])));
        app.shutdown_servers().await;
    }
}

/// Word-based completion (word_completion): with no language server, Ctrl+Space and quick
/// suggestions offer the words of the open buffers (the current one first, then others of the
/// same language), collected off-thread and cached by revision; `word_based_suggestions = false`
/// turns it off.
mod word_completion {
    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::buffer::pos::ByteIdx;
    use crate::command::Command;
    use crate::selection::{Selection, Selections};
    use crossterm::event::{KeyCode as K, KeyModifiers as M};

    struct Env {
        app: App,
        root: std::path::PathBuf,
        _dir: tempfile::TempDir,
    }

    /// An app on `plain.txt` with `text`, the cursor at its end.
    fn env(text: &str) -> Env {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::workspace::normalize(dir.path());
        let path = root.join("plain.txt");
        std::fs::write(&path, text).unwrap();
        let mut app = crate::milestone_tests::test_app(&root, Buffer::open(&path).unwrap());
        app.test_start();
        let (_, view) = app.active_mut().unwrap();
        view.selections = Selections::single(Selection::cursor(ByteIdx(text.len())));
        Env { app, root, _dir: dir }
    }

    /// Opens `name` with `text` as the active buffer (cursor at its end).
    fn open_other(e: &mut Env, name: &str, text: &str) {
        let path = e.root.join(name);
        std::fs::write(&path, text).unwrap();
        e.app.test_open(Buffer::open(&path).unwrap());
        let (_, view) = e.app.active_mut().unwrap();
        view.selections = Selections::single(Selection::cursor(ByteIdx(text.len())));
    }

    fn labels(app: &App) -> Vec<String> {
        app.completion.popup.as_ref().map_or_else(Vec::new, |p| {
            p.shown.iter().map(|&i| p.items[i].label.clone()).collect()
        })
    }

    fn ctrl_space(app: &mut App) {
        app.test_execute(Command::TriggerSuggest);
    }

    fn message(app: &App) -> Option<String> {
        app.message.as_ref().map(|m| m.text.clone())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ctrl_space_offers_the_current_buffers_words() {
        let mut e = env("alpha_one beta_two\nalp");
        let app = &mut e.app;
        ctrl_space(app);
        assert!(app.settle(|a| a.completion.popup.is_some()).await);
        // The word being typed is not offered; the other words match by prefix.
        assert_eq!(labels(app), ["alpha_one"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn words_of_other_open_buffers_follow_the_current_ones() {
        let mut e = env("gamma_far\n");
        open_other(&mut e, "b.txt", "gamma_near\ngam");
        let app = &mut e.app;
        ctrl_space(app);
        assert!(app.settle(|a| a.completion.popup.is_some()).await);
        assert_eq!(labels(app), ["gamma_near", "gamma_far"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn only_buffers_of_the_same_language_are_used() {
        let mut e = env("gamma_text\n");
        open_other(&mut e, "b.rs", "fn main() {}\ngam");
        let app = &mut e.app;
        ctrl_space(app);
        assert!(app.settle(|a| message(a).is_some()).await);
        assert_eq!(message(app).as_deref(), Some("No suggestions."));
        assert!(app.completion.popup.is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn accepting_replaces_the_word_before_the_cursor() {
        let mut e = env("gamma_word\ngam");
        let app = &mut e.app;
        ctrl_space(app);
        assert!(app.settle(|a| a.completion.popup.is_some()).await);
        app.press(K::Tab, M::NONE);
        assert_eq!(app.active_buffer().unwrap().rope.to_string(), "gamma_word\ngamma_word");
        assert!(app.completion.popup.is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn typing_narrows_the_list() {
        let mut e = env("alpha_one alpha_two albatross\nal");
        let app = &mut e.app;
        ctrl_space(app);
        assert!(app.settle(|a| a.completion.popup.is_some()).await);
        assert_eq!(labels(app).len(), 3);
        app.type_text("ph");
        let got = labels(app);
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(got.iter().all(|l| l.starts_with("alpha")));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_setting_turns_it_off() {
        let mut e = env("alpha_one\nalp");
        let app = &mut e.app;
        app.settings.word_based_suggestions = false;
        ctrl_space(app);
        assert_eq!(message(app).as_deref(), Some("No suggestions."));
        assert!(app.completion.popup.is_none() && app.completion.word_ask.is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn nothing_found_says_so() {
        let mut e = env("zzz\nqqq");
        let app = &mut e.app;
        ctrl_space(app);
        assert!(app.settle(|a| message(a).is_some()).await);
        assert_eq!(message(app).as_deref(), Some("No suggestions."));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_result_after_the_cursor_left_the_word_is_dropped() {
        let mut e = env("alpha_one\nalp");
        let app = &mut e.app;
        ctrl_space(app);
        assert!(app.completion.word_ask.is_some());
        app.press(K::Up, M::NONE);
        assert!(
            app.completion.word_ask.is_none(),
            "dropped when the cursor left the word"
        );
        assert!(app.settle(|a| a.completion.words.len() > 0).await);
        app.pump();
        assert!(app.completion.popup.is_none());
        assert!(message(app).is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn quick_suggestions_open_the_list_with_no_server() {
        let mut e = env("alpha_one\n");
        let app = &mut e.app;
        app.type_text("alp");
        assert!(app.settle(|a| a.completion.popup.is_some()).await);
        assert_eq!(labels(app), ["alpha_one"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_result_of_an_old_generation_is_ignored() {
        let mut e = env("alpha_one\nalp");
        let app = &mut e.app;
        ctrl_space(app);
        let generation = app.completion.generation;
        let id = app.completion.word_ask.as_ref().expect("collecting").anchor.buffer;
        let rev = app.buffers.get(id).unwrap().revision();
        let words = std::sync::Arc::new(vec!["alpha_one".to_string()]);
        // Same cursor, same word: only the generation differs.
        app.test_words_collected(generation - 1, vec![(id, rev, words.clone())]);
        assert!(app.completion.popup.is_none(), "an old generation opens nothing");
        assert!(app.completion.word_ask.is_some(), "and leaves the pending ask alone");
        app.test_words_collected(generation, vec![(id, rev, words)]);
        assert_eq!(labels(app), ["alpha_one"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_unchanged_buffer_reuses_its_cached_words() {
        let mut e = env("alpha_one\nalp");
        let app = &mut e.app;
        ctrl_space(app);
        assert!(app.settle(|a| a.completion.popup.is_some()).await);
        app.press(K::Esc, M::NONE);
        assert!(app.completion.popup.is_none());
        // Same revision: the list opens at once, with no collection pending.
        ctrl_space(app);
        assert!(app.completion.word_ask.is_none());
        assert_eq!(labels(app), ["alpha_one"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn closed_buffers_leave_the_cache() {
        let mut e = env("gamma_far\n");
        open_other(&mut e, "b.txt", "gamma_near\ngam");
        let app = &mut e.app;
        ctrl_space(app);
        assert!(app.settle(|a| a.completion.popup.is_some()).await);
        assert_eq!(app.completion.words.len(), 2);
        app.press(K::Esc, M::NONE);
        app.test_execute(crate::command::Command::CloseTab);
        // The next collection (any ask) prunes the closed buffer's entry.
        let (_, view) = app.active_mut().unwrap();
        view.selections = Selections::single(Selection::cursor(ByteIdx(10)));
        app.type_text("x");
        ctrl_space(app);
        assert!(app.settle(|a| a.completion.words.len() == 1).await);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn edited_text_is_collected_again() {
        let mut e = env("alpha_one\nbet");
        let app = &mut e.app;
        ctrl_space(app);
        assert!(app.settle(|a| message(a).is_some()).await);
        app.type_text("a_new beta_late\nbeta");
        ctrl_space(app);
        assert!(app.settle(|a| a.completion.popup.is_some()).await);
        assert_eq!(labels(app), ["beta_new", "beta_late"]);
    }
}

/// shell_integration_check, done when: the first shell tab warns once that the integration isn't
/// installed or is out of date (and points at the wizard), and warns nothing when it's current or
/// the shell has no snippet.
mod shell_integration_check {
    use crate::app::App;
    use crate::app::Level;
    use crate::command::Command;
    use crate::shell_integration::{self as si, Status};
    use crate::shell_tests::{dirs, shell_app, shell_script};

    /// An app whose shell is a script named `name` (so `shell::base` reads it), with state dir and
    /// home dirs under the tempdir; returns the home dir and state dir too.
    fn env(name: &str) -> (tempfile::TempDir, App, std::path::PathBuf, std::path::PathBuf) {
        let (dir, root, state) = dirs();
        let home = root.parent().unwrap().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let mut app = shell_app(&root, &state);
        app.tasks.shell = shell_script(
            &root,
            name,
            &format!("echo READY; exec {}", jterm::testing::fake_shell().display()),
        );
        app.state_dir = Some(state.clone());
        app.shell_home = (home.clone(), home.join(".config"));
        (dir, app, home, state)
    }

    fn warning(app: &App) -> Option<String> {
        app.message
            .as_ref()
            .filter(|m| m.level == Level::Warning)
            .map(|m| m.text.clone())
    }

    // FLAKE: 2026-11-26, failed once in a full `scripts/check` run with "second tab warned again"
    // (a message was set after the second shell printed); not reproduced in 40 loaded solo runs
    // or 8 full-binary runs.
    #[tokio::test(flavor = "multi_thread")]
    async fn never_installed_warns_once() {
        let (_dir, mut app, _home, _state) = env("zsh");
        app.test_execute(Command::NewShell);
        assert!(app.settle(|a| a.shell_integration_seen.is_some()).await);
        let text = warning(&app).expect("a warning");
        assert!(text.contains("zsh isn't installed"), "{text}");
        assert!(text.contains("Terminal: Install Shell Integration"), "{text}");
        app.message = None;
        app.shell_integration_seen = None;
        app.new_shell_in_editor();
        // The second shell printing is a real effect after its open: a second check (a file read
        // spawned by the open) would have reported by then.
        assert!(
            app.settle(|a| a.group().active_shell().is_some_and(|t| t
                .run
                .screen()
                .screen()
                .contents()
                .contains("READY")))
                .await
        );
        assert!(
            app.message.is_none(),
            "FLAKE second tab warned again: {:?}; integration checked {}, seen {:?}; shell tabs {}",
            app.message.as_ref().map(|m| (&m.level, &m.text)),
            app.shell_integration_checked,
            app.shell_integration_seen,
            app.shell_tabs().count()
        );
        assert_eq!(app.shell_integration_seen, None, "second tab checked again");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn stale_snippet_warns_out_of_date() {
        let (_dir, mut app, home, state) = env("zsh");
        let init = si::init_for(&home, &home.join(".config"), &state, "zsh").unwrap();
        si::write_snippets(&state).unwrap();
        si::append_line(&init.init, &init.source).unwrap();
        std::fs::write(&init.snippet, "# old\n").unwrap();
        app.test_execute(Command::NewShell);
        assert!(app.settle(|a| a.shell_integration_seen.is_some()).await);
        assert_eq!(app.shell_integration_seen, Some(Some(Status::Stale)));
        assert!(warning(&app).unwrap().contains("zsh is out of date"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn up_to_date_warns_nothing() {
        let (_dir, mut app, home, state) = env("zsh");
        let init = si::init_for(&home, &home.join(".config"), &state, "zsh").unwrap();
        si::write_snippets(&state).unwrap();
        si::append_line(&init.init, &init.source).unwrap();
        app.test_execute(Command::NewShell);
        assert!(app.settle(|a| a.shell_integration_seen.is_some()).await);
        assert_eq!(app.shell_integration_seen, Some(Some(Status::UpToDate)));
        assert!(warning(&app).is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn missing_source_line_warns_not_installed() {
        let (_dir, mut app, _home, state) = env("zsh");
        si::write_snippets(&state).unwrap();
        app.test_execute(Command::NewShell);
        assert!(app.settle(|a| a.shell_integration_seen.is_some()).await);
        assert_eq!(app.shell_integration_seen, Some(Some(Status::NotInstalled)));
        assert!(warning(&app).unwrap().contains("isn't installed"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn shell_without_a_snippet_warns_nothing() {
        let (_dir, mut app, _home, _state) = env("sh");
        app.test_execute(Command::NewShell);
        assert!(app.settle(|a| a.shell_integration_seen.is_some()).await);
        assert_eq!(app.shell_integration_seen, Some(None));
        assert!(warning(&app).is_none());
    }
}

mod find_in_diff_view {
    //! Issue 37: Find (Cmd+F / palette "Find") does nothing on a diff tab.
    use std::fs;

    use crate::app::{App, InitialFile};
    use crate::buffer::Buffer;
    use crate::command::{Command, FindCommand};
    use crate::diff_view::Pair;
    use crate::git::test_repo::{commit_all, init};
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    #[tokio::test(flavor = "multi_thread")]
    async fn open_find_on_a_diff_tab_shows_the_find_widget() {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&state).unwrap();
        init(&root);
        fs::write(root.join("f.txt"), "one\ntwo\n").unwrap();
        commit_all(&root, "one");
        fs::write(root.join("f.txt"), "one\ntwo changed\n").unwrap();
        let initial = InitialFile {
            buffer: Buffer::open(&root.join("f.txt")).unwrap(),
            goto: None,
        };
        let mut app = App::new(
            Workspace::load(root.clone()),
            TrustStore::load(state.join("trust.toml")),
            Some(initial),
            true,
        );
        app.test_start();
        assert!(
            app.settle(|a| !a.git.running() && a.git.status.as_ref().is_some_and(|s| !s.entries.is_empty()))
                .await
        );
        app.open_diff(root.join("f.txt"), Pair::UNSTAGED);
        assert!(app.settle(|a| a.diffs_settled() && a.git.status.is_some()).await);
        assert!(app.active_buffer().is_none(), "expected a diff tab to be active");
        app.test_execute(Command::OpenFind);
        assert!(app.find.visible, "Find did not open on the diff tab");
    }

    /// Steps the diff cursor through matches: incremental search as the query is typed, Enter /
    /// Shift+Enter with wrapping both ways, a match only on the deleted (left) side, no match
    /// leaving the cursor, and replace / select-all doing nothing. Drawn, the matches are
    /// highlighted and the widget shows the count.
    #[tokio::test(flavor = "multi_thread")]
    async fn find_on_a_diff_tab_steps_the_cursor_row_by_row() {
        use crossterm::event::{KeyCode as K, KeyModifiers as M};
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&state).unwrap();
        init(&root);
        fs::write(
            root.join("f.txt"),
            "alpha\nbeta x\ngamma\ndelta x\nepsilon\ngone x\nzeta\n",
        )
        .unwrap();
        commit_all(&root, "one");
        fs::write(root.join("f.txt"), "alpha\nbeta x\ngamma\ndelta x\nepsilon\nzeta\n").unwrap();
        let initial = InitialFile {
            buffer: Buffer::open(&root.join("f.txt")).unwrap(),
            goto: None,
        };
        let mut app = App::new(
            Workspace::load(root.clone()),
            TrustStore::load(state.join("trust.toml")),
            Some(initial),
            true,
        );
        app.test_start();
        assert!(
            app.settle(|a| !a.git.running() && a.git.status.as_ref().is_some_and(|s| !s.entries.is_empty()))
                .await
        );
        app.open_diff(root.join("f.txt"), Pair::UNSTAGED);
        assert!(app.settle(|a| a.diffs_settled() && a.git.status.is_some()).await);
        let cursor = |a: &App| a.groups.active_group().active_diff().unwrap().cursor;
        assert_eq!(cursor(&app), 5, "the diff opens on its first change, the deleted row");

        app.test_execute(Command::OpenFind);
        assert_eq!(cursor(&app), 5, "an empty query moves nothing");
        app.type_text("x");
        assert_eq!(
            cursor(&app),
            5,
            "incremental search keeps a matching row (left side only)"
        );
        app.press(K::Enter, M::NONE);
        assert_eq!(cursor(&app), 1, "next wraps to the first match");
        app.press(K::Enter, M::NONE);
        assert_eq!(cursor(&app), 3);
        app.press(K::Enter, M::NONE);
        assert_eq!(cursor(&app), 5, "the match only on the deleted side counts");
        app.press(K::Enter, M::SHIFT);
        assert_eq!(cursor(&app), 3);
        app.press(K::Enter, M::SHIFT);
        assert_eq!(cursor(&app), 1);
        app.press(K::Enter, M::SHIFT);
        assert_eq!(cursor(&app), 5, "previous wraps to the last match");
        app.press(K::Enter, M::SHIFT);
        assert_eq!(cursor(&app), 3);

        // Drawn: the count, the selected match (row 3's `x`) and the others highlighted.
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
        term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
        let cells = term.backend().buffer().clone();
        let row_text = |y: u16| (0..100).map(|x| cells[(x, y)].symbol().to_string()).collect::<String>();
        assert!((0..20).any(|y| row_text(y).contains("2 of 3")), "the count shows");
        let bgs_of = |needle: &str| {
            let mut out = Vec::new();
            for y in 0..20 {
                let text = row_text(y);
                for (i, _) in text.match_indices(needle) {
                    let x = text[..i].chars().count() as u16 + needle.chars().count() as u16 - 1;
                    out.push(cells[(x, y)].bg);
                }
            }
            out
        };
        let current = app.theme.get("editor.findMatch").bg.unwrap();
        let other = app.theme.get("editor.findMatchHighlight").bg.unwrap();
        assert!(bgs_of("delta x").contains(&current), "the selected match");
        assert!(
            bgs_of("beta x").iter().all(|&b| b == other),
            "other matches, both sides"
        );
        // A removed line's: blended over its red, where the editor's colour hardly shows.
        let removed = app.theme.get("diffEditor.removedFindMatchHighlight").bg.unwrap();
        assert!(bgs_of("gone x").iter().all(|&b| b == removed));

        app.test_execute(Command::Find(FindCommand::ReplaceOne));
        app.test_execute(Command::Find(FindCommand::SelectAllMatches));
        assert_eq!(cursor(&app), 3);
        assert!(!app.find.replace_visible);

        app.type_text("qqq");
        assert_eq!(cursor(&app), 3, "a query without a match leaves the cursor in place");
        app.press(K::Enter, M::NONE);
        assert_eq!(cursor(&app), 3);
    }

    /// Find on a diff tab opens as in the editor: seeded from the word under the caret (or its
    /// one-line selection), that match selected; matches are highlighted on changed rows too,
    /// side by side and inline.
    #[tokio::test(flavor = "multi_thread")]
    async fn find_on_a_diff_tab_seeds_from_the_caret_and_highlights() {
        use crate::diff_caret::Caret;
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&state).unwrap();
        init(&root);
        fs::write(root.join("f.txt"), "a.b\nlet foo = 1;\ngamma foo\n").unwrap();
        commit_all(&root, "one");
        fs::write(root.join("f.txt"), "a.b\nlet foo = 2;\ngamma foo\n").unwrap();
        let initial = InitialFile {
            buffer: Buffer::open(&root.join("f.txt")).unwrap(),
            goto: None,
        };
        let mut app = App::new(
            Workspace::load(root.clone()),
            TrustStore::load(state.join("trust.toml")),
            Some(initial),
            true,
        );
        app.test_start();
        // Truecolor, so the three match colours stay distinct (256 colours merge them).
        app.theme = crate::theme::Theme::dark_plus(true);
        assert!(
            app.settle(|a| !a.git.running() && a.git.status.as_ref().is_some_and(|s| !s.entries.is_empty()))
                .await
        );
        app.open_diff(root.join("f.txt"), Pair::UNSTAGED);
        assert!(app.settle(|a| a.diffs_settled() && a.git.status.is_some()).await);
        let place = |app: &mut App, c: Caret| {
            app.groups.active_group_mut().active_diff_mut().unwrap().place_caret(c);
        };
        let caret = |a: &App| a.groups.active_group().active_diff().unwrap().caret;

        // An empty caret inside `foo` on line 3 (right side): the word seeds the query.
        let at = |l, b| Caret {
            right: true,
            anchor: (l, b),
            head: (l, b),
            col: None,
        };
        place(&mut app, at(2, 7));
        app.test_execute(Command::OpenFind);
        assert_eq!(app.find.query.text, "foo");
        let c = caret(&app);
        assert_eq!((c.anchor, c.head), ((2, 6), (2, 9)), "the seeded match is selected");

        let draw = |app: &mut App| {
            let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(200, 20)).unwrap();
            term.draw(|f| crate::ui::render(f, app)).unwrap();
            term.backend().buffer().clone()
        };
        let current = app.theme.get("editor.findMatch").bg.unwrap();
        let other = app.theme.get("editor.findMatchHighlight").bg.unwrap();
        let removed = app.theme.get("diffEditor.removedFindMatchHighlight").bg.unwrap();
        let inserted = app.theme.get("diffEditor.insertedFindMatchHighlight").bg.unwrap();
        // The background of each drawn `foo`'s middle cell (the widget's row left out).
        let foo_bgs = |cells: &ratatui::buffer::Buffer| {
            let mut out = Vec::new();
            for y in 0..20 {
                let text: String = (0..200).map(|x| cells[(x, y)].symbol().to_string()).collect();
                if text.contains(" of 3") {
                    continue;
                }
                for (i, _) in text.match_indices("foo") {
                    out.push(cells[(text[..i].chars().count() as u16 + 1, y)].bg);
                }
            }
            out
        };
        for inline in [false, true] {
            app.groups
                .active_group_mut()
                .active_diff_mut()
                .unwrap()
                .set_layout(inline);
            let bgs = foo_bgs(&draw(&mut app));
            assert!(bgs.len() >= 3, "inline {inline}: {bgs:?}");
            assert_eq!(
                bgs.iter().filter(|&&b| b == current).count(),
                1,
                "inline {inline}: {bgs:?}"
            );
            // The unchanged line's `foo` on the editor's colour, the changed line's on the
            // removed / added lines' own.
            assert!(bgs.contains(&other), "inline {inline}: {bgs:?}");
            assert!(bgs.contains(&removed), "inline {inline}: {bgs:?}");
            assert!(bgs.contains(&inserted), "inline {inline}: {bgs:?}");
        }

        // A one-line selection seeds the query as is.
        app.test_execute(Command::Find(FindCommand::Close));
        place(
            &mut app,
            Caret {
                right: false,
                anchor: (1, 0),
                head: (1, 7),
                col: None,
            },
        );
        app.test_execute(Command::OpenFind);
        assert_eq!(app.find.query.text, "let foo");
        let c = caret(&app);
        assert_eq!((c.right, c.anchor, c.head), (false, (1, 0), (1, 7)));

        // With regex on, the seed is escaped so it finds itself.
        app.test_execute(Command::Find(FindCommand::Close));
        app.find_options.regex = true;
        place(
            &mut app,
            Caret {
                right: true,
                anchor: (0, 0),
                head: (0, 3),
                col: None,
            },
        );
        app.test_execute(Command::OpenFind);
        assert_eq!(app.find.query.text, r"a\.b");
        let c = caret(&app);
        assert_eq!(
            (c.anchor, c.head),
            ((0, 0), (0, 3)),
            "the escaped query matches the seed"
        );
    }
}

/// Inline blame in a review diff: the caret's right-side line shows its blame after its text,
/// as in the editor; a deleted line, a selection over lines and blame off show none; a click on
/// the hash opens the commit.
mod review_blame {
    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::App;
    use crate::blame::Want;
    use crate::command::Command;
    use crate::mr_review_tests::{open_file, shown};

    fn file_buffer(app: &App) -> Option<&crate::buffer::Buffer> {
        app.buffers.iter().find(|(_, b)| b.has_file()).map(|(_, b)| b)
    }

    /// The screen's rows, trailing blanks dropped.
    fn screen(app: &mut App) -> Vec<String> {
        let mut term = Terminal::new(TestBackend::new(120, 24)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        let buf = term.backend().buffer();
        (0..24)
            .map(|y| {
                (0..120)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    fn row_with<'a>(rows: &'a [String], text: &str) -> &'a str {
        rows.iter()
            .find(|r| r.contains(text))
            .unwrap_or_else(|| panic!("{text}: {rows:#?}"))
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn review_blame_shows_the_caret_lines_blame_on_the_right_side() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _server, _main) = shown(dir.path()).await;
        open_file(&mut app, "mod.txt").await;
        assert!(app.settle(|a| file_buffer(a).is_some()).await);
        app.test_execute(Command::ToggleBlame);
        assert!(
            app.settle(|a| file_buffer(a).is_some_and(|b| !b.blame.running()
                && !b.blame.walking()
                && b.blame.want(b.revision()) == Want::Nothing))
                .await
        );
        // Rows: m1, -m2, +m2 changed, +m3; the caret starts on the change's first row (deleted).
        let rows = screen(&mut app);
        assert!(!row_with(&rows, "m2 changed").contains('•'), "{rows:#?}");
        assert!(
            !row_with(&rows, "- m2").contains('•'),
            "a deleted line has none: {rows:#?}"
        );

        app.press(K::Down, M::NONE);
        let rows = screen(&mut app);
        let line = row_with(&rows, "m2 changed");
        assert!(line.contains("m2 changed   ") && line.ends_with("• work"), "{line}");
        assert!(!row_with(&rows, "m3").contains('•'), "only the caret's line");

        // A selection over two lines hides it.
        app.press(K::Down, M::SHIFT);
        let rows = screen(&mut app);
        assert!(!rows.iter().any(|r| r.contains('•')), "{rows:#?}");
        app.press(K::Up, M::NONE);
        screen(&mut app);

        // The hash opens the commit.
        let (rect, id) = app.hits.groups[0].blame_hash.clone().expect("the hash's cells");
        assert!(row_with(&screen(&mut app), "m2 changed").contains(&id[..7]), "{id}");
        app.mouse(MouseEventKind::Down(MouseButton::Left), rect.x, rect.y);
        app.mouse(MouseEventKind::Up(MouseButton::Left), rect.x, rect.y);
        assert!(app.active_buffer().is_some_and(|b| b.commit.is_some()), "a commit tab");

        // Off: none.
        app.test_execute(Command::ToggleBlame);
        app.test_execute(Command::PrevTab);
        let rows = screen(&mut app);
        assert!(!rows.iter().any(|r| r.contains('•')), "{rows:#?}");
    }
}

/// terminal_osc52: a program in a shell tab or a task that copies through OSC 52 puts its text on
/// jed's clipboard (so arboard, or OSC 52 on to the outer terminal over SSH); a read gets no
/// answer and leaves the clipboard alone.
mod terminal_osc52 {
    use std::collections::BTreeMap;

    use crate::app::App;
    use crate::clipboard::base64;
    use crate::shell_tests::{dirs, run_in_shell, screen_text, shell_app};
    use crate::tasks::{Source, Task, Template};

    fn clipboard(app: &mut App) -> String {
        app.clipboard.read().unwrap_or_default()
    }

    /// The line that makes `fakesh` print an OSC 52 copy of `text`.
    fn osc52_line(text: &str) -> String {
        format!("printf '\\033]52;c;%s\\007' {}", base64(text.as_bytes()))
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_shell_programs_osc_52_copy_reaches_the_clipboard() {
        let (_d, root, state) = dirs();
        let mut app = shell_app(&root, &state);
        app.tasks.shell = jterm::testing::fake_shell();
        app.new_shell_in_editor();
        assert!(
            app.settle(|a| screen_text(a).contains(jterm::testing::FAKE_PROMPT))
                .await,
            "the prompt:\n{}",
            screen_text(&app)
        );
        // A read first: nothing answers it and the clipboard stays empty.
        run_in_shell(&mut app, "printf '\\033]52;c;?\\007'; echo READ_DONE");
        assert!(app.settle(|a| screen_text(a).contains("READ_DONE")).await);
        assert_eq!(clipboard(&mut app), "");

        run_in_shell(&mut app, &osc52_line("héllo\nworld"));
        assert!(
            app.settle(|a| a.clipboard.copied("héllo\nworld").is_some()).await,
            "copied: {:?}",
            clipboard(&mut app)
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_tasks_osc_52_copy_reaches_the_clipboard() {
        let (_d, root, state) = dirs();
        let mut app = shell_app(&root, &state);
        app.tasks.shell = jterm::testing::fake_shell();
        let template = Template {
            name: "copy".into(),
            task: Task {
                command: osc52_line("from a task"),
                cwd: None,
                env: BTreeMap::new(),
            },
            source: Source::User,
        };
        app.start_task(&template).unwrap();
        assert!(
            app.settle(|a| a.clipboard.copied("from a task").is_some()).await,
            "copied: {:?}",
            clipboard(&mut app)
        );
    }
}

/// terminal_mouse_passthrough: a program in a shell tab sets the pointer's shape over its screen
/// with OSC 22 (the default back when it resets it); a press it was reported keeps the mouse
/// until the release, also dragged out of the screen; the wheel over a full-screen program
/// without mouse reporting (less, man) sends cursor keys.
mod terminal_mouse_passthrough {
    use crossterm::event::{MouseButton, MouseEventKind};
    use ratatui::layout::Rect;

    use crate::app::App;
    use crate::shell_tests::{dirs, draw, run_in_shell, screen_text, shell_app};
    use crate::terminal::Pointer;

    /// A fake shell in the editor area, drawn; its screen's cells.
    async fn shell(root: &std::path::Path, state: &std::path::Path) -> (App, Rect) {
        let mut app = shell_app(root, state);
        app.tasks.shell = jterm::testing::fake_shell();
        app.new_shell_in_editor();
        assert!(
            app.settle(|a| screen_text(a).contains(jterm::testing::FAKE_PROMPT))
                .await,
            "the prompt:\n{}",
            screen_text(&app)
        );
        drop(draw(&mut app, 80, 24));
        let area = app.hits.group(app.groups.active).unwrap().editor;
        (app, area)
    }

    /// Everything `keyecho` printed it read, as one hex string.
    fn echoed(app: &App) -> String {
        screen_text(app)
            .lines()
            .filter_map(|l| l.trim().strip_prefix("hex: "))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn hex(bytes: &str) -> String {
        bytes.bytes().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_programs_pointer_shape_shows_over_its_screen() {
        let (_d, root, state) = dirs();
        let (mut app, area) = shell(&root, &state).await;
        app.mouse(MouseEventKind::Moved, area.x + 2, area.y + 2);
        assert_eq!(app.pointer, Pointer::Default, "the terminal's own");
        // Taken from the output, without the mouse moving.
        run_in_shell(&mut app, "printf '\\033]22;pointer\\007'");
        assert!(
            app.settle(|a| a.pointer == Pointer::Named("pointer")).await,
            "{:?}",
            app.pointer
        );
        run_in_shell(&mut app, "printf '\\033]22;\\007'");
        assert!(app.settle(|a| a.pointer == Pointer::Default).await, "{:?}", app.pointer);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_reported_drag_out_of_the_screen_still_reaches_the_program() {
        let (_d, root, state) = dirs();
        let (mut app, area) = shell(&root, &state).await;
        run_in_shell(&mut app, "printf '\\033[?1002h\\033[?1006h'; keyecho 0");
        assert!(
            app.settle(|a| screen_text(a).contains("flags=0")).await,
            "{}",
            screen_text(&app)
        );
        let (x, y) = (area.x + 5, area.y + 3);
        app.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
        // Up onto the tab bar above the screen, released there.
        app.mouse(MouseEventKind::Drag(MouseButton::Left), x, area.y - 1);
        app.mouse(MouseEventKind::Up(MouseButton::Left), x, area.y - 1);
        let want = hex("\x1b[<0;6;4M\x1b[<32;6;1M\x1b[<0;6;1m");
        assert!(
            app.settle(|a| echoed(a) == want).await,
            "{:?} != {want:?}",
            echoed(&app)
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_wheel_sends_cursor_keys_to_a_full_screen_program() {
        let (_d, root, state) = dirs();
        let (mut app, area) = shell(&root, &state).await;
        run_in_shell(&mut app, "printf '\\033[?1049h'; keyecho 0");
        assert!(
            app.settle(|a| screen_text(a).contains("flags=0")).await,
            "{}",
            screen_text(&app)
        );
        app.mouse(MouseEventKind::ScrollUp, area.x + 2, area.y + 2);
        let want = hex("\x1b[A\x1b[A\x1b[A");
        assert!(
            app.settle(|a| echoed(a) == want).await,
            "{:?} != {want:?}",
            echoed(&app)
        );
        assert_eq!(
            app.group().active_shell().unwrap().run.screen().screen().scrollback(),
            0
        );
    }
}

/// scm_resolve_conflict: a right-click on a Source Control "Merge Changes" row offers Resolve
/// Using Ours / Theirs; either takes that side of the file whole (`git checkout --ours|--theirs`),
/// stages it as resolved and reloads the open buffer; the palette commands do the same for the
/// active file, refusing one with unsaved changes.
mod scm_resolve_conflict {
    use std::fs;
    use std::path::Path;

    use crossterm::event::{MouseButton, MouseEventKind};

    use crate::app::App;
    use crate::command::{Command, ContextMenuCommand};
    use crate::conflicts_tests::merge_repo;
    use crate::git::Change;
    use crate::git::test_repo::git;
    use crate::milestone10_tests::{dirs, file, focus_scm, open_file_app, scm_row, settle_git, settle_stage};
    use crate::scm::{RowKey, Section};

    const OURS: &str = "alpha\nOURS ONE\nbravo\ncharlie\ntwo\ndelta\necho\nOURS THREE\nfoxtrot\n";
    const THEIRS: &str = "alpha\nTHEIRS ONE\nbravo\ncharlie\ntwo\ndelta\necho\nTHEIRS THREE\nfoxtrot\n";

    async fn conflicted(app: &mut App) -> bool {
        settle_git(
            app,
            |s| matches!(s.entry(Path::new("a.txt")), Some(e) if e.unstaged == Some(Change::Conflicted)),
        )
        .await
    }

    fn text(app: &App) -> String {
        app.active_buffer().unwrap().rope.to_string()
    }

    fn message(app: &App) -> String {
        app.message.as_ref().map(|m| m.text.clone()).unwrap_or_default()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scm_resolve_conflict_right_click_resolves_using_theirs() {
        let (_d, root, state) = dirs();
        merge_repo(&root, false);
        let mut app = open_file_app(&root, &state, "a.txt");
        assert!(conflicted(&mut app).await);
        focus_scm(&mut app);
        // A right-click on the section header opens nothing.
        let (x, y) = scm_row(&mut app, &RowKey::Header(Section::MergeChanges));
        app.mouse(MouseEventKind::Down(MouseButton::Right), x, y);
        assert!(app.context_menu.is_none());
        let (x, y) = scm_row(&mut app, &file(Section::MergeChanges, "a.txt"));
        app.mouse(MouseEventKind::Down(MouseButton::Right), x, y);
        let menu = app.context_menu.as_ref().expect("the menu opens");
        let labels: Vec<_> = menu
            .items
            .iter()
            .filter_map(|i| match i {
                crate::context_menu::MenuItem::Item { label, command, .. } => Some((label.as_str(), *command)),
                crate::context_menu::MenuItem::Separator => None,
            })
            .collect();
        assert_eq!(
            labels,
            [
                ("Resolve Using Ours", Command::ResolveOurs),
                ("Resolve Using Theirs", Command::ResolveTheirs)
            ]
        );
        app.test_execute(Command::ContextMenu(ContextMenuCommand::Down));
        app.test_execute(Command::ContextMenu(ContextMenuCommand::Accept));
        assert!(app.context_menu.is_none());
        assert!(settle_stage(&mut app).await);
        assert!(app.settle(|a| text(a) == THEIRS).await, "{}", text(&app));
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), THEIRS);
        assert_eq!(git(&root, &["status", "--porcelain"]), "M  a.txt\n");
        assert!(!app.active_buffer().unwrap().is_dirty());
        assert!(
            message(&app).contains("Resolved a.txt using theirs"),
            "{}",
            message(&app)
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scm_resolve_conflict_command_takes_ours_for_the_active_file() {
        let (_d, root, state) = dirs();
        merge_repo(&root, false);
        let mut app = open_file_app(&root, &state, "a.txt");
        assert!(conflicted(&mut app).await);
        // Unsaved changes: refused, nothing touched.
        app.type_text("x");
        app.test_execute(Command::ResolveOurs);
        assert!(message(&app).contains("unsaved changes"), "{}", message(&app));
        app.test_execute(Command::Undo);
        assert!(!app.active_buffer().unwrap().is_dirty());
        app.test_execute(Command::ResolveOurs);
        assert!(settle_stage(&mut app).await);
        assert!(app.settle(|a| text(a) == OURS).await, "{}", text(&app));
        // Ours is HEAD's text: resolved, nothing left to commit for it (as `git` leaves it).
        assert_eq!(git(&root, &["status", "--porcelain"]), "");
        // No conflicts left: a second resolve says so and leaves the file.
        app.test_execute(Command::ResolveTheirs);
        assert!(message(&app).contains("has no merge conflicts"), "{}", message(&app));
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), OURS);
    }
}

/// Source Control's `↻` (`git.refresh`): a change the file watcher never reported (it is off
/// here) shows once the status is read again, and an open file changed on disk reloads.
mod scm_refresh {
    use std::fs;
    use std::path::Path;

    use crossterm::event::{MouseButton, MouseEventKind};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::{App, InitialFile};
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::git::Change;
    use crate::git::test_repo::{commit_all, git, init};
    use crate::milestone10_tests::{dirs, focus_scm, settle_git};
    use crate::workspace::Workspace;
    use crate::workspace::trust::TrustStore;

    /// A repository with `a.txt` committed and open, and no file watching.
    async fn setup() -> (tempfile::TempDir, std::path::PathBuf, App) {
        let (d, root, state) = dirs();
        init(&root);
        fs::write(root.join("a.txt"), "one\n").unwrap();
        commit_all(&root, "first");
        let ws = Workspace::load(root.clone());
        let trust = TrustStore::load(state.join("trust.toml"));
        let buffer = Buffer::open(&root.join("a.txt")).unwrap();
        let mut app = App::new(ws, trust, Some(InitialFile { buffer, goto: None }), true);
        app.test_start();
        focus_scm(&mut app);
        assert!(settle_git(&mut app, |s| s.entries.is_empty()).await);
        (d, root, app)
    }

    /// Changes jed hears nothing about: `a.txt` edited, `b.txt` added and staged.
    fn change_behind_its_back(root: &Path) {
        fs::write(root.join("a.txt"), "two\n").unwrap();
        fs::write(root.join("b.txt"), "b\n").unwrap();
        git(root, &["add", "b.txt"]);
    }

    async fn caught_up(app: &mut App) -> bool {
        let git = settle_git(app, |s| {
            matches!(s.entry(Path::new("a.txt")), Some(e) if e.unstaged == Some(Change::Modified))
                && matches!(s.entry(Path::new("b.txt")), Some(e) if e.staged == Some(Change::Added))
        })
        .await;
        git && app
            .settle(|a| a.active_buffer().is_some_and(|b| b.rope == "two\n"))
            .await
    }

    fn draw(app: &mut App) -> Terminal<TestBackend> {
        let mut term = Terminal::new(TestBackend::new(100, 28)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
        term
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scm_refresh_reads_the_status_and_open_files_again() {
        let (_d, root, mut app) = setup().await;
        change_behind_its_back(&root);
        app.test_execute(Command::ScmRefresh);
        assert!(caught_up(&mut app).await);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scm_refresh_button_on_the_title_row_refreshes() {
        let (_d, root, mut app) = setup().await;
        let term = draw(&mut app);
        let button = app.hits.scm.as_ref().expect("the view drawn").refresh;
        assert_eq!(button.y, app.hits.regions.side.unwrap().y, "on the title row");
        assert_eq!(term.backend().buffer()[(button.x, button.y)].symbol(), "↻");
        change_behind_its_back(&root);
        app.mouse(MouseEventKind::Down(MouseButton::Left), button.x, button.y);
        app.mouse(MouseEventKind::Up(MouseButton::Left), button.x, button.y);
        assert!(caught_up(&mut app).await);
    }

    /// With no repository the button is still there, and a `git init` the watcher never
    /// reported is found by the refresh.
    #[tokio::test(flavor = "multi_thread")]
    async fn scm_refresh_finds_a_repository_made_since() {
        let (_d, root, state) = dirs();
        fs::write(root.join("a.txt"), "a\n").unwrap();
        let ws = Workspace::load(root.clone());
        let trust = TrustStore::load(state.join("trust.toml"));
        let mut app = App::new(ws, trust, None, true);
        app.test_start();
        focus_scm(&mut app);
        assert!(app.settle(|a| !a.git.running()).await);
        assert!(app.git.status.is_none());
        let term = draw(&mut app);
        let button = app.hits.scm.as_ref().expect("the button's hit").refresh;
        assert_eq!(term.backend().buffer()[(button.x, button.y)].symbol(), "↻");
        init(&root);
        app.test_execute(Command::ScmRefresh);
        assert!(
            settle_git(&mut app, |s| matches!(
                s.entry(Path::new("a.txt")),
                Some(e) if e.unstaged == Some(Change::Untracked)
            ))
            .await
        );
    }
}

/// Quick task: the Source Control view's multi-select — Ctrl / Cmd+click picks files,
/// Shift+click a range, and a picked row's stage / unstage button acts on all of them.
mod scm_multi_select {
    use std::fs;

    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind as Mouse};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::{App, Prompt};
    use crate::buffer::Buffer;
    use crate::command::{Command, ScmCommand};
    use crate::scm::{RowKey, Section};
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    const DOWN: Mouse = Mouse::Down(MouseButton::Left);
    const UP: Mouse = Mouse::Up(MouseButton::Left);

    /// A repository with untracked `f00.txt` … `f03.txt`, the Source Control view focused.
    async fn app() -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&state).unwrap();
        crate::git::test_repo::init(&root);
        for i in 0..4 {
            fs::write(root.join(format!("f{i:02}.txt")), "x\n").unwrap();
        }
        let ws = Workspace::load(root.clone());
        let trust = TrustStore::load(state.join("trust.toml"));
        let buffer = Buffer::open(&root.join("f00.txt")).unwrap();
        let mut app = App::new(ws, trust, Some(crate::app::InitialFile { buffer, goto: None }), true);
        app.test_start();
        assert!(
            app.settle(|a| !a.git.running() && a.git.status.as_ref().is_some_and(|s| s.entries.len() == 4))
                .await
        );
        app.test_execute(Command::FocusScm);
        draw(&mut app);
        (dir, app)
    }

    fn draw(app: &mut App) {
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
    }

    fn file(section: Section, name: &str) -> RowKey {
        RowKey::File(section, name.into())
    }

    /// Clicks `key`'s row (on its name) with `mods` held, then draws.
    fn click_row(app: &mut App, key: &RowKey, mods: M) {
        let hit = app.hits.scm.clone().unwrap();
        let i = hit.rows.iter().position(|k| k == key).expect("the row is drawn");
        let (x, y) = (hit.list.x + 5, hit.list.y + i as u16);
        app.mouse_with(DOWN, x, y, mods);
        app.mouse_with(UP, x, y, mods);
        draw(app);
    }

    /// Clicks the stage / unstage button drawn on `key`'s row.
    fn click_button(app: &mut App, key: &RowKey) {
        let hit = app.hits.scm.clone().unwrap();
        let (r, ..) = hit
            .buttons
            .iter()
            .find(|(_, k, _)| k == key)
            .expect("a button on the row");
        let (x, y) = (r.x, r.y);
        app.mouse(DOWN, x, y);
        app.mouse(UP, x, y);
    }

    fn staged(app: &App) -> Vec<String> {
        let status = app.git.status.as_ref().unwrap();
        status
            .entries
            .iter()
            .filter(|e| e.staged.is_some())
            .map(|e| e.path.display().to_string())
            .collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scm_multi_select_ctrl_click_picks_and_the_button_stages_them_all() {
        let (_dir, mut app) = app().await;
        click_row(&mut app, &file(Section::Changes, "f00.txt"), M::NONE);
        click_row(&mut app, &file(Section::Changes, "f02.txt"), M::CONTROL);
        click_row(&mut app, &file(Section::Changes, "f03.txt"), M::SUPER);
        // Ctrl+click on a picked file takes it out again.
        click_row(&mut app, &file(Section::Changes, "f03.txt"), M::CONTROL);
        assert!(app.scm.is_picked(&file(Section::Changes, "f00.txt")));
        assert!(!app.scm.is_picked(&file(Section::Changes, "f03.txt")));
        click_button(&mut app, &file(Section::Changes, "f02.txt"));
        assert!(
            app.settle(|a| staged(a) == ["f00.txt", "f02.txt"]).await,
            "{:?}",
            staged(&app)
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scm_multi_select_shift_click_picks_a_range_and_the_button_unstages_them_all() {
        let (_dir, mut app) = app().await;
        app.test_execute(Command::StageAll);
        assert!(app.settle(|a| staged(a).len() == 4).await);
        draw(&mut app);
        click_row(&mut app, &file(Section::Staged, "f01.txt"), M::NONE);
        click_row(&mut app, &file(Section::Staged, "f03.txt"), M::SHIFT);
        for (name, picked) in [
            ("f00.txt", false),
            ("f01.txt", true),
            ("f02.txt", true),
            ("f03.txt", true),
        ] {
            assert_eq!(app.scm.is_picked(&file(Section::Staged, name)), picked, "{name}");
        }
        click_button(&mut app, &file(Section::Staged, "f01.txt"));
        assert!(app.settle(|a| staged(a) == ["f00.txt"]).await, "{:?}", staged(&app));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scm_multi_select_discard_button_asks_once_for_all_picked_files() {
        let (_dir, mut app) = app().await;
        click_row(&mut app, &file(Section::Changes, "f01.txt"), M::NONE);
        click_row(&mut app, &file(Section::Changes, "f03.txt"), M::CONTROL);
        let hit = app.hits.scm.clone().unwrap();
        let key = file(Section::Changes, "f03.txt");
        let (r, _) = hit.discards.iter().find(|(_, k)| *k == key).expect("a discard button");
        let (x, y) = (r.x, r.y);
        app.mouse(DOWN, x, y);
        app.mouse(UP, x, y);
        let workdir = app.git.status.as_ref().unwrap().repo.workdir.clone();
        let want = vec![workdir.join("f01.txt"), workdir.join("f03.txt")];
        assert!(
            matches!(&app.prompt, Some(Prompt::ConfirmDiscard { files, trash: 2, .. }) if *files == want),
            "{:?}",
            app.prompt.is_some()
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scm_multi_select_stage_saves_a_dirty_picked_file_first_then_stages_only_the_picked() {
        let (dir, mut app) = app().await;
        // f00.txt is open: an unsaved edit in it.
        app.test_execute(Command::Scm(ScmCommand::FocusEditor));
        app.type_text("y");
        assert!(app.active_buffer().unwrap().is_dirty());
        app.test_execute(Command::FocusScm);
        draw(&mut app);
        click_row(&mut app, &file(Section::Changes, "f00.txt"), M::NONE);
        click_row(&mut app, &file(Section::Changes, "f02.txt"), M::CONTROL);
        click_button(&mut app, &file(Section::Changes, "f02.txt"));
        assert!(matches!(
            &app.prompt,
            Some(Prompt::SaveBeforeStageAll { buffers, files, all: false })
                if buffers.len() == 1 && files.len() == 2
        ));
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| crate::ui::render(f, &mut app)).unwrap();
        let screen: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(screen.contains("before staging the selected files?"), "{screen}");
        app.press(K::Char('s'), M::NONE);
        assert!(
            app.settle(|a| staged(a) == ["f00.txt", "f02.txt"]).await,
            "{:?}",
            staged(&app)
        );
        let root = workspace::normalize(dir.path()).join("proj");
        assert_eq!(fs::read_to_string(root.join("f00.txt")).unwrap(), "yx\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scm_multi_select_unpicking_moves_the_selection_so_the_commands_act_on_the_rest() {
        let (_dir, mut app) = app().await;
        click_row(&mut app, &file(Section::Changes, "f00.txt"), M::NONE);
        click_row(&mut app, &file(Section::Changes, "f02.txt"), M::CONTROL);
        click_row(&mut app, &file(Section::Changes, "f03.txt"), M::CONTROL);
        click_row(&mut app, &file(Section::Changes, "f03.txt"), M::CONTROL);
        // Discard from the keys: the two still picked, not the file just dropped.
        app.test_execute(Command::DiscardChanges);
        let workdir = app.git.status.as_ref().unwrap().repo.workdir.clone();
        let want = vec![workdir.join("f00.txt"), workdir.join("f02.txt")];
        assert!(
            matches!(&app.prompt, Some(Prompt::ConfirmDiscard { files, .. }) if *files == want),
            "{:?}",
            app.prompt.is_some()
        );
        app.press(K::Esc, M::NONE);
        assert!(app.prompt.is_none());
        app.test_execute(Command::StageFile);
        assert!(
            app.settle(|a| staged(a) == ["f00.txt", "f02.txt"]).await,
            "{:?}",
            staged(&app)
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scm_multi_select_a_key_move_or_a_plain_click_drops_the_picks() {
        let (_dir, mut app) = app().await;
        let (f00, f01, f02) = (
            file(Section::Changes, "f00.txt"),
            file(Section::Changes, "f01.txt"),
            file(Section::Changes, "f02.txt"),
        );
        click_row(&mut app, &f00, M::NONE);
        click_row(&mut app, &f01, M::SHIFT);
        assert!(app.scm.is_picked(&f00) && app.scm.is_picked(&f01));
        app.test_execute(Command::Scm(ScmCommand::Down));
        assert!(!app.scm.is_picked(&f00) && !app.scm.is_picked(&f01));
        draw(&mut app);
        click_row(&mut app, &f00, M::NONE);
        click_row(&mut app, &f02, M::CONTROL);
        assert!(app.scm.is_picked(&f02));
        click_row(&mut app, &f01, M::NONE);
        assert!(!app.scm.is_picked(&f00) && !app.scm.is_picked(&f02));
    }
}

/// Quick task: the Explorer's right-click menu, and its Rename… taking a name with `/` as a path
/// from the entry's folder (the folders made on the way, the open tab following the file).
mod explorer_rename_menu {
    use std::fs;

    use crossterm::event::{KeyCode as K, KeyModifiers as M, MouseButton, MouseEventKind as Mouse};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::{App, Focus};
    use crate::buffer::Buffer;
    use crate::command::{Command, ContextMenuCommand, ExplorerCommand as X};
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    fn draw(app: &mut App) {
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
    }

    fn right_click(app: &mut App, path: &std::path::Path) {
        draw(app);
        let i = app.explorer.rows().iter().position(|r| r.entry.path == path).unwrap();
        let rows = app.hits.explorer_rows;
        let y = rows.y + (i - app.explorer.scroll) as u16;
        app.mouse(Mouse::Down(MouseButton::Right), rows.x + 2, y);
    }

    fn commands(app: &App) -> Vec<Command> {
        let menu = app.context_menu.as_ref().expect("the row's menu");
        menu.items.iter().filter_map(|i| i.runnable()).collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn explorer_rename_menu_renames_to_a_nested_path() {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(&state).unwrap();
        fs::write(root.join("src/a.txt"), "a\n").unwrap();
        let trust = TrustStore::load(state.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.clone()), trust, None, true);
        app.test_start();
        app.test_open(Buffer::open(&root.join("src/a.txt")).unwrap());
        app.test_execute(Command::FocusExplorer);
        let (src, a) = (root.join("src"), root.join("src/a.txt"));
        assert!(app.settle(|app| app.explorer.find(&src).is_some()).await, "root listed");
        app.explorer.selected = Some(src.clone());
        app.test_execute(Command::Explorer(X::Right));
        assert!(app.settle(|app| app.explorer.find(&a).is_some()).await, "src listed");

        // A folder's menu: its folder items, Rename and Delete, no file history.
        right_click(&mut app, &src);
        let dir_items = commands(&app);
        for c in [X::NewFile, X::NewFolder, X::FindInFolder, X::Rename, X::Delete] {
            assert!(dir_items.contains(&Command::Explorer(c)), "{c:?}");
        }
        assert!(!dir_items.contains(&Command::Explorer(X::ShowHistory)));
        app.test_execute(Command::ContextMenu(ContextMenuCommand::Close));

        // A file's row: selected, the explorer focused, Rename… opens the field on its name.
        right_click(&mut app, &a);
        assert_eq!(app.explorer.selected.as_deref(), Some(a.as_path()));
        assert_eq!(app.ui.focus, Focus::SidePanel);
        assert!(commands(&app).contains(&Command::Explorer(X::ShowHistory)));
        app.test_pick_menu(Command::Explorer(X::Rename));
        assert!(app.context_menu.is_none());
        assert_eq!(app.inline_rename.as_ref().map(|r| r.field.text.as_str()), Some("a.txt"));
        for _ in 0.."a.txt".len() {
            app.press(K::Backspace, M::NONE);
        }
        app.type_text("sub/dir/b.txt");
        app.press(K::Enter, M::NONE);

        // Moved under src/, its folders made, the tab following it, the new row revealed.
        let to = root.join("src/sub/dir/b.txt");
        assert!(
            app.settle(|app| app.buffers.iter().any(|(_, b)| b.path == to) && app.explorer.find(&to).is_some())
                .await,
            "renamed and revealed"
        );
        assert_eq!(fs::read_to_string(&to).unwrap(), "a\n");
        assert!(!a.exists());
        assert!(app.message.is_none(), "{:?}", app.message.as_ref().map(|m| &m.text));
    }
}
mod close_others_all {
    //! The editor tab menu's Close Others / Close All: tabs that need no prompt close at once,
    //! the unsaved ones are asked about one by one, left to right, and Cancel stops there.
    use std::fs;

    use crossterm::event::{KeyCode as K, KeyModifiers as M};

    use crate::app::{App, Prompt};
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    fn name(app: &App, id: crate::buffer::BufferId) -> Option<String> {
        Some(app.buffers.get(id)?.path.file_name()?.to_string_lossy().into_owned())
    }

    fn names(app: &App) -> Vec<String> {
        app.group().tabs.iter().filter_map(|t| name(app, t.buffer()?)).collect()
    }

    fn asked_about(app: &App) -> Option<String> {
        match app.prompt {
            Some(Prompt::SaveBeforeClose { buffer, .. }) => name(app, buffer),
            _ => None,
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn close_others_and_close_all_ask_about_unsaved_tabs_in_turn() {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&state).unwrap();
        let trust = TrustStore::load(state.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.clone()), trust, None, true);
        app.test_start();
        for file in ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"] {
            fs::write(root.join(file), "x\n").unwrap();
            app.test_open(Buffer::open(&root.join(file)).unwrap());
        }
        // a, c and e unsaved; b active.
        for i in [0, 2, 4] {
            app.group_mut().active = i;
            app.type_text("1");
        }
        app.group_mut().active = 1;

        // Close Others: d closes at once, then a is asked about; Don't Save moves on to c.
        app.test_execute(Command::CloseOtherTabs);
        assert_eq!(asked_about(&app).as_deref(), Some("a.txt"));
        assert_eq!(names(&app), ["a.txt", "b.txt", "c.txt", "e.txt"]);
        app.press(K::Char('d'), M::NONE);
        assert_eq!(asked_about(&app).as_deref(), Some("c.txt"));
        // Cancel stops the batch: c and e stay, nothing more is asked.
        app.press(K::Esc, M::NONE);
        assert!(app.prompt.is_none());
        assert_eq!(names(&app), ["b.txt", "c.txt", "e.txt"]);

        // Close All: b closes, c is asked about; Save writes it, then e is asked about.
        app.test_execute(Command::CloseAllTabs);
        assert_eq!(asked_about(&app).as_deref(), Some("c.txt"));
        assert_eq!(names(&app), ["c.txt", "e.txt"]);
        app.press(K::Char('s'), M::NONE);
        assert!(
            app.settle(|app| asked_about(app).as_deref() == Some("e.txt")).await,
            "asked about e"
        );
        assert_eq!(fs::read_to_string(root.join("c.txt")).unwrap(), "1x\n");
        app.press(K::Char('d'), M::NONE);
        assert!(app.prompt.is_none());
        assert!(app.group().tabs.is_empty());
        assert_eq!(fs::read_to_string(root.join("e.txt")).unwrap(), "x\n");
    }

    /// An app with `files` (each "x\n") open in one group, the first `dirty` of them unsaved.
    fn open_files(files: &[&str], dirty: usize) -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&state).unwrap();
        let trust = TrustStore::load(state.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.clone()), trust, None, true);
        app.test_start();
        for file in files {
            fs::write(root.join(file), "x\n").unwrap();
            app.test_open(Buffer::open(&root.join(file)).unwrap());
        }
        for i in 0..dirty {
            app.group_mut().active = i;
            app.type_text("1");
        }
        (dir, app)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_unsaved_file_shown_in_another_group_closes_without_asking() {
        let (_dir, mut app) = open_files(&["a.txt", "b.txt"], 2);
        // b (unsaved) is also shown in a second group.
        app.group_mut().active = 1;
        app.test_execute(Command::SplitRight);
        let second = app.groups.active;
        app.test_execute(Command::FocusGroup(1));
        assert_ne!(app.groups.active, second);
        // Close All in the first: b closes at once, not after a's question; Cancel keeps a only.
        app.test_execute(Command::CloseAllTabs);
        assert_eq!(asked_about(&app).as_deref(), Some("a.txt"));
        assert_eq!(names(&app), ["a.txt"]);
        app.press(K::Esc, M::NONE);
        assert!(app.prompt.is_none());
        assert_eq!(names(&app), ["a.txt"]);
        assert_eq!(app.buffers.dirty().len(), 2, "both kept their edits");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_single_close_drops_what_is_left_of_a_stalled_batch() {
        let (_dir, mut app) = open_files(&["a.txt", "b.txt", "c.txt"], 3);
        // a can't be saved: Save stops the batch with b still to ask about.
        let a = app.group().tabs[0].buffer().unwrap();
        app.buffers.get_mut(a).unwrap().read_only = Some("locked".into());
        app.test_execute(Command::CloseAllTabs);
        assert_eq!(asked_about(&app).as_deref(), Some("a.txt"));
        app.press(K::Char('s'), M::NONE);
        assert!(app.prompt.is_none(), "the save failed");
        assert_eq!(names(&app), ["a.txt", "b.txt", "c.txt"]);
        // Closing c on its own asks about c only; Don't Save closes it and asks nothing more.
        app.group_mut().active = 2;
        app.test_execute(Command::CloseTab);
        assert_eq!(asked_about(&app).as_deref(), Some("c.txt"));
        app.press(K::Char('d'), M::NONE);
        assert!(app.prompt.is_none(), "b isn't asked about");
        assert_eq!(names(&app), ["a.txt", "b.txt"]);
    }
}

/// terminal_focus_reports: a program in a shell tab that turned focus reporting on (1004) is sent
/// `CSI O` when its tab loses the focus or the window does, and `CSI I` when it gets it back.
mod terminal_focus_reports {
    use crate::command::Command;
    use crate::shell_tests::{dirs, run_in_shell, screen_text, shell_app};

    #[tokio::test(flavor = "multi_thread")]
    async fn focus_reports_follow_the_tab_and_the_window() {
        let (_d, root, state) = dirs();
        let mut app = shell_app(&root, &state);
        app.tasks.shell = jterm::testing::fake_shell();
        app.new_shell_in_editor();
        assert!(
            app.settle(|a| screen_text(a).contains(jterm::testing::FAKE_PROMPT))
                .await,
            "the prompt:\n{}",
            screen_text(&app)
        );
        // Everything keyecho printed it read (its tab need not be the active one).
        let echoed = |app: &crate::app::App| {
            let text = app.shell_tabs().next().unwrap().run.screen().screen().contents();
            text.lines()
                .filter_map(|l| l.trim().strip_prefix("hex: "))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let write = |app: &crate::app::App, bytes: &[u8]| app.shell_tabs().next().unwrap().run.write(bytes);
        let started = |n: usize| move |a: &crate::app::App| screen_text(a).matches("flags=0").count() == n;
        let switch = |app: &mut crate::app::App| {
            app.test_execute(Command::NewUntitledFile);
            app.test_execute(Command::PrevTab);
            app.test_focus_lost();
            app.test_focus_gained();
        };
        // Turned on and off again: nothing reaches the program before the `x` that follows.
        run_in_shell(&mut app, "printf '\\033[?1004h\\033[?1004l'; keyecho 0");
        assert!(app.settle(started(1)).await, "{}", screen_text(&app));
        switch(&mut app);
        assert!(write(&app, b"x"));
        assert!(app.settle(|a| !echoed(a).is_empty()).await, "{}", screen_text(&app));
        assert_eq!(echoed(&app), "78", "no reports without 1004");
        assert!(write(&app, b"q"));
        assert!(
            app.settle(|a| screen_text(a).contains("bye")).await,
            "{}",
            screen_text(&app)
        );
        run_in_shell(&mut app, "printf '\\033[?1004h'; keyecho 0");
        assert!(app.settle(started(2)).await, "{}", screen_text(&app));
        switch(&mut app);
        let want = "78 1b 5b 4f 1b 5b 49 1b 5b 4f 1b 5b 49";
        assert!(
            app.settle(|a| echoed(a) == want).await,
            "{:?} != {want:?}",
            echoed(&app)
        );
    }
}

mod keyboard_protocol {
    //! The start-up warning about the kitty keyboard protocol: a terminal without it says so,
    //! while jed-gui has no terminal and must not say it (or anything else that implies a broken
    //! keyboard) — and keys type in both.

    use std::path::Path;

    use crossterm::event::{KeyCode, KeyModifiers};

    use crate::Loaded;
    use crate::app::{App, Level};
    use crate::buffer::Buffer;
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    const WARNING: &str = "Terminal lacks the kitty keyboard protocol: some keys won't work. Quit with Ctrl+Q";

    /// A workspace app over `dir` with one untitled tab, built as a terminal without the protocol.
    fn legacy_app(dir: &Path) -> App {
        let root = workspace::normalize(dir);
        let ws = Workspace::load(root.clone());
        let trust = TrustStore::load(root.join("trust.toml"));
        let initial = Some(crate::app::InitialFile {
            buffer: Buffer::from_str("one\n"),
            goto: None,
        });
        App::new(ws, trust, initial, false)
    }

    #[test]
    fn keyboard_protocol_legacy_terminal_warns_and_still_types() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = legacy_app(dir.path());
        let message = app.message.as_ref().expect("the warning is shown at start-up");
        assert_eq!(
            (message.level, message.text.as_str()),
            (Level::Warning, WARNING),
            "the terminal warning is shown in the status bar"
        );
        // The warning is for the user, not the keys: typing still goes through.
        app.press(KeyCode::Char('x'), KeyModifiers::NONE);
        app.press(KeyCode::Char('y'), KeyModifiers::NONE);
        let text = app.active_buffer().expect("a text tab").rope.to_string();
        assert!(text.contains("xy"), "typed keys reach the buffer: {text:?}");
    }

    #[test]
    fn keyboard_protocol_gui_has_no_warning_and_types() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "one\n").unwrap();
        let mut app = Loaded::scratch(dir.path(), Some(&file)).unwrap().into_app_gui();
        assert!(
            app.message.is_none(),
            "no terminal, no terminal warning: {:?}",
            app.message.as_ref().map(|m| &m.text)
        );
        app.press(KeyCode::Char('x'), KeyModifiers::NONE);
        app.press(KeyCode::Char('y'), KeyModifiers::NONE);
        let text = app.active_buffer().expect("a text tab").rope.to_string();
        assert!(text.contains("xy"), "typed keys reach the buffer: {text:?}");
    }
}

mod replace_untouched_tab {
    //! With `replace_untouched_tab` on, opening another file closes the active tab first when
    //! its file was never edited or saved since it opened; an edited (even if undone) or saved
    //! one stays. Off (the default), every open adds a tab.
    use std::fs;
    use std::path::Path;

    use crate::app::App;
    use crate::command::Command;
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    fn names(app: &App) -> Vec<String> {
        let name = |id| Some(app.buffers.get(id)?.name());
        app.group().tabs.iter().filter_map(|t| name(t.buffer()?)).collect()
    }

    async fn open(app: &mut App, root: &Path, file: &str, tabs: &[&str]) {
        app.test_open_file(root.join(file));
        assert!(
            app.settle(|a| names(a) == tabs).await,
            "after opening {file}: {:?}",
            names(app)
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn replace_untouched_tab_closes_only_unedited_unsaved_tabs() {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&state).unwrap();
        for f in ["a.txt", "b.txt", "c.txt", "d.txt"] {
            fs::write(root.join(f), "x\n").unwrap();
        }
        let trust = TrustStore::load(state.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.clone()), trust, None, true);
        app.test_start();

        // Off (the default): every open adds a tab.
        open(&mut app, &root, "a.txt", &["a.txt"]).await;
        open(&mut app, &root, "b.txt", &["a.txt", "b.txt"]).await;
        app.test_execute(Command::CloseAllTabs);
        assert!(app.group().tabs.is_empty());

        // On: a is only looked at, so b takes its place.
        app.settings.replace_untouched_tab = true;
        open(&mut app, &root, "a.txt", &["a.txt"]).await;
        open(&mut app, &root, "b.txt", &["b.txt"]).await;
        // b edited and the edit undone: still touched, so it stays.
        app.type_text("1");
        app.test_execute(Command::Undo);
        open(&mut app, &root, "c.txt", &["b.txt", "c.txt"]).await;
        // c saved (unchanged): it stays too.
        app.test_execute(Command::Save);
        assert!(
            app.settle(|a| a.active_buffer().is_some_and(|b| !b.save_in_flight()))
                .await
        );
        open(&mut app, &root, "d.txt", &["b.txt", "c.txt", "d.txt"]).await;
        // Switching to a tab already open closes nothing.
        open(&mut app, &root, "b.txt", &["b.txt", "c.txt", "d.txt"]).await;
        // d, untouched, goes once another file opens from it, and can be reopened.
        app.group_mut().active = 2;
        open(&mut app, &root, "a.txt", &["b.txt", "c.txt", "a.txt"]).await;
        app.test_execute(Command::ReopenClosedTab);
        let reopened = app.settle(|a| names(a).iter().any(|n| n == "d.txt")).await;
        assert!(reopened, "{:?}", names(&app));
    }

    /// The app on `<tmp>/proj` with `a.txt` and `b.txt`, the setting on.
    fn started(dir: &tempfile::TempDir) -> (App, std::path::PathBuf, std::path::PathBuf) {
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&state).unwrap();
        fs::write(root.join("a.txt"), "x\n").unwrap();
        fs::write(root.join("b.txt"), "y\n").unwrap();
        let trust = TrustStore::load(state.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.clone()), trust, None, true);
        app.state_dir = Some(state.clone());
        app.test_start();
        app.settings.replace_untouched_tab = true;
        (app, root, state)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn replace_untouched_tab_keeps_an_untitled_tab() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root, _) = started(&dir);
        app.test_execute(Command::NewUntitledFile);
        app.test_open_file(root.join("a.txt"));
        let opened = app.settle(|a| a.group().tabs.len() == 2).await;
        assert!(opened, "the untitled tab stays: {} tabs", app.group().tabs.len());
        assert_eq!(names(&app), ["Untitled-1", "a.txt"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn replace_untouched_tab_also_when_the_file_is_open_in_another_group() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root, _) = started(&dir);
        open(&mut app, &root, "a.txt", &["a.txt"]).await;
        let left = app.groups.active;
        app.test_execute(Command::SplitRight);
        assert_ne!(app.groups.active, left);
        // The right group's copy of a is untouched too: b replaces it there.
        open(&mut app, &root, "b.txt", &["b.txt"]).await;
        // Back on the left, b is already loaded (shown on the right): a still makes way for it.
        app.groups.active = left;
        open(&mut app, &root, "b.txt", &["b.txt"]).await;
        assert!(
            app.buffers.find_path(&root.join("a.txt")).is_none(),
            "a's buffer is dropped"
        );
    }

    /// Restoring a backup opens its file with an edit to come: that open never replaces a tab
    /// (it could close another restore's buffer before its backup landed, and reopen it again).
    #[tokio::test(flavor = "multi_thread")]
    async fn replace_untouched_tab_not_by_backup_restores() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, root, state) = started(&dir);
        let open_now =
            |app: &mut App, name: &str| app.test_open(crate::buffer::Buffer::open(&root.join(name)).unwrap());
        open_now(&mut app, "b.txt");
        app.type_text("B");
        app.test_backup_tick(crate::backup::INTERVAL);
        assert!(app.settle(|a| !a.backups.busy()).await, "the backup job ends");
        drop(app);

        // The next start (no session: not quit) offers b's backup, with a open and untouched.
        let trust = TrustStore::load(state.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.clone()), trust, None, true);
        app.state_dir = Some(state.clone());
        app.test_start();
        app.settings.replace_untouched_tab = true;
        open_now(&mut app, "a.txt");
        let offered = app
            .settle(|a| matches!(a.prompt, Some(crate::app::Prompt::RestoreBackups)))
            .await;
        assert!(offered, "the restore prompt");
        app.press(
            crossterm::event::KeyCode::Char('r'),
            crossterm::event::KeyModifiers::NONE,
        );
        let restored = app
            .settle(|a| {
                let b = a.buffers.find_path(&root.join("b.txt"));
                a.backups.restoring() == 0 && b.and_then(|id| a.buffers.get(id)).is_some_and(|b| b.is_dirty())
            })
            .await;
        assert!(restored, "b restored: {:?}", names(&app));
        assert_eq!(names(&app), ["a.txt", "b.txt"], "a stays");
    }
}

mod scratch_file_path {
    //! `Loaded::scratch` opens its file under the normalized dir, as the workspace root is: given
    //! a path through a link (macOS's temp dir `/var/…` is one to `/private/var/…`), the file
    //! still sits under the root, so git state finds it.

    #[cfg(unix)]
    #[test]
    fn scratch_file_path_opens_the_file_under_the_normalized_root() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real");
        std::fs::create_dir(&real).unwrap();
        std::fs::write(real.join("a.txt"), "x\n").unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let loaded = crate::Loaded::scratch(&link, Some(&link.join("a.txt"))).unwrap();
        let path = &loaded.initial.as_ref().expect("the file is open").buffer.path;
        assert!(
            path.starts_with(&loaded.workspace.root),
            "{} under {}",
            path.display(),
            loaded.workspace.root.display()
        );
    }
}

mod open_order {
    //! Opens finishing out of order: the file asked for last ends up active, whatever order the
    //! reads finish in; an earlier request's file still gets its tab, beside the active one.
    use std::fs;
    use std::path::Path;

    use crate::app::{App, Focus};
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    fn names(app: &App) -> Vec<String> {
        let name = |id| Some(app.buffers.get(id)?.name());
        app.group().tabs.iter().filter_map(|t| name(t.buffer()?)).collect()
    }

    fn active(app: &App) -> Option<String> {
        app.active_buffer().map(|b| b.name())
    }

    fn app_on(root: &Path, state: &Path, files: &[&str]) -> App {
        fs::create_dir_all(root).unwrap();
        fs::create_dir_all(state).unwrap();
        for f in files {
            fs::write(root.join(f), format!("{f}\n")).unwrap();
        }
        let trust = TrustStore::load(state.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.to_path_buf()), trust, None, true);
        app.test_start();
        app
    }

    /// first.txt then later.txt asked for, later.txt's read finishing first: later.txt stays
    /// active and first.txt opens beside it.
    #[tokio::test(flavor = "multi_thread")]
    async fn open_order_the_last_requested_file_stays_active() {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        let mut app = app_on(&root, &state, &["first.txt", "later.txt"]);
        let (first, later) = (root.join("first.txt"), root.join("later.txt"));
        app.test_open_file(first.clone());
        app.test_open_file(later.clone());
        // The focus moves off the editor before first.txt's read arrives: it stays there.
        let moved = |app: &mut App, path: &Path| {
            if path.ends_with("first.txt") {
                app.ui.focus = Focus::SidePanel;
            }
        };
        assert!(
            app.test_opened_in_order(&[later, first], moved).await,
            "both reads arrived"
        );
        assert_eq!(active(&app).as_deref(), Some("later.txt"));
        assert_eq!(names(&app), ["later.txt", "first.txt"]);
        assert_eq!(app.ui.focus, Focus::SidePanel, "the late read took the focus");
    }

    /// A binary file's late read: its hex tab opens beside the active one, which stays active
    /// and keeps the focus.
    #[tokio::test(flavor = "multi_thread")]
    async fn open_order_a_late_binary_read_opens_its_hex_tab_behind() {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        let mut app = app_on(&root, &state, &["later.txt"]);
        let (first, later) = (root.join("first.bin"), root.join("later.txt"));
        fs::write(&first, [0u8, 1, 2, 0xff, 0]).unwrap();
        app.test_open_file(first.clone());
        app.test_open_file(later.clone());
        let moved = |app: &mut App, path: &Path| {
            if path.ends_with("first.bin") {
                app.ui.focus = Focus::SidePanel;
            }
        };
        assert!(
            app.test_opened_in_order(&[later, first.clone()], moved).await,
            "both reads arrived"
        );
        assert_eq!(active(&app).as_deref(), Some("later.txt"));
        assert!(app.group().find_hex(&first).is_some(), "first.bin's hex tab opened");
        assert_eq!(app.group().tabs.len(), 2);
        assert_eq!(app.ui.focus, Focus::SidePanel, "the late read took the focus");
    }

    /// An open file shown at once (no read) while another file's read is in flight: the read
    /// finishing later doesn't take the tab from it.
    #[tokio::test(flavor = "multi_thread")]
    async fn open_order_a_file_shown_at_once_beats_an_earlier_read() {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        let mut app = app_on(&root, &state, &["a.txt", "b.txt", "c.txt"]);
        let (a, b, c) = (root.join("a.txt"), root.join("b.txt"), root.join("c.txt"));
        app.test_open_file(a.clone());
        app.test_open_file(b.clone());
        assert!(
            app.test_opened_in_order(&[a.clone(), b], |_, _| {}).await,
            "a's and b's reads arrived"
        );
        assert_eq!(names(&app), ["a.txt", "b.txt"]);
        app.test_open_file(c.clone());
        app.test_open_file(a);
        assert_eq!(active(&app).as_deref(), Some("a.txt"));
        assert!(app.test_opened_in_order(&[c], |_, _| {}).await, "c's read arrived");
        assert_eq!(active(&app).as_deref(), Some("a.txt"));
        assert_eq!(names(&app), ["a.txt", "c.txt", "b.txt"]);
    }
}

/// search_history: Up / Down in the Search view's query (its last 50 committed searches, kept in
/// the session) and in the find widget (in memory only), on a text tab and a hex tab.
mod search_history {
    use std::fs;
    use std::path::Path;
    use std::time::Instant;

    use crossterm::event::{MouseButton, MouseEventKind as Mouse};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use crate::app::{App, Focus};
    use crate::buffer::Buffer;
    use crate::command::{Command, FindCommand as F, SearchCommand as S};
    use crate::field::TextField;
    use crate::query_history::MAX;
    use crate::search_view::{DEBOUNCE, Input};
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    fn project() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&state).unwrap();
        fs::write(root.join("a.txt"), "alpha beta gamma\nalpha\n").unwrap();
        fs::write(root.join("bin.dat"), b"alpha\0beta\0alpha").unwrap();
        (dir, root, state)
    }

    fn open_app(root: &Path, state: &Path, sessions: bool) -> App {
        let ws = Workspace::load(root.to_path_buf());
        let trust = TrustStore::load(state.join("trust.toml"));
        let initial = crate::app::InitialFile {
            buffer: Buffer::open(&root.join("a.txt")).unwrap(),
            goto: None,
        };
        let mut app = App::new(ws, trust, Some(initial), true);
        if sessions {
            app.state_dir = Some(state.to_path_buf());
        }
        app.test_start();
        app.test_plain_whitespace();
        app
    }

    fn draw(app: &mut App) {
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| crate::ui::render(f, app)).unwrap();
    }

    /// Fires the debounce and waits for the search of the query to finish.
    async fn finish(app: &mut App) {
        app.search_tick(Instant::now() + DEBOUNCE);
        let want = app.search_view.query();
        assert!(
            app.settle(|a| a.search.as_ref().is_some_and(|r| r.done && r.query == want))
                .await,
            "the search of {want:?}"
        );
    }

    /// Types `q` into the Search view's query (replacing it) and lets the debounced search run.
    async fn typed(app: &mut App, q: &str) {
        app.test_execute(Command::FindInFiles);
        app.search_view.query = TextField::new(String::new());
        app.type_text(q);
        finish(app).await;
    }

    /// `typed`, then Enter.
    async fn committed(app: &mut App, q: &str) {
        typed(app, q).await;
        app.test_execute(Command::Search(S::Refresh));
    }

    fn entries(app: &App) -> Vec<String> {
        app.search_view.history.entries().to_vec()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn up_and_down_step_through_searches_then_the_draft_then_the_results() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state, false);
        committed(&mut app, "alpha").await;
        committed(&mut app, "beta").await;
        typed(&mut app, "gam").await;
        // Up / Down are routed from the keys once.
        app.press_bound(Command::Search(S::HistoryOlder));
        assert_eq!(app.search_view.query.text, "beta");
        assert_eq!(app.search_view.query.cursor, 4, "the caret at the end");
        finish(&mut app).await;
        app.test_execute(Command::Search(S::HistoryOlder));
        assert_eq!(app.search_view.query.text, "alpha");
        app.test_execute(Command::Search(S::HistoryOlder));
        assert_eq!(app.search_view.query.text, "alpha", "nothing older");
        app.test_execute(Command::Search(S::HistoryNewer));
        assert_eq!(app.search_view.query.text, "beta");
        app.test_execute(Command::Search(S::HistoryNewer));
        assert_eq!(app.search_view.query.text, "gam", "back to the draft");
        finish(&mut app).await;
        assert!(!app.search_view.list_focused);
        app.press_bound(Command::Search(S::HistoryNewer));
        assert!(app.search_view.list_focused, "Down again focuses the results");
        assert_eq!(app.search_view.query.text, "gam");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_query_only_debounced_is_not_recorded() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state, false);
        typed(&mut app, "al").await;
        app.type_text("pha");
        finish(&mut app).await;
        assert!(entries(&app).is_empty(), "debounced searches aren't commits");
        app.test_execute(Command::Search(S::Refresh));
        assert_eq!(entries(&app), ["alpha"]);
        // Edited after the search ran: Esc doesn't commit text no search ran for.
        app.type_text("x");
        app.test_execute(Command::Search(S::FocusEditor));
        assert_eq!(entries(&app), ["alpha"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn focus_leaving_the_view_and_opening_a_result_record() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state, false);
        typed(&mut app, "beta").await;
        draw(&mut app);
        // A click in the editor (the side panel is to the left).
        app.mouse(Mouse::Down(MouseButton::Left), 80, 5);
        app.mouse(Mouse::Up(MouseButton::Left), 80, 5);
        assert_eq!(app.ui.focus, Focus::Editor);
        assert_eq!(entries(&app), ["beta"]);
        typed(&mut app, "gamma").await;
        app.test_execute(Command::Search(S::FocusEditor));
        assert_eq!(entries(&app), ["gamma", "beta"]);
        typed(&mut app, "alpha").await;
        app.test_execute(Command::Search(S::NextResult));
        assert_eq!(entries(&app), ["alpha", "gamma", "beta"]);
        // A command run by a frontend (jed-gui's menus and pointer go through `input_turn`, not
        // `handle_event`) that moves the focus away commits too.
        typed(&mut app, "delta").await;
        assert_eq!(app.ui.focus, Focus::SidePanel, "the Search view has the keys");
        app.run_command(Command::FocusGroup(1));
        assert_eq!(app.ui.focus, Focus::Editor);
        assert_eq!(entries(&app), ["delta", "alpha", "gamma", "beta"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_repeated_query_moves_to_the_front() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state, false);
        for q in ["alpha", "beta", "alpha"] {
            committed(&mut app, q).await;
        }
        assert_eq!(entries(&app), ["alpha", "beta"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_history_holds_at_most_fifty() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state, false);
        for i in 0..MAX + 5 {
            committed(&mut app, &format!("q{i}")).await;
        }
        let e = entries(&app);
        assert_eq!(e.len(), MAX);
        assert_eq!(e[0], format!("q{}", MAX + 4));
        assert_eq!(e[MAX - 1], "q5", "the oldest five dropped");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn typing_ends_browsing() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state, false);
        committed(&mut app, "alpha").await;
        committed(&mut app, "beta").await;
        app.test_execute(Command::Search(S::HistoryOlder));
        app.test_execute(Command::Search(S::HistoryOlder));
        assert_eq!(app.search_view.query.text, "alpha");
        app.type_text("x");
        assert!(!app.search_view.history.browsing());
        app.test_execute(Command::Search(S::HistoryOlder));
        assert_eq!(
            app.search_view.query.text, "beta",
            "browsing starts over from the newest"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn seeding_the_query_ends_browsing_and_other_inputs_have_no_history() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state, false);
        committed(&mut app, "alpha").await;
        committed(&mut app, "beta").await;
        app.test_execute(Command::Search(S::HistoryOlder));
        assert!(app.search_view.history.browsing());
        // Cmd+Shift+F with a selection replaces the query: browsing starts over.
        // (Focus is set directly: leaving through a command would commit, which ends browsing.)
        app.ui.focus = Focus::Editor;
        app.test_execute(Command::OpenFind);
        app.find.query = TextField::new("gamma".into());
        app.test_execute(Command::Find(F::Next));
        app.test_execute(Command::Find(F::Close));
        app.test_execute(Command::FindInFiles);
        assert_eq!(app.search_view.query.text, "gamma");
        assert!(!app.search_view.history.browsing(), "seeding ends browsing");
        app.test_execute(Command::Search(S::HistoryOlder));
        assert_eq!(
            app.search_view.query.text, "beta",
            "history is browsed again from the newest"
        );
        // The include input has no history: Up does nothing, Down goes to the results.
        finish(&mut app).await;
        app.search_view.details = true;
        app.search_view.input = Input::Include;
        app.test_execute(Command::Search(S::HistoryOlder));
        assert_eq!(app.search_view.include.text, "");
        assert!(!app.search_view.list_focused);
        app.test_execute(Command::Search(S::HistoryNewer));
        assert!(app.search_view.list_focused);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn find_history_works_on_a_diff_tab() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state, false);
        // An unsaved change, compared with the file on disk.
        app.type_text("x");
        let path = app.active_buffer().unwrap().path.clone();
        app.open_diff(path, crate::diff_view::Pair::SAVED);
        assert!(
            app.settle(|a| a.group().active_diff().is_some_and(|d| d.doc.is_some()))
                .await
        );
        app.test_execute(Command::OpenFind);
        app.find.query.select_all();
        app.type_text("beta");
        app.test_execute(Command::Find(F::Next));
        app.find.query.select_all();
        app.type_text("gam");
        app.test_execute(Command::Find(F::HistoryOlder));
        assert_eq!(app.find.query.text, "beta");
        app.test_execute(Command::Find(F::HistoryNewer));
        assert_eq!(app.find.query.text, "gam", "the draft");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_replace_field_has_no_history() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state, false);
        app.test_execute(Command::OpenReplace);
        app.find.query.select_all();
        app.type_text("alpha");
        app.test_execute(Command::Find(F::Next));
        app.find.field = crate::find::Field::Find;
        app.find.query.select_all();
        app.type_text("beta");
        app.test_execute(Command::Find(F::Next));
        // A draft that matches no entry, so a step in Replace would visibly rewrite the query.
        app.find.field = crate::find::Field::Find;
        app.find.query.select_all();
        app.type_text("gam");
        app.find.field = crate::find::Field::Replace;
        app.type_text("zzz");
        let replace = app.find.replace.text.clone();
        assert!(replace.ends_with("zzz"));
        app.test_execute(Command::Find(F::HistoryOlder));
        assert_eq!(app.find.query.text, "gam", "Up does nothing in Replace");
        app.test_execute(Command::Find(F::HistoryNewer));
        assert_eq!(app.find.query.text, "gam", "Down does nothing either");
        assert_eq!(app.find.query.text, "gam");
        assert_eq!(app.find.replace.text, replace);
        assert!(!app.find.history.browsing());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_search_history_is_kept_in_the_session() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state, true);
        committed(&mut app, "alpha").await;
        committed(&mut app, "beta").await;
        app.test_execute(Command::Quit);
        assert!(app.quitting());
        app.shutdown().await;
        let saved = crate::session::load(&state, &root).unwrap().unwrap();
        assert_eq!(saved.search_history, ["beta", "alpha"]);

        let mut app = open_app(&root, &state, true);
        assert!(app.settle(|a| entries(a) == ["beta", "alpha"]).await, "restored");
        app.test_execute(Command::FindInFiles);
        app.search_view.query = TextField::new(String::new());
        app.test_execute(Command::Search(S::HistoryOlder));
        assert_eq!(app.search_view.query.text, "beta");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn find_history_works_on_a_text_tab_and_a_hex_tab_and_is_not_saved() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state, true);
        // Text tab: Enter and Shift+Enter commit; Down with nothing newer does nothing.
        app.test_execute(Command::OpenFind);
        app.type_text("alpha");
        app.test_execute(Command::Find(F::Next));
        app.find.query.select_all();
        app.type_text("beta");
        app.test_execute(Command::Find(F::Previous));
        app.find.query.select_all();
        app.type_text("gam");
        app.test_execute(Command::Find(F::HistoryNewer));
        assert_eq!(app.find.query.text, "gam");
        app.press_bound(Command::Find(F::HistoryOlder));
        assert_eq!(app.find.query.text, "beta");
        assert_eq!(app.find.matches().len(), 1, "searched through the usual path");
        app.test_execute(Command::Find(F::HistoryOlder));
        assert_eq!(app.find.query.text, "alpha");
        app.test_execute(Command::Find(F::HistoryNewer));
        app.test_execute(Command::Find(F::HistoryNewer));
        assert_eq!(app.find.query.text, "gam", "the draft");
        // Typing ends browsing; select all, replace and closing commit.
        app.test_execute(Command::Find(F::HistoryOlder));
        app.type_text("!");
        assert!(!app.find.history.browsing());
        app.test_execute(Command::Find(F::Close));
        assert_eq!(app.find.history.entries()[0], "beta!");

        // Hex tab: the same widget, the same history.
        app.test_open_file(root.join("bin.dat"));
        assert!(app.settle(|a| a.active_hex().is_some()).await);
        app.test_execute(Command::OpenFind);
        app.find.query.select_all();
        app.type_text("beta");
        app.test_execute(Command::Find(F::Next));
        app.find.query.select_all();
        app.test_execute(Command::Find(F::HistoryOlder));
        assert_eq!(app.find.query.text, "beta");
        app.test_execute(Command::Find(F::HistoryOlder));
        assert_eq!(app.find.query.text, "beta!");

        // Not in the session.
        app.test_execute(Command::Quit);
        assert!(app.quitting());
        app.shutdown().await;
        let saved = std::fs::read_to_string(crate::session::file(&state, &root)).unwrap();
        assert!(!saved.contains("beta!"), "the find history isn't saved");
    }

    /// Select all matches, replace one, replace all and Esc in the editor (which closes the
    /// widget without a find command) each put the query at the front of the find history.
    #[tokio::test(flavor = "multi_thread")]
    async fn select_all_replace_and_esc_in_the_editor_record_the_find_query() {
        let (_dir, root, state) = project();
        let mut app = open_app(&root, &state, true);
        let front = |app: &App| app.find.history.entries().first().cloned();
        let query = |app: &mut App, text: &str| {
            app.find.query = TextField::new(text.to_string());
            app.find.field = crate::find::Field::Find;
            app.ui.focus = Focus::Find;
        };

        app.test_execute(Command::OpenReplace);
        query(&mut app, "gamma");
        app.test_execute(Command::Find(F::SelectAllMatches));
        assert_eq!(front(&app).as_deref(), Some("gamma"), "select all matches");

        app.test_execute(Command::OpenReplace);
        query(&mut app, "beta");
        app.find.replace = TextField::new("B".into());
        app.test_execute(Command::Find(F::ReplaceOne));
        assert_eq!(front(&app).as_deref(), Some("beta"), "replace one");

        query(&mut app, "alpha");
        app.test_execute(Command::Find(F::ReplaceAll));
        assert_eq!(front(&app).as_deref(), Some("alpha"), "replace all");

        // Esc from the editor with the widget shown: `CancelSelection` closes it.
        query(&mut app, "delta");
        app.ui.focus = Focus::Editor;
        assert!(app.find.visible);
        app.test_execute(Command::CancelSelection);
        assert!(!app.find.visible, "Esc in the editor closed the widget");
        assert_eq!(front(&app).as_deref(), Some("delta"), "closing from the editor");
        assert_eq!(app.find.history.entries(), ["delta", "alpha", "beta", "gamma"]);
    }
}
mod close_tabs_nth {
    //! Close Saved (keeps the unsaved tabs, never asks) and go to the Nth tab of the group
    //! (9 = the last; past the end does nothing).
    use std::fs;

    use crate::app::App;
    use crate::buffer::Buffer;
    use crate::command::Command;
    use crate::workspace::trust::TrustStore;
    use crate::workspace::{self, Workspace};

    /// An app with `a.txt`..: one tab per name, the ones in `dirty` unsaved; the last is active.
    fn open_files(files: &[&str], dirty: &[usize]) -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        let base = workspace::normalize(dir.path());
        let (root, state) = (base.join("proj"), base.join("state"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&state).unwrap();
        let trust = TrustStore::load(state.join("trust.toml"));
        let mut app = App::new(Workspace::load(root.clone()), trust, None, true);
        app.test_start();
        for file in files {
            fs::write(root.join(file), "x\n").unwrap();
            app.test_open(Buffer::open(&root.join(file)).unwrap());
        }
        for &i in dirty {
            app.group_mut().active = i;
            app.type_text("1");
        }
        app.group_mut().active = files.len() - 1;
        (dir, app)
    }

    fn names(app: &App) -> Vec<String> {
        app.group()
            .tabs
            .iter()
            .filter_map(|t| {
                Some(
                    app.buffers
                        .get(t.buffer()?)?
                        .path
                        .file_name()?
                        .to_string_lossy()
                        .into_owned(),
                )
            })
            .collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn close_saved_keeps_the_unsaved_tabs_and_asks_nothing() {
        let (_dir, mut app) = open_files(&["a.txt", "b.txt", "c.txt", "d.txt"], &[0, 2]);
        app.test_execute(Command::CloseSavedTabs);
        assert!(app.prompt.is_none());
        assert_eq!(names(&app), ["a.txt", "c.txt"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn close_saved_with_only_saved_tabs_empties_the_group() {
        let (_dir, mut app) = open_files(&["a.txt", "b.txt"], &[]);
        app.test_execute(Command::CloseSavedTabs);
        assert!(app.prompt.is_none());
        assert!(names(&app).is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn open_tab_goes_to_the_nth_tab_and_nine_to_the_last() {
        let (_dir, mut app) = open_files(&["a.txt", "b.txt", "c.txt"], &[]);
        app.test_execute(Command::OpenTab(2));
        assert_eq!(app.group().active, 1);
        app.test_execute(Command::OpenTab(1));
        assert_eq!(app.group().active, 0);
        app.test_execute(Command::OpenTab(9));
        assert_eq!(app.group().active, 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn open_tab_past_the_end_does_nothing() {
        let (_dir, mut app) = open_files(&["a.txt", "b.txt"], &[]);
        app.test_execute(Command::OpenTab(1));
        app.test_execute(Command::OpenTab(5));
        assert_eq!(app.group().active, 0);
        app.test_execute(Command::OpenTab(0));
        assert_eq!(app.group().active, 0);
        assert_eq!(names(&app), ["a.txt", "b.txt"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn close_saved_keeps_a_dirty_buffer_shown_in_another_group() {
        let (_dir, mut app) = open_files(&["a.txt", "b.txt"], &[1]);
        app.test_execute(Command::SplitRight);
        app.test_execute(Command::FocusGroup(1));
        let first = app.groups.active;
        let b = app.group().tabs[1].buffer().unwrap();
        assert_eq!(app.groups.tabs_showing(b), 2, "the split shows b.txt in both groups");
        app.test_execute(Command::CloseSavedTabs);
        assert!(app.prompt.is_none());
        // b.txt is unsaved, so it stays here (and there); the first group is still the active one.
        assert_eq!(app.groups.active, first, "the first group was not emptied and closed");
        assert_eq!(names(&app), ["b.txt"]);
        assert_eq!(app.groups.tabs_showing(b), 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn close_saved_closes_a_diff_tab_as_close_all_does() {
        let (_dir, mut app) = open_files(&["a.txt", "b.txt"], &[0]);
        app.group_mut().active = 1;
        app.test_execute(Command::CompareWithSaved);
        let before = app.group().tabs.len();
        assert_eq!(before, 3);
        app.test_execute(Command::CloseSavedTabs);
        assert!(app.prompt.is_none());
        assert_eq!(names(&app), ["a.txt"]);
        assert_eq!(app.group().tabs.len(), 1);
    }
}

mod switch_header_source {
    use std::path::{Path, PathBuf};

    use crate::app::App;
    use crate::command::Command;
    use crate::lsp::fake::{FakeLauncher, FakeOptions};
    use crate::milestone9_tests::{encoding, open, open_app, project};
    use crate::syntax::Language;

    fn active_path(a: &App) -> Option<PathBuf> {
        a.active_buffer().map(|b| b.path.clone())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn asks_clangd_then_falls_back_to_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            ("src/a.cpp", "int a;\n"),
            ("src/a.h", "int b;\n"),
            ("include/a.hpp", "int c;\n"),
            ("src/lone.cpp", "int d;\n"),
        ];
        let root = project(dir.path(), &files);
        let fake = FakeLauncher::new(FakeOptions::default());
        let mut app = open_app(&root, fake.clone());
        let (cpp, h, hpp) = (root.join("src/a.cpp"), root.join("src/a.h"), root.join("include/a.hpp"));
        open(&mut app, &cpp);
        assert!(app.settle(|a| encoding(a, Language::Cpp).is_some()).await);

        // clangd's answer wins over the folder's `a.h`.
        let uri = crate::lsp::uri::from_path(&hpp);
        fake.respond("textDocument/switchSourceHeader", serde_json::json!(uri.as_str()));
        app.test_execute(Command::SwitchHeaderSource);
        assert!(app.settle(|a| active_path(a).as_deref() == Some(hpp.as_path())).await);
        let asked = fake.requests("textDocument/switchSourceHeader");
        assert_eq!(asked[0]["uri"], crate::lsp::uri::from_path(&cpp).as_str());

        // No answer: the same stem beside it.
        fake.respond("textDocument/switchSourceHeader", serde_json::Value::Null);
        open(&mut app, &cpp);
        app.test_execute(Command::SwitchHeaderSource);
        assert!(app.settle(|a| active_path(a).as_deref() == Some(h.as_path())).await);
        app.test_execute(Command::SwitchHeaderSource);
        assert!(app.settle(|a| active_path(a).as_deref() == Some(cpp.as_path())).await);

        // Another server: method not found, so the folder too.
        fake.fail("textDocument/switchSourceHeader", -32601, "method not found");
        app.test_execute(Command::SwitchHeaderSource);
        assert!(app.settle(|a| active_path(a).as_deref() == Some(h.as_path())).await);
        open(&mut app, &cpp);

        // Nothing there: a message, the file stays.
        let lone = root.join("src/lone.cpp");
        open(&mut app, &lone);
        app.test_execute(Command::SwitchHeaderSource);
        let said = |a: &App| a.message.as_ref().map(|m| m.text.clone());
        let expected = "No matching header or source file for 'lone.cpp'";
        assert!(
            app.settle(|a| said(a).as_deref() == Some(expected)).await,
            "{:?}",
            said(&app)
        );
        assert_eq!(active_path(&app).as_deref(), Some(Path::new(&lone)));
        app.shutdown_servers().await;
    }

    /// Real clangd finds a header in another folder (its index), which the folder search can't:
    /// its answer is read, so the params are what it takes. Skipped without clangd.
    #[tokio::test(flavor = "multi_thread")]
    async fn real_clangd_finds_a_header_in_another_folder() {
        if crate::milestone9_tests::which("clangd").is_none() {
            eprintln!("real_clangd_finds_a_header_in_another_folder: skipped, clangd isn't on PATH");
            return;
        }
        let _one_at_a_time = crate::milestone9_tests::real_server_lock("clangd").await;
        let dir = tempfile::tempdir().unwrap();
        let files = [
            ("include/geo.h", "int area(int w, int h);\n"),
            (
                "src/geo.cpp",
                "#include \"../include/geo.h\"\nint area(int w, int h) { return w * h; }\n",
            ),
        ];
        let root = project(dir.path(), &files);
        let mut app = open_app(&root, std::sync::Arc::new(crate::lsp::ProcessLauncher));
        let (cpp, h) = (root.join("src/geo.cpp"), root.join("include/geo.h"));
        open(&mut app, &cpp);
        assert!(app.settle(|a| encoding(a, Language::Cpp).is_some()).await);
        // Until clangd has built the file it may not know yet: the folder search's message, so
        // ask again.
        let mut found = false;
        for _ in 0..20 {
            app.message = None;
            app.test_execute(Command::SwitchHeaderSource);
            let done = |a: &App| active_path(a).as_deref() == Some(h.as_path()) || a.message.is_some();
            assert!(app.settle(done).await);
            if active_path(&app).as_deref() == Some(h.as_path()) {
                found = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
        assert!(
            found,
            "clangd's answer opened the header: {:?}",
            app.message.as_ref().map(|m| &m.text)
        );
        app.shutdown_servers().await;
    }
}
