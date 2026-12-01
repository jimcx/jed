# app

`App` (in `mod.rs`) owns all state; submodules are `impl App` blocks split by area, with `pub(super)` methods:

Summary only: [docs/dev/app.md](../../../docs/dev/app.md) has each submodule in full (state, functions, events, rules) and the full form of the notes at the end — read the entries for what you touch, and add detail there, not here (a line or two per change).

- `mod.rs` — the `App` struct, `new` / `start` / `run`, `handle_event`, `execute`, `sync_views`, copy / paste, `handle_app_event`, `render_whitespace()`, and the `#[cfg(test)]` driving helpers (`test_start`, `press`, `press_bound` (key handling only: the key bound to a command here; features run by `test_execute`), `press_field_key` (the editor context's key for a command, for a text field or prompt; panics naming the command when unbound), `test_dispatch_log` (record, don't run, what the keymap branch finds), `type_text`, `mouse`, `settle`, `pump`, `test_execute`, the `test_*_tick`s, …: listed in docs/dev/app.md)
- `gui.rs` — what jed-gui calls beside `handle_event` / `mouse_on`: `begin` (= `start`), `detach_events` → `EventSource::wait(&mut Deadline)` / `try_next` → `handle_wake(Wake)` (opaque wrappers of `AppEvent` / `Timer`), `deadline`, `pump_app_events` / `fire_due_timers` (no detached receiver / in tests), `take_redraw`, `request_redraw`, `should_quit`, `group_layout(group, cols, rows)` (a text tab's `EditorRows`, with the TUI's `Overlay`), `group_diff` (a diff tab's `DiffRows`), `group_bar_geometry` / `group_bar_views` (a group's bars and marks column, carved before the rows and resolved after; `GroupFrame::bars` holds them for the mouse), `workspace_frame` / `workspace_mouse` (every group's bar and editor (below its changed-on-disk banner, `GroupFrame::banner`), dividers, and the pointer on them) `group_hex` (a hex tab's rows), `group_shell` (a shell tab's `TermRows`, in either area), `group_markdown` + `markdown_press` / `markdown_extend` / `markdown_scroll_by` (a preview's blocks and the GUI's pixel mouse), `panel_view(area)` (the bottom panel's `PanelView`, from `panel_rows`), `panel_target` / `panel_mouse` / `panel_dragging` (the pointer over it, `PanelPoint` carrying the border / terminal / scroll bar drag's cells), `terminal_frame` / `terminal_target` / `terminal_strip` / `terminal_rows` / `column_heights` (the terminal area's groups and pointer, the hidden area's strip, and the area / panel heights) with `workspace_mouse_with(frame, terminal, terminal_y, …)` for a pointer or drag over either area, `status_view` / `status_target` / `status_mouse` (the status bar's `StatusView`, the pointer over it and its entry), `demo_task` (a test task run shown in the panel), `demo_diagnostics` (the problem counts).
- `gui_popups.rs` — jed-gui's editor popups: `fill_popups` (hover / completion / code action / quick diff peek views, the tab tooltip and the lightbulb in `WorkspaceFrame::popups`), their `MouseTarget`s in `workspace_target`
- `gui_overlays.rs` — jed-gui's palette / cheat sheet / Keyboard Shortcuts views (`palette_view`, `cheat_sheet_view`, `keys_pane`) and `overlay_pointer`; an open overlay takes the mouse from `workspace_mouse` / `side_mouse`
- `config.rs` — `ConfigEvent` (`AppEvent::Config`: the workspace config / settings / keymap re-reads and the `*Ready` files made for editing them) and `handle_config_event`.
- `field.rs` — `field_key`: keys in a text field (find widget, Search view inputs, palette, prompts) — typed, else the editor context's moves / deletes / select all / copy / cut / paste run on the field (`has_field_meaning`)
- `claude.rs` — answers to the Claude Code integration's IPC queries (`claude_answer`: context, editors, diagnostics, terminals, commands, output, screen, environment), capped, from loaded state only
- `files.rs` — opening (off-thread, `opening` map of `OpenRequest`s, `open_file(path, focus, goto)`, which records a successfully opened file in `mru`), saving, closing tabs, `add_buffer`
- `prompt.rs` — `Prompt`, the modal dialogs (save before close / quit / stage, trust, input, confirm delete / replace / stage-a-conflicted-file, restore backups, the shell integration wizard)
- `side.rs` — explorer commands, directory listings, file ops, fs-change batching (`flush_fs_changes`, which also reloads `.workspace`, `settings.toml` and `keybindings.toml`), the side panel
- `navigation.rs` — back / forward (`app.nav`): `nav_begin` / `nav_end`, `nav_jump`, Go Back / Forward
- `reopen.rs` — Reopen Closed Editor: the stack of closed file tabs (`app.closed`), reopening with cursor and scroll
- `palette.rs` — opening, keys and accepting the command palette and its pickers; a command picked there is recorded in `mru` (`App::mru.commands`), and an empty query lists the recent commands and files first (`palette::command_rows_with_recent` / `file_rows_with_recent`)
- `cheatsheet.rs` — the keyboard cheat sheet overlay (`app.cheat_sheet`): toggle, its keys (all swallowed) and mouse
- `keys.rs` — the Keyboard Shortcuts view (`app.keys`, model `crate::keys`): toggle, search, record-keys mode, Enter's `keybindings.toml` stub, keys and mouse
- `explorer_drag.rs` — dragging an Explorer row onto a folder (`Drag::Explorer`): the folder under the pointer shaded (`list.dropBackground`), a release moves it through `FileOp::Rename`, Esc cancels
- `inline_rename.rs` — F2 (or the row menu's Rename…) in the Explorer edits the row's name in place (`app.inline_rename`, a `TextField`): Enter or a click elsewhere commits through `FileOp::Rename` (a name with `/` moves it below its folder, making the folders), Esc cancels
- `cursors.rs` — Cmd+D / Cmd+Shift+L / Cmd+Alt+D sessions, Cmd+U (`cursor_undo`), `track_selections`
- `find.rs` — the find / replace widget (`app.find`): open, incremental search, next / previous, replace (all); on a hex tab byte search (`find.hex`, the count and, on a paged doc, next / previous off-thread via `AppEvent::View(ViewEvent::HexCount` / `HexFound)`)
- `workspace_search.rs` — the Search view (`app.search_view`): focus, debounce, starting searches, results, opening matches
- `replace.rs` — the Search view's Replace (`app.replace`): a line / file / all, the confirm, open buffers edited, other files rewritten off-thread with history, the message and the search again
- `syntax.rs` — buffers' language detection and `sync_syntax` (incremental / background parses)
- `diagnostics_pull.rs` — pull diagnostics (`textDocument/diagnostic`, `app.pull`): per-buffer `Doc`s, the 300 ms rest timer, `resultId`s, refresh, related documents; answers go into `Manager::publish`'s store
- `lsp.rs` — `sync_servers`, trust gating, `send_request` / `Pending` / `answer`, diagnostics into buffers, server notices
- `indentation.rs` — the status bar's indentation item, Indent Using Spaces / Tabs, Change Tab Display Size (`Picker::IndentSize`), Detect Indentation from Content
- `problems.rs` — the bottom panel and its Problems list (Cmd+J, F8 / Shift+F8)
- `hover.rs` — hover popup (command and mouse rest): the diagnostics there at once, the server's answer appended, closing
- `tab_tip.rs` — the tab tooltip (500 ms rest on a tab, `Timer::TabTip`) and `path_text`, the one displayed-path helper shared with Copy Relative Path
- `completion.rs` — completion: trigger / quick suggestions, answers, the list's keys, accepting
- `context_menu.rs` — the context menu (`app.context_menu`): `open_context_menu`, `Context::ContextMenu` keys, mouse, dismissal
- `code_action.rs` — code actions: Cmd+., the list, applying (resolve, edits, commands), server `workspace/applyEdit`, the lightbulb, the hover's quick fixes
- `locations.rs` — go to definition and references, the Locations list
- `rename.rs` — rename symbol (F2): prepare, prompt, applying the `WorkspaceEdit` across files (`apply_workspace_edit`, shared with code actions)
- `format.rs` — format document
- `git.rs` — the git status (`app.git`): `refresh_git` off-thread, one at a time, queued and merged; `refresh_git_head` (the cheap branch read at startup), `ensure_status_loaded` (the full walk on demand, or after `STATUS_DEBOUNCE` in the background); what follows a new status
- `git_history.rs` — the Explorer's "Git History" section: following the active file, pages, keys, opening commits
- `disk.rs` — open files changed on disk (`app.disk`): checks, reloads, the banner's actions; hex tabs' re-reads
- `quick_diff.rs` — gutter markers (`sync_quick_diff`), their peek, staging / unstaging from the gutter
- `spell.rs` — the spell checker: dictionaries, background / incremental checks into `buf.spell.marks` (`ServerId::SPELL`), the half-typed rule
- `spell_cmd.rs` — the spell checker's palette commands (Next / Previous, Add to user / workspace dictionary, Ignore, Toggle, Open User Dictionary) and its quick fixes
- `blame.rs` — inline blame (`app.blame`): toggle, `sync_blame`, the streamed walk job (`blame_done` starts it, `blame_chunk` takes its chunks)
- `conflict.rs` — merge conflicts: `go_to_conflict(forward)` (Next / Previous Conflict) and `compare_conflict(at)` (Compare Current Conflict); `resolve_command(side)` (Resolve Conflicts Using Ours / Theirs, a Merge Changes row's right-click menu: one side whole off-thread, staged)
- `diff_view.rs` — diff tabs (`app.diffs`): the caret's keys, mouse (`Drag::Diff`) and copy / cut, `open_diff(path, Pair)`, `sync_diffs`, `diff_command`, stage / revert hunks
- `diff_edit.rs` — editing in diff tabs: `edit::run` on a scratch `View` at the caret's bytes of the file's buffer; a file not open opens in the background first (`DiffViews::pending`)
- `hex.rs` — hex tabs: binary files' load (`Loaded::Binary`), one tab per path, Reopen as Hex / Text, `hex_command` / `hex_copy`, Go to Offset, `hex_mouse`, paged docs' page reads / copy (`sync_hex_pages`)
- `markdown.rs` — Markdown preview tabs (`Tab::Markdown`): opening to the side, `markdown_command` / `markdown_copy` / `markdown_mouse`, `sync_markdown` (follows the source)
- `commit_tabs.rs` — commit tabs: `sync_commit_tabs`, `fit_commit_tabs`, opening a stat row's diff
- `scm.rs` — the Source Control view (`app.scm`): focus, keys, stage / unstage, opening diffs (a Merge Changes file opens the file)
- `discard.rs` — Discard Changes / Discard All (`Prompt::ConfirmDiscard`): the index's text back for tracked files (an open buffer edited, a closed file rewritten), untracked ones to the Trash
- `history.rs` — file history (`app.file_history`): recording after saves, moving on renames, Show (focuses the Explorer section) / Restore / Compare
- `tasks.rs` — tasks (`app.tasks`): templates, running, task tabs, keys / paste to a task, events, the terminal mouse selection's copy (`terminal_copy`, Cmd+C when one is selected)
- `shell.rs` — shell tabs (`Tab::Shell`) in the terminal area (`app.terminals`, `Focus::Terminal`): New Shell, titles, Install Shell Integration, `Context::Shell`'s scroll commands, keys / pastes and events of its run, `move_terminal`, `start_terminal`, `shutdown_shells`
- `term_search.rs` — the search bar over a shell or task tab (`app.term_search`, `Context::TermSearch`): every edit / step searches the whole scrollback and reveals the match
- `session.rs` — sessions (`app.session`): restore at start, `save_session` on quit
- `backup.rs` — crash backups (`app.backups`): `sync_backups`, `backup_tick`, the offer and restores, `update_crash_snapshot`
- `claude_lsp.rs` — Claude's language server queries (`find_definition` / `find_references` / `get_hover` / `get_document_symbols` / `find_workspace_symbols`): `Query::Lsp` resolved to a place, `Request::Claude`, the waiting responders, timeout and retry
- `claude_log.rs` — the MCP log (`Tool::Claude`): `→` / `←` / lifecycle lines from `jed claude mcp` log requests, the Tools row's sessions (`app.ipc.sessions`)
- `tools.rs` — tool logs and log tabs (`app.logs`, `app.log_tabs`), the Tools view, trace / restart commands
- `recent.rs` — recent workspaces (`app.recent`): record at start, Ctrl+R's picker
- `review.rs` — the Code Review panel (`app.review`): lookups (`review_refresh`, at launch / HEAD moves / shown / every 60 s while shown), `AppEvent::Review`, the file list's keys and mouse, the viewed marks
- `review_comment.rs` — review comments: the comment box under a review diff's selection (`app.composer`, `Context::Composer`), drafts saved in the state dir, the PENDING list's keys, drafts held back when their lines change
- `review_forge.rs` — drafts in the forge's pending review (`review_drafts_on_forge`): the queue of add / edit / delete jobs (Claude's drafts too), reconcile of the forge's pending review into the drafts, Discard Review
- `review_format.rs` — the comment box's formatting buttons (`Command::ReviewFormat`): `comment_format::apply` on the box's buffer, one undo step
- `scrollbar.rs` — scroll bars: `with_scrollable(target, f)`, clicks, drags, hover
- `tab_drag.rs` — dragging a tab (`Drag::Tab`): reordering, moving between groups, edge drops that split, the shaded zone (`tab_drop_shade`), terminal-area groups and docking (`can_dock`)
- `touch.rs` — the touch layout (`--touch` / `touch_layout`): `App::touch()` / `tab_metrics()` (every tab bar's rows and padding), a finger on a tab bar, a text / diff / hex / shell view or an Explorer row (`Drag::Press`: swipe scrolls, tap acts on release (a view's tap replays the click), hold lifts a tab into `Drag::Tab` or replays the press so a drag selects; released unmoved it opens the right-click menu, `TouchHold`), the `+` (`new_tab_in`); room for the editor: the floating side panel's dismissal and auto-hide (`side_opened`, `panel_opened`), `sync_touch_layout` (stacked / merged groups)
- `mouse_hit.rs` — the terminal frontend's half of mouse handling: the last frame's `HitMap` resolved to a `MouseTarget` (`mouse_target`) / `DragPoint` (`drag_point`), `pointer_at`; the terminal's `MouseEventKind`s turned into `PointerKind`s and its left clicks counted (`mouse_action`, with `ClickTracker` re-exported from `jtui::clicks`); the only app code reading `hits` for the mouse (sizing in `commit_tabs` / `shell` / `tasks` and `tab_drag`'s shade read it too)
- `mouse.rs` — the shared handling of `MouseTarget` / `MouseAction` (`App::mouse_on`, `drag_start` / `drag_move` / `drag_end`; the terminal route is `route_mouse`): clicks, drags and the wheel; click counts come from `MouseAction::click_count` (0 on a left press is one click; the core never counts from a cell); the wheel's fraction is kept per surface (`WheelFrac`) and `scroll_by` applies only the whole rows / columns; `route_mouse` takes the terminal resolver's cell for drag points, the touch hold and menus; a move redraws only when its handler sets `needs_redraw`; a terminal program that asked for the mouse gets it (`terminal_mouse`), else a drag selects (`terminal_select`); word-wise drags after a double-click (`round_word_drag`, `round_run_drag`); `Drag`
- `mode.rs` — `Mode::{Workspace, SingleFile}` (`app.mode`, `jed -s`): `allows(cmd)` / `allows_view(panel)`, the one availability check (`execute`, palette, activity bar, icon clicks)

Things to know before editing (short form; in full at the end of docs/dev/app.md):

- **Background work:** clone `self.tx`, `tokio::task::spawn_blocking`, send an `AppEvent`, handle it in `handle_app_event`. Results are nested by area (`Files(FileEvent)`, `Config(ConfigEvent)`, `Git(GitEvent)`, …): a new result adds a variant to its area's enum and an arm in its `handle_<area>_event`, not a flat `AppEvent` variant. In-flight sets dedupe requests; restartable work carries a generation number and a cancel flag. Saves report `state` back for `finish_save`.
- `App::new` must start no background work (it can run before the runtime exists); put it in `start()`, which also gives `App::lsp` its event sink.
- `Focus` is `Editor`, `SidePanel`, `Find`, `Panel` or `Terminal`; `context()` maps it (with the active tab's kind, the shown side view and open lists) to the keymap `Context`. The palette doesn't change `Focus`: `Context::Palette` whenever it is open.
- The palette is not a `Prompt`; a prompt opened on top of it gets keys first, and `execute` closes it before any other command. A prompt swallows all keys and mouse events; `close_prompt()` re-opens a pending trust prompt, else a pending backup offer.
- Leaving a tab / group (`activate_tab`, `cycle_tab`, `focus_group`, `split`, editor click) calls `buf.seal_undo()` first.
- Closing: the save prompt appears only for the last tab (in any group) showing a dirty buffer; a diff tab closes without asking. `AfterSave::{Quit, Close}` continues once saves finish; Close Others / Close All ask about unsaved tabs one at a time (`close_queue`).
- `sync_views` runs after every input event (other views `map_through`), then `track_selections` (Cmd+U history; ends the Cmd+D session on a selection change not made by a match command, or when focus leaves the editor).
- **Event loop steps:** `run`, `pump` and `settle` share `before_frame` (the `sync_*` list: add a new sync there), `after_frame` (after each drawn frame: markdown / hex pages) and `end_turn` (crash snapshot); `take_title` / `pointer()` are the frontend-neutral window title and mouse shape. `handle_event` is `pub`; `handle_app_event` / `on_timer` stay private (their types are): the GUI reaches them through `Wake`s (`gui.rs`).
- **Timers:** `run`'s `select!` and `settle` both use `next_timer()` / `on_timer`, so a new deadline is one `(Option<Instant>, Timer)` line in the array in `next_timer`, not a new `select!` branch.
- Messages: `notify(Level, text)` sets the status-bar message and logs it; any key press clears it.
- `state_dir` is `None` in tests (sessions and crash backups off unless set); `config_dir`, `log`, `log_dir` are set by `main` / tests.
