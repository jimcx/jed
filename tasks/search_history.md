---
id: search_history
name: Search history
summary: Up / Down in the Search view's query step through its last 50 searches (kept in the session); the find widget gets the same, in memory only
status: done
priority: 0
dependencies: [search_folder_filter]
---

The Search view remembers its last 50 searches, kept in the workspace's session so they survive a restart; Up / Down in its query input step through them. The find widget (Cmd+F) gets the same Up / Down history, held in memory only (gone when jed exits).

  - Model: `jed/src/query_history.rs` (no app state), `QueryHistory`: entries newest first, no duplicates (a repeated query moves to the front), at most `MAX = 50`; a browse cursor and the draft (what was typed before browsing started). `record(q)` (empty ignored), `older(current)` / `newer()` give the text to show, `reset` ends browsing (any edit to the field does). Unit tests.
  - Recorded on commit only, never per debounced keystroke (so `f`, `fo`, `foo` don't pile up; as VS Code): the Search view on Enter (`S::Refresh`), opening a result (`S::Open`, F4 / Shift+F4) and focus leaving the view (`S::FocusEditor`, a click elsewhere), when a search ran for that query; the find widget on Enter / Shift+Enter (`F::Next` / `Previous`), `F::SelectAllMatches`, replace one / all and closing it.
  - Keys: `S::HistoryOlder` / `S::HistoryNewer` (Up / Down in `Context::Search`, the query input only) and `F::HistoryOlder` / `F::HistoryNewer` (Up / Down in `Context::Find`, the find field only, not Replace). An entry replaces the field's text, caret at the end, and searches through the usual path (the Search view's debounce; `research` in find). Down when not browsing, or past the newest entry back to the draft, falls through to `S::FocusResults` in the Search view (today's Down), and does nothing in find. Up / Down aren't Cmd bindings, so `docs/terminals` is unchanged; follow the "adding a command end to end" checklist.
  - Persistence: the Search view's history is the session's `search_history: Vec<String>` (`#[serde(default)]`: older sessions still parse, no `VERSION` bump), restored and saved with the rest of the session. The find widget's is a `FindWidget` field, never serialized, shared by text, diff and hex find, for the process's life.
  - Docs: `query_history.rs`'s line in `docs/dev/modules.md`; the `//!` docs of `search_view.rs`, `find.rs` and `session.rs` (what a session holds).
  - Needs: `search_folder_filter` (the Search view's inputs and `cycle`), sessions (`session.rs`, `app/session.rs`)
  - Deferred: history for the replace, include and exclude inputs; a history shared across workspaces; a "Clear Search History" command; the terminal's find field.
  - Done when: `scripts/check` passes with tests in `jed/src/todo_tests.rs` (`mod search_history`, commands via `test_execute`, Up / Down routing once via `press_bound`): after two committed searches Up shows the newer then the older, Down goes back to the draft and Down again focuses the results; a query only debounced isn't recorded; a repeated query moves to the front; the cap holds at 50; typing ends browsing; the session round-trips `search_history` and an older session without it loads; find history works on a text tab and a hex tab and isn't in the session. By hand: Up / Down in the Search input and in Cmd+F, and the Search view's history surviving a restart.
  - ✅ Task done. What it changed: `QueryHistory` (`query_history.rs`) in `SearchView::history` and `FindWidget::history`; `S::HistoryOlder` / `HistoryNewer` and `F::HistoryOlder` / `HistoryNewer` on Up / Down; the Search view records through `commit_search_query` only when `last_searched` (set by `run_search`, `None` on an invalid regex or glob) equals the query; focus leaving the view is one before / after `search_focused()` check in `input_turn`, so every input path including jed-gui's commits; `Session::search_history` (serde-defaulted, skipped when empty).
    - Also: Down in the Search view's include, exclude and replace inputs still focuses the results (Up does nothing there); a key that moves focus away (Cmd+P) commits too, not only a click; seeding a query (Cmd+Shift+F, Cmd+F from a selection) ends browsing; find history is shared by text, diff and hex tabs.
    - Still to check by hand: Up / Down in the Search input and in Cmd+F in a real terminal; the Search view's history surviving a restart.
