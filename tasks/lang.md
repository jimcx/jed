---
id: lang
name: Language features
summary: go to symbol, signature help and breadcrumbs / sticky scroll
status: in-progress
priority: 0
dependencies: []
---

Code actions are in [Diagnostics and quick fixes](fixes.md) — see [LSP](../PLAN.md#lsp).

  - Needs: language servers (M9), completion's popup, kind icons and request handling (`App::send_request`), quick open (M5), back / forward navigation (see [Tasks](../PLAN.md#tasks); jumps recorded when it's there)
  - Go to symbol in file (Cmd+Shift+O, `@`) and workspace (`#` and a palette command; no key: Cmd+T stays Focus Terminal 1); signature help (trigger characters, Cmd+Shift+Space); breadcrumbs and sticky scroll (settings, off by default); Cmd bindings update `docs/terminals/`
  - Done when: with rust-analyzer on a small cargo project: Cmd+Shift+O lists the file's items with their containers and Enter jumps (Esc after moving the selection goes back); `#` finds a struct in another file; typing `foo(` shows its signature with the active parameter moving on `,` and closing on `)`; with breadcrumbs on, the row shows path › impl › fn following the cursor; clangd does the same on a C file
  - Subtasks (one agent and one commit each):
    - ✅ lang-a: go to symbol in file: `documentSymbol` (both shapes: `DocumentSymbol[]` tree, `SymbolInformation[]`) → a symbols model, the `@` quick open mode and Cmd+Shift+O, preview while moving, Esc restores
      - `symbols::flatten` → `FlatSymbol`s (container = ancestor chain joined ` › `), `symbols::icon` (completion's kind icons); `palette::Mode::Symbols` / `SYMBOLS_PREFIX` / `symbol_rows` / `Action::GoToSymbol`; `Row.icon` drawn in the TUI and jed-gui palettes
      - `app/symbol_pick.rs`: `SymbolPick` (one documentSymbol request per run, `Request::DocumentSymbols`), preview by `reveal_in_center`, the saved scroll put back on any close but Enter, accept via `nav_jump`; `supports_document_symbols` shared from `app/claude_lsp.rs`; tests in `jed/src/lang_tests.rs`
      - Deferred: a server still starting or without the capability shows "No symbol information" at once, never retried (retry when the server is ready); an answer dropped as stale (the buffer edited while it was in flight) leaves "Loading symbols…" (re-request instead); mouse selection doesn't preview (call `preview_symbol` from the palette's mouse path); no tree-sitter fallback
    - ✅ lang-b: go to symbol in workspace: `workspace/symbol`, `#` mode and a palette command (no key), debounced re-requests with older ones cancelled, rows with the file
      - `app/workspace_symbol_pick.rs`: `WorkspacePick`, `Request::WorkspaceSymbols { generation }` (only the latest generation is current), `Timer::WorkspaceSymbols` (150 ms; an empty query is sent at once), cancelled / content-modified answers retried up to 5 times; `palette::Mode::WorkspaceSymbols` / `workspace_symbol_rows` (local nucleo order, unmatched server rows after); `App::workspace_symbol_server` shared with Claude's `find_workspace_symbols`; Enter opens through `open_file` + `Goto::Problem(Place::Lsp)`; no preview for `#`
      - Deferred: no server with the capability yet (still starting) shows "No workspace symbol provider" until the next query edit retries; `Pending.buffer` is buffer 0 with no active buffer (harmless: `WorkspaceSymbols` is current by generation; make it optional or note it)
    - ✅ lang-c: signature help: the popup, trigger / retrigger characters, the active parameter, overloads, closing rules, next to the completion list
      - `signature.rs` (model: `parse`, `Help::active_range` for string and `[start, end]` labels, `cycle`, `doc_lines` through hover's markdown); `app/signature.rs` (`ask_signature`, `signature_typed`, `check_signature`: one re-ask per cursor / text change while shown, older answers dropped by generation; closes on Esc, the cursor before the anchor, a buffer / group change, or a null / empty retrigger answer, which is how `)` closes it); `Context::ParameterHints` (Up / Down, only with >1 overload and no completion list); `Command::TriggerParameterHints` (Cmd+Shift+Space); `ui/signature.rs`, `popup_rows::signature_view` / `signature_content`, `EditorPopups::signature` (jed-gui reuses the hover box); theme key `editorHoverWidget.highlightForeground`; the fake server advertises `signatureHelpProvider` (`FakeOptions::no_signature_help`)
      - Deferred: Esc while the first request is in flight doesn't cancel it, so the popup appears after (close when `signature.ask.is_some()` in the CancelSelection arm, `app/mod.rs`); a server still starting closes the popup instead of waiting; no setting to turn parameter hints off; no mouse on the popup; not drawn when the `(` line has scrolled off (as the hover)
    - lang-d: breadcrumbs (setting, off by default): the row above the editor from `documentSymbol` (the tree-sitter tree without a server), following the cursor
    - lang-e: sticky scroll (setting, off by default): the enclosing scopes' first lines pinned at the top while scrolling, from the same model
    - lang-f: the done-when tests (real rust-analyzer and clangd, skipped with a note when absent), gaps and hand checks; marks the task ✅
