# jed — rust editor

A terminal text editor with a VS Code-style layout and keybindings. Not modal, nothing like vim.

## Goals
- Works the way VS Code does, inside a terminal — and, through `jed-gui`, in a native window (the [Native GUI](#native-gui-gpui) section)
- Mouse and keyboard both fully supported
- Starts fast, stays light on memory
- Smooth editing on files up to 1 MB
- Platforms: macOS first, Linux later
- Terminals: only those that implement the kitty keyboard protocol — see [Terminals](#terminals)

## Non-goals
- Vim emulation or modal editing
- A general plugin system (scripted commands, UI, keymaps or themes as code): the one kind of plugin is a syntax plugin — a tree-sitter grammar built and loaded from `~/.config/jed/languages/` (see [Syntax plugins](#syntax-plugins)), which is native code through tree-sitter's C ABI, never Rust types across a library boundary
- Windows support
- Code folding
- Git beyond viewing and staging (commit, branch, push, …). [Code review](#code-review) talks to a forge's API but stays inside this: it never commits, fetches or pushes
- Chorded keybindings (e.g. Cmd+K Cmd+D); every binding is a single key combo
- Terminals without the kitty keyboard protocol (stretch goal)
- _TBD_

## Stack
| Concern | Choice | Notes |
|---|---|---|
| TUI rendering | `ratatui` | |
| GUI rendering | `gpui` (crates.io, 0.3.0) | `jed-gui` only: Zed's GPU UI framework, Apache-2.0 (the [Native GUI](tasks/gui.md) task) |
| Terminal I/O and input | `crossterm` | mouse, key events, kitty keyboard protocol, bracketed paste |
| Text buffer | `ropey` `=2.0.0-beta.1` | rope, byte-indexed; still beta: pin exact version, only `buffer` touches its API |
| Graphemes | `unicode-segmentation` | cursor movement and deletion by grapheme cluster |
| Display width | `unicode-width` | `DisplayCol`: wide CJK, emoji, zero-width |
| Syntax highlighting | `tree-sitter` | lightweight and incremental; needs a grammar per language |
| Syntax plugins | `libloading` + the system C compiler | grammars from `~/.config/jed/languages/` built to a shared library and `dlopen`ed (the [Syntax plugins](tasks/syntax_plugins.md) task) |
| LSP | `lsp-types` + `tokio` | JSON-RPC over stdio |
| Git | `git2` | mature libgit2 bindings |
| Forge APIs | `ureq` (rustls, platform certificate verifier) | Gitea, GitHub and GitLab, blocking calls in `spawn_blocking` (the [Code review](tasks/mr_review.md) task) |
| Diff | `imara-diff` | buffer/file diffs for the diff view |
| File watching | `notify` | |
| Config | TOML via `serde` | `~/.config/jed/` |
| Fuzzy finding | `nucleo` | Cmd/Ctrl+P, command palette |
| Search | `regex` + `ignore` + `grep-searcher` + `grep-matcher` | find in file, Cmd+D, workspace search share one matcher (`search::Matcher` implements `grep_matcher::Matcher`; no `grep-regex`, whose word rules differ) |
| Task terminals | `portable-pty` + `vt100` + `tui-term` | PTY, VT parser, ratatui widget |
| Clipboard | `arboard` + OSC 52 | local clipboard; OSC 52 over SSH |
| Logging | `tracing` + `tracing-subscriber` + `tracing-appender` | file logs, rotation |

## Layout
```
┌──┬────────────┬──────────────────────┬──────────────────────┐
│A │ Side panel │ Editor group 1       │ Editor group 2       │
│c │ (explorer, │ [tab][tab][tab]      │ [tab][tab]           │
│t │  search,   │                      │                      │
│i │  git)      │                      │                      │
│v │            │                      │                      │
│i │            ├──────────────────────┴──────────────────────┤
│t │            │ Panel (problems / tasks)                    │
│y │            ├─────────────────────────────────────────────┤
│  │            │ Terminal area: [shell][shell] (on demand)   │
│  │            │                                             │
├──┴────────────┴─────────────────────────────────────────────┤
│ Status bar: branch · diagnostics · Ln/Col · lang · encoding │
└─────────────────────────────────────────────────────────────┘
```
- **Activity bar** (left edge): icons for Explorer, Search, Source Control, Code Review, Tools
- **Side panel**: switches with the activity bar; can be toggled and resized
  - Touch layout (`jed_touch`): it floats over the editor's left edge (right border; its width leaves at least 20 editor columns), so showing or hiding it resizes nothing; a tap beside it (editor, bottom panel or terminal area) hides it. Opening a tab from it (an Explorer file, a Source Control diff, a search result, a Git History commit or file, a file history version, a tool's log, a Code Review file) hides it and focuses the editor, keeping its width and view; expanding, staging and menus leave it shown, and a tap on an Explorer file opens it
- **Editor area**: groups with tabs, split horizontally or vertically
- **Bottom panel**: Problems list, task terminals
  - Touch layout: a tap or Enter on a problem or a location hides the panel (its tab and height kept) and focuses the editor; a task tab doesn't
- **Terminal area**: in the editor's column under the bottom panel, above the status bar, shown when a terminal opens (Ctrl+`) and hidden when the last closes. Its own tab bar and split tree of terminal groups, so shells reorder, split and drag as editor tabs do; only shells dock there. A shell moves to an editor group by dragging it there or "Terminal: Move Terminal into Editor Area" and back with "… into Terminal Area" (dragging an editor tab into the area is refused). A new session opens one terminal in it; its shown / height / splits are not session state
- **Status bar**: git branch, diagnostic counts, cursor position, language mode, line ending

## Features

### Workspace
- A workspace is a root directory, optionally with a `.workspace` file (TOML) at its root
- Opening:
  - `jed <dir>`: workspace root is `<dir>`
  - `jed <file>` / `jed <file>:<line>[:<col>]`: walk up from the file to the nearest `.workspace`; else use the file's directory
  - `jed` with no args: current directory
  - `jed <git message file>` (`.git/COMMIT_EDITMSG`, …) or `jed --wait <file>`: editor mode, one file, no session — see [Git editor](#git-editor-commit-messages)
  - `jed -s <file>` / `--single`: single file mode — one file, no side panel (its activity icons greyed), nothing per-workspace — see the [Single file mode](tasks/single_file_mode.md) task
- `.workspace` contents:
  - Settings overrides (tab size, wrap, …) on top of `~/.config/jed/`
  - LSP servers per language (command, args, init options)
  - Task templates (`[tasks]`); merged with global `~/.config/jed/tasks.toml`, workspace wins on name clash
  - Excluded paths for explorer, quick open and search (on top of `.gitignore`)
  - File history limits (`[history]`) — see [File history](#file-history)
  - File associations (e.g. `SConstruct`, `*.scons` → Python)
  - Window identity (`[window]`: a title override and a status bar colour) — see [Tasks](#tasks)
- Meant to be committed: no per-user state in it
- Per-user session state (open tabs, splits, layout) lives in `~/.local/state/jed/`, keyed by workspace path
  - `sessions/<hash of the root>.json`, the root inside: groups and the split tree (ratios too), each group's tabs (text tabs by path with every selection and the scroll; git and history diff tabs by path and pair; task tabs never), the active tab and group, the side panel (shown, width, view) and the bottom panel (shown, height; back on Problems)
  - Written on quit, off the UI thread, atomically; read on start off the UI thread with the files it names; a missing file's tab is skipped (its group closes if left empty), a bad session file restores nothing; both logged
  - `jed <file>` restores the session, then opens the file on top in the active group (VS Code): onto its tab if the session has one there, keeping the session's cursor unless a line was given
- Reloaded live when `.workspace` changes (via `notify`)
- Workspace root is the LSP `rootUri`, task default cwd and search root

**Workspace trust**
- `.workspace` can name commands (LSP servers, tasks); a cloned repo must not run them without asking
- First open of a workspace whose `.workspace` defines commands: trust dialog
  - Lists every command it would run
  - Choices: Trust / Restricted mode
- Restricted mode:
  - No LSP servers or tasks from `.workspace`; servers and tasks from global config still run
  - Editing, git, search all work
  - Status bar shows "Restricted"
- Trust is per user, stored in `~/.local/state/jed/trust.toml`, keyed by workspace path + SHA-256 of the command entries
  - Both answers are stored, so Restricted isn't asked again on every open
  - Esc = Restricted
- Re-prompt when the command entries in `.workspace` change
- Command palette: "Manage Workspace Trust"

**Recent workspaces**
- Every start records the workspace root in `~/.local/state/jed/recent.toml`: most recent first, no duplicates, capped at 50
- "Open Recent Workspace" in the command palette (Ctrl+R, as VS Code's Open Recent): a fuzzy list in the palette's input widget
  - Each row: folder name, then the path with `~` for home; the current workspace is left out
  - Folders that no longer exist are dropped from the list when it opens
  - Rows already open in jed in a terminal window are marked
- Picking one:
  - Already open in jed in a terminal window (any tab, any OS window): switch to that window and tab
  - Else, with a terminal backend: open a new OS window running `jed <path>`, with that folder as its cwd
  - Else (another terminal, or remote control off or not answering): status-bar message with the path and the `jed <path>` command; nothing else happens
  - jed never switches its own workspace in place
- Terminal integration (the [Terminal integration for recent workspaces](tasks/kitty_recent.md) task): a `termctl::Backend` per terminal (list windows, focus one, launch one), picked by `termctl::detect` from the environment; kitty is the first, others are ignored for now
  - Kitty: inside kitty with `KITTY_LISTEN_ON` set (kitty exports it when `listen_on` is configured)
  - jed marks its window by setting a kitty user var `jed_workspace` (OSC 1337 `SetUserVar`, base64 path) at startup, and clears it on exit and in the panic hook (done: `terminal::Identity`, with a `jed` var and the window title)
  - jed speaks kitty's remote control protocol itself over that socket (`ESC P @kitty-cmd <json> ESC \`, one request per connection), no `kitten` binary: `ls` finds the window whose `user_vars.jed_workspace` is the path, `focus-window --match id:<id>` raises its OS window and selects its tab, `launch --type=os-window --cwd <path> jed <path>` opens a new one
    - Match on the user var, not the window title or cwd, so a shell `cd`'d into the folder isn't mistaken for jed
  - Calls run off the UI thread with a 2 s timeout; any failure (no socket, remote control off, no answer) is logged and falls back to the message
  - Needs `allow_remote_control socket-only` (or `yes`) and `listen_on` in `kitty.conf`: documented in `docs/terminals/kitty.md`

### Files
- Encoding: UTF-8 only in v1; keep a UTF-8 BOM if present; other encodings open read-only with a warning
- Binary files (NUL bytes) open read-only in a hex view — see [Binary files (hex view)](#binary-files-hex-view)
- Line endings: detect LF/CRLF per file, keep on save, show in status bar
- Keep (or not) the final newline as it was
- Save is atomic: write temp file in same dir → fsync → rename; keep permissions; write through symlinks to the target
- Saves run off the UI thread; each buffer tracks "save in flight"
- Changed on disk (via `notify`):
  - Ignore events caused by our own saves
  - Clean buffer: reload silently, keep cursors and scroll
  - Dirty buffer: banner — reload / keep mine / show diff
  - Deleted: mark tab as deleted; save recreates it
- Unsaved changes on close tab / quit: prompt save / discard / cancel
- Crash recovery: dirty buffers backed up periodically to `~/.local/state/jed/backup/`; offer restore on next start
- Untitled buffers, Save As and Save All (the [Untitled files and Save As](tasks/untitled.md) task):
  - "File: New Untitled File" (Cmd+N) opens `Untitled-1` (the lowest free number): no path, Plain Text until saved or a language is picked ("Change Language Mode", a picker of `Language`s, also for files: overrides detection for that buffer)
  - Everything keyed by a path skips an untitled buffer: disk checks, the watcher, file history, git markers / blame, language servers (no `didOpen` until it has a path)
  - Save on an untitled buffer, and "File: Save As…" (Cmd+Shift+S) on any buffer, prompt for a path (relative to the root, prefilled with the current one; an existing file asks to overwrite); the buffer then takes the path: language re-detected (unless picked), every tab's title, LSP `didClose` / `didOpen`, the disk stamp, history and git markers follow; Save As leaves the old file as it was
  - "File: Save All" (Cmd+Alt+S): every dirty buffer, untitled ones prompting one at a time
  - Close / quit prompts include untitled buffers ("Untitled-1"); an empty untitled buffer closes without asking
  - Crash backups cover untitled buffers (keyed by an id instead of the path's hash, restored as untitled)
  - Sessions: empty untitled tabs aren't saved; non-empty ones are restored from their crash backup (VS Code's hot exit, minus the prompt), saved as `TabState::Untitled { id, … }` and read from the backup in the session's own read. A clean quit has asked about every untitled buffer, so it writes none and removes their backups: the case this covers is the terminal going away (session and every dirty buffer's backup written); a kill or crash is offered by the restore prompt instead

### Binary files (hex view)
A binary file opens read-only as `hexdump -C` would print it, instead of being refused.
- When: a file that `file::looks_binary` (a NUL in the first 8000 bytes) opens in a hex tab — from the explorer, quick open, the command line, a search / problem / location result, back / forward. "View: Reopen as Hex" (`view.reopenAsHex`, unbound, palette) shows any open file's bytes on disk the same way (a text file, or one with invalid UTF-8, now opened read-only and lossy); "View: Reopen as Text" goes back for a file that isn't binary
- Each row is `hexdump -C`'s: the offset (8 lowercase hex digits, more only when the file needs them), two spaces, the bytes in hex with one extra space after every 8, two spaces, then `|` the same bytes as ASCII `|` (0x20–0x7e as is, anything else `.`); one last row holds only the offset of the end (the file's size), as hexdump ends. No `*` squeezing of repeated rows: every row is `bytes_per_row` bytes from the one above, so row ↔ offset is plain arithmetic
- Bytes per row is always a power of two, in raw bytes (not hex digits): the largest one up to the `hex_bytes_per_line` setting (default 32; a power of two from 1 to 64, else reported and the default used) whose row fits the tab's width (16 bytes = hexdump's 78 columns; 32 = 144; narrower tabs drop to 8 / 4 / 2 / 1; below 1 byte's width the row is cut). Resizing keeps the cursor's byte and the top row's first byte in view (the top snaps down to a row start)
- Nothing is turned into a rope, and only the visible rows are formatted. A file up to 8 MiB is read whole at open (resident, as it always was); a bigger one opens at once whatever its size (over 4 GiB too: the offset column widens past 8 digits) and is read in 64 KiB pages with positioned reads (no mmap: a truncated file would SIGBUS) into an LRU cache capped at 64 MiB, shared by the tab's splits and keyed by the file's version (its metadata: hashing gigabytes at open is too slow) so pages of two versions never mix. A frame draws the pages it has; a missing page's bytes draw as placeholders (`··` / `·`, `hexEditor.pending`) and its read runs off the UI thread (the visible pages first, then a screen above and below); a page that fails to read (the file truncated under us) draws `??` / `?` and is retried after the next disk check
- A byte cursor, drawn in both columns (the column it's in as the terminal cursor, the other highlighted), and a selection (Shift + movement, mouse drag, Cmd+A): Left / Right one byte, Up / Down one row, Home / End the row's first / last byte, PageUp / PageDown, the file start / end keys; Tab switches the cursor between the hex and ASCII columns. A click on a byte in either column puts the cursor there (and in that column); the wheel and the scroll bar scroll. Cmd+C copies the selection (else the cursor's byte) as the column shows it: hex pairs separated by spaces, or the ASCII text with `.`s (from a paged file read off the UI thread, up to 16 MiB of bytes: past that a message gives the selection's size and nothing is copied). Typing, paste, cut and undo do nothing (read-only: never dirty, never saved)
- Go to line (Ctrl+G) becomes "Go to offset" on a hex tab: hex (`0x1f0`, `1f0h`) or decimal (`496`); past the end → the last byte
- The status bar shows the cursor's offset in hex and decimal, the byte's value (`0x7f 127`, once its page is loaded), the selection's length, and the file's size (`1.2 GB (1288490188 bytes)` from 1 MiB up); no language, encoding or EOL
- Find (Cmd+F) on a hex tab searches the bytes, with a mode toggle in the widget — `0x` beside Aa / ab / .* — "Find: Toggle Hex" (`find.toggleHex`, Cmd+Alt+X on macOS, Alt+X on Linux, as the other toggles; kept for the session, like case / whole word / regex):
  - ASCII mode: the query's UTF-8 bytes literally, Aa = case-sensitive for ASCII letters only (off: `a` matches `A`); whole word and regex don't apply on a hex tab (drawn disabled)
  - Hex mode: hex digit pairs, spaces ignored (`7f454c46`, `7f 45 4c 46`, `7F 45`); an odd count or a non-hex character is the widget's error ("hex bytes come in pairs", "not a hex digit: g"), as an invalid regex is
  - Switching mode converts a valid query (ASCII → its bytes as hex pairs; hex → text when every byte is printable ASCII, else the text stays and is re-read)
  - Opening find with a selection seeds the query from the selected bytes in the current mode (hex pairs, or the text when printable)
  - Matches run across row breaks (they're byte ranges, not text); each is highlighted in both columns, the current one as `editor.findMatch`, others `editor.findMatchHighlight`; Enter / Shift+Enter / F3 go to the next / previous one from the cursor, wrapping, scrolling it into view and selecting it. Every query is a fixed number of bytes, so a frame searches only its visible bytes (plus the query's length − 1 each side) for highlights, and next / previous searches straight from the cursor; the "3 of 41" count comes from a whole-file count off the UI thread (`memchr::memmem`; case-insensitive ASCII via a folded copy per chunk), capped at `HEX_MAX_COUNT` (100,000: "? of 100000+"), "…" until it arrives. On a paged file the highlights cover loaded pages only (a match touching a pending page shows when it loads), and next / previous and the count read the file in overlapping chunks off the UI thread ("…" meanwhile; the cursor moves when the match arrives); a newer query, closing the widget or the tab, or quitting cancels them
  - No replace (the replace input stays hidden), no Alt+Enter select-all, no Cmd+D; workspace search still skips binary files
- Changed on disk: the tab re-reads the file (off-thread, by its `Stamp`; a paged one only drops its cache, compared by its metadata) and keeps the cursor's offset, clamped; deleted → "(deleted)" as a text tab. No git gutter, blame, file history, language server, crash backup or auto-save: nothing about it is a text buffer
- Sessions keep a hex tab (path, cursor offset and column, top offset); one whose file is now text reopens as a hex tab still (it was asked for); a missing file drops it. Splits copy it; back / forward records its cursor offset and top (a jump: Go to Offset, Follow Pointer; a closed hex tab reopens there)
- A data inspector (on by default; "Hex: Toggle Data Inspector", `hex.toggleInspector`, palette) beside the rows when the tab is wide enough for 8-byte rows plus the panel, else under them: the bytes from the cursor (a selection's start) as `binary`, `i8` / `u8`, `char`, `i16 short` / `u16`, `i32 int` / `u32`, `i64 long` / `u64`, `f32 float` / `f64 double`, `UTF-8` and `UTF-16`, `—` past the end of the file, `…` while a page loads. Little-endian unless the `hex_byte_order` setting says `"big"`; "Hex: Toggle Byte Order" (`hex.toggleEndianness`, Alt+E on a hex tab) or a click on the header's `LE` / `BE` flips it. A 1 / 2 / 4 / 8-byte selection highlights the rows that wide, and the bytes a highlighted or clicked row covers are outlined in both columns (`hexEditor.inspected`); "Hex: Copy Value" (`hex.copyValue`) copies the clicked row's value, else the first highlighted integer row's. The panel's toggle and the byte order are the session's (saved with it), not a tab's
- Byte grouping: the `hex_group_bytes` setting (1 / 2 / 4 / 8, default 1 = hexdump's look) and "Hex: Cycle Byte Grouping" (`hex.cycleGrouping`, palette; 1 → 2 → 4 → 8, the session's, saved with it) group the hex column into words, `xxd -g` style (one space between groups, the extra space every 8 bytes kept); little-endian prints each group's bytes reversed as `xxd -e` does (`01 02 03 04` → `04030201`), big-endian in file order; the ASCII column never reorders. Rows stay a power of two bytes wide and never narrower than a group; the cursor, selection and clicks still work per byte (a byte's cell is its two digits inside its group); Cmd+C copies hex text grouped as shown (groups by their place in the file)
- Follow Pointer ("Hex: Follow Pointer", `hex.followPointer`, Alt+P on a hex tab, or the `→` beside an inspector's 32 / 64-bit integer row): the u32 at the cursor (a selection's start; a u64 when the selection is 8 bytes or the marked / clicked row is 64-bit) in the current byte order, as an offset: the cursor moves there, recorded for back / forward; past the end, or bytes not loaded yet, is a message and nothing moves
- Copy As ("Hex: Copy As…", `hex.copyAs`): a quick pick of formats for the selection (else the cursor's byte) — hex without spaces (`7f454c46`), with spaces (Cmd+C's), C array (`{ 0x7f, 0x45, 0x4c, 0x46 }`), Rust array (`[0x7f, 0x45, 0x4c, 0x46]`) (over 16 bytes: one line of 16 per row, indented), Python bytes (`b'\x7fELF'`), base64 (`f0VMRg==`), and for 1 / 2 / 4 / 8 bytes the value (its first integer inspector row); the same 16 MiB cap and off-thread read as Cmd+C
- Theme keys: `hexEditor.offset` (dim, as line numbers), `hexEditor.nonPrintable` (the `.` stand-ins and their bytes' hex, dimmed a little, so text in a binary stands out — hexyl's idea, still hexdump's characters), `hexEditor.border` (the `|`s); selection, cursor and find matches reuse the editor's keys
- Deferred: editing bytes (a writable hex editor: overwrite mode, insert / delete, undo, save) — the model keeps that door open (bytes behind one type, edits would be a byte `ChangeSet`); a regex in ASCII mode and `??` wildcards in hex mode (unbounded / variable-length matches need a different highlighting scheme); other column widths (offset base); `*` squeezing; a binary side in the diff view (it still says "binary")

### Image viewer

- When: a file whose first bytes are a PNG, JPEG, GIF (first frame), WebP, BMP or ICO (by content, not name) opens in a read-only image tab from anywhere a file opens (explorer, quick open, the command line, results, back / forward, sessions); one that fails to decode opens in the hex tab with a notice. "View: Reopen as Hex" / "View: Reopen as Image" swap them. Past 16384 px a side or 512 MB decoded the tab says "image too large (W × H)"
- The tab appears at once ("Loading…"); the decode runs off the UI thread. The status bar shows `W × H`, the format, the file size and the zoom (`Fit (37%)`, `200%`)
- Image: Zoom In / Zoom Out (steps 10 %–1600 %), Zoom to Fit (default; never past 100 %), Actual Size: Cmd+= / Cmd+- / Cmd+0 / Cmd+1 (macOS), Ctrl+= / Ctrl+- / Ctrl+0 / Ctrl+1 (Linux), on image tabs only. Arrows, Page Up / Down and the wheel pan; Home resets; Cmd+C copies the path
- Changed on disk → re-decoded, zoom kept (a failed reload keeps the last picture and warns); deleted → marked, picture kept. Splits share the decoded frame; sessions keep path and zoom; back / forward entries are the path
- Terminal: the kitty graphics protocol (Unicode placeholders) where the terminal answers its query at start-up (kitty, Ghostty), half blocks over a checkerboard elsewhere (jmux, tmux, jed's shell tabs). jed-gui paints the picture natively, with Cmd+wheel / Ctrl+wheel and pinch zoom around the pointer and drag panning
- Deferred: [tasks/image_viewer.md](tasks/image_viewer.md)

### File history
Go back to any earlier save of a file, independent of git.

**Storage**
- Per workspace, in `<root>/.jed/history/`
- One folder per file, named by a hash of its workspace-relative path (no deep or long paths)
  - `entries.toml`: relative path + list of entries (id, time, size, content hash)
  - One snapshot file per entry, exact saved bytes (BOM and line endings kept)
- jed creates `.jed/.gitignore` containing `*`, so history is never committed
- `.jed/` hidden from explorer, quick open and search; watcher events under it ignored
- Files outside the workspace: no history

**Recording**
- On every successful save: snapshot the bytes just written
- Skip if identical to the newest snapshot (content hash)
- Written off the UI thread, after the save's rename completes; a history failure never fails the save (log + status message)
- Explorer rename: history moves with the file; delete: history kept
- Explorer rename (F2, or Rename… in a row's right-click menu: New File… / New Folder… / Find in Folder… on a folder, Rename… / Delete, Copy Path / Copy Relative Path / Reveal, File History: Show on a file) edits the name in place; a name with `/` is a path from the entry's folder (`a/b/c.rs` moves it there, making the folders); dragging a row onto a folder moves it (same file operation, so tabs and history follow)

**Limits** (`.workspace` `[history]`)
- `max_entries` per file (default 50; oldest dropped)
- `max_file_size` (default 5 MB; larger files not snapshotted)
- `enabled` (default true)

**UI**
- Command palette: "File History: Show" for the active file
- List of entries, newest first, with relative time and size ("3 min ago · 12 KB")
- Select an entry:
  - Compare: side-by-side diff, entry vs current buffer (reuses the git diff view)
  - Open ("File History: Open"; Space in the Explorer's File History section): the entry's text in a read-only tab titled `a.rs (History: 3 min ago)`, highlighted by the file's language, to select and copy from it; kept by sessions ([Open and restore earlier versions of a file](tasks/hist_versions.md))
  - Restore: replaces the buffer text as one undoable edit; nothing written until you save — or, with "File History: Restore Selection" (palette, unbound) in an opened version or a history / commit compare, just the lines a selection touches, mapped through the version → buffer diff (a file not open opens first; a read-only buffer refuses)
- Also reachable from the explorer (on a file) and the tab bar
  - Explorer: "Explorer: Show File History" (palette, on the selected file) or a file row's right-click menu ("File History: Show"); tab bar: right-click on a tab (activates it), then the same in its menu
  - The file needn't be open: Compare shows the entry against the file on disk (the buffer once it opens); Restore opens the file first, then restores into the buffer

### Explorer (file tree)
- Lazy-loaded directory tree
- Keyboard: arrows to move, Enter to open, Left/Right to collapse/expand
- Mouse: click to select (folders toggle), double-click to open, scroll
- New, rename and delete for files and folders
  - Keys: Enter open, Space open keeping focus, F2 rename, Delete / Cmd+Backspace delete, Cmd+Alt+N new file, Cmd+Alt+Shift+N new folder (Ctrl+Alt on Linux)
  - New file/folder names may contain `/` to create nested folders
  - Delete moves to the system Trash
- Gitignored files and folders are always listed, in a slightly darker grey (task `search_ignored_files`); `.git/`, `.jed/` and `.workspace` excludes stay hidden
- Live refresh through `notify`
- Git status colouring on entries
- "Find in Folder…" (`explorer.findInFolder`; or a folder row's right-click menu): the Search view with that folder as its files to include (folders only, as VS Code)

### Editor
- Multiple cursors — see [Multi-cursor](#multi-cursor)
- Undo/redo with grouped edits
  - Consecutive typing is one step
  - A new step starts when: the cursor moves, ~1 s pause, switching between inserting and deleting
  - Paste, cut and each multi-cursor command are one step each
  - Each step stores the selections from before and after it
- Select with mouse drag, Shift+arrows, double/triple-click
  - Touch layout (`jed_touch`): a press in a text, diff or hex view or a shell runs through `jtui::touch`: a tap places the cursor (double / triple tap select a word / line; a shell whose program reports the mouse gets the click), a swipe scrolls by the rows and columns moved without selecting (a shell's scrollback, or wheel events to a program that reports the mouse), a hold then drag selects from the press, and a hold released without moving opens the context menu the right button would (an Explorer row's menu too; a tab's menu after a hold that lifted it)
- Clipboard — see [Clipboard](#clipboard)
- Find/replace in the file (regex, case, whole word)
  - Same matcher and options as [Workspace search](#workspace-search) and Cmd+D
  - Opens seeded with the selection, or the word under the cursor
  - Highlights every match in view; shows "3 of 41"; Enter / Shift+Enter next / previous
  - Replace one, or replace all as one undo step
  - Alt+Enter turns every match into a selection (as VS Code)
- Auto-indent, bracket matching, auto-close of pairs
- Line numbers, current-line highlight
- Selection highlight (the [Selection highlight](tasks/selection_highlight.md) task, VS Code's `editor.selectionHighlight`): the selected text's other occurrences highlighted, their count in the status bar while the find widget is closed
- Soft wrap (the [Soft wrap](tasks/soft_wrap.md) task), VS Code's `editor.wordWrap`:
  - A `word_wrap` setting (`off` / `on`, default `off`) and "View: Toggle Word Wrap" (`view.toggleWordWrap`, Alt+Z as VS Code; session-only like the render whitespace toggle)
  - Touch layout: `word_wrap` defaults to `on` unless `settings.toml` or `.workspace` sets it
  - Lines wrap at the editor's width (left of the scroll bar), breaking after spaces, else between graphemes (wide chars and tabs never split); continuation rows keep the line's indentation (VS Code's `wrappingIndent: same`); the line number only on a line's first row; no horizontal scroll while wrapping
  - Up / Down, PageUp / PageDown and the goal column work on screen rows; Home / End go to the row's start / end first, then the line's (VS Code); add cursor above / below, box select and line commands stay per line
  - Scrolling, the scroll bar, mouse hits (click, drag, double click, Alt+Click), the find widget and popups (completion, hover) use screen rows; the view's top is a (line, row) pair, kept in sessions
  - Cost: rows per line computed lazily for what's drawn and cached per view by (revision, width), mapped through edits; the scroll bar's total from a per-line row count kept current incrementally; a 1 MB single-line file stays within the frame budget
  - Diff tabs and task tabs don't wrap
- Back / forward navigation (VS Code's Go Back / Go Forward): return the cursor to where it was before a jump, across files and tabs
  - A location is recorded on jumps: opening or switching files, go to line / definition / references, search and problem results, F4 / F8, Cmd+Home / End, and any click or move of 10+ lines in one step; edits record nothing
  - One history per window: entries are (group, file, primary selection, scroll) that follow edits, at most 50 (VS Code's); going back first records where you are; closed tabs reopen (a closed group's in the active one), files gone from disk are skipped, a diff tab counts as its file; going back then jumping elsewhere drops the forward entries
  - Keys: Ctrl+- / Ctrl+Shift+- (Linux Ctrl+Alt+- / Ctrl+Shift+-); the mouse's back / forward buttons (buttons 8 / 9)
- Indentation per buffer (the [Indentation](tasks/indentation.md) task), VS Code's `editor.detectIndentation`:
  - A `detect_indentation` setting (default true): on load and after a reload, spaces vs tabs and the indent size are guessed from the first ~10k lines (VS Code's `guessIndentation`: line-to-line indentation deltas; ties and files with too little indentation keep the settings); a Makefile (`LanguageConfig::insert_spaces: Some(false)`) always uses tabs
  - The result is stored per buffer (every split of it follows) and overrides the language's / settings' `insert_spaces` and `tab_width` everywhere they are read: typing Tab, Enter and auto-indent, indent / outdent, comment line, completion re-indenting, the drawn width of a tab, column maths (Up / Down, box select) and the LSP `FormattingOptions`
  - The status bar shows `Spaces: 4` / `Tab Size: 4`; a click opens "Indent Using…"
  - Commands (palette, unbound): "Indent Using Spaces" / "Indent Using Tabs" (a picker of sizes 1–8, the current one marked), "Change Tab Display Size" (tabs' drawn width only), "Detect Indentation from Content", "Convert Indentation to Spaces" / "Convert Indentation to Tabs" (every line's leading whitespace rewritten at the buffer's size, one `EditKind::Other` step)
  - Session-only: a buffer's choice lasts until it's closed or re-detected on a reload (not kept in sessions)
- Minimap: see [Stretch goals](#stretch-goals)

### Clipboard
- Local: system clipboard through `arboard`
- Over SSH (`SSH_TTY` set) or if `arboard` fails: copy through OSC 52
- Paste from the terminal (Cmd+V) arrives as a bracketed-paste event; handle it the same as clipboard paste
  - macOS: jed leaves Cmd+V to the terminal, so paste works the same locally and over SSH (most terminals block OSC 52 reads)
  - Linux: Ctrl+V reads `arboard`; the terminal's own Ctrl+Shift+V still arrives as bracketed paste
  - Cmd+C / Cmd+X must reach jed (the terminal's copy would take screen text, not the selection): add them to `docs/terminals/`
- Copy or cut of a whole line (empty selection) marks the clipboard entry; pasting it inserts above the cursor's line (VS Code behaviour)
- Copy/cut with an empty selection takes the whole line (VS Code behaviour)
- Multi-cursor copy/paste rules: see [Multi-cursor](#multi-cursor)

### Multi-cursor
The VS Code behaviour, especially Cmd+D and Cmd+Shift+L, is a must-have.

**Model**
- A view holds a list of selections, never a single cursor; one cursor is just a list of length 1
- Each selection has an `anchor` and a `head` (`ByteIdx` — see [Text positions](#text-positions)), plus a remembered `DisplayCol` for up/down movement
- One selection is primary: it's the one scrolled into view and the one shown in the status bar
- Keep the list sorted; after every command merge selections that overlap or sit at the same position
  - Two non-empty selections that only touch stay separate (e.g. Cmd+D on `a` in `aaaa` gives 4); a cursor touching a selection merges into it (VS Code)
- Apply an edit at every selection in one transaction, working from the last to the first so earlier offsets stay valid
- One undo step covers the whole multi-cursor edit and restores the selection list from before it; redo restores the selection list from after it

**Commands**
| Action | macOS | Linux |
|---|---|---|
| Add selection at next match | Cmd+D | Ctrl+D |
| Select all matches | Cmd+Shift+L | Ctrl+Shift+L |
| Skip this match, go to next | Cmd+Alt+D | Ctrl+Alt+D |
| Markdown preview to the side | Cmd+Alt+V | Ctrl+Alt+V |
| Undo last cursor change | Cmd+U | Ctrl+U |
| Add cursor above / below | Cmd+Alt+Up/Down | Ctrl+Alt+Up/Down (_clashes with GNOME workspace switch_) |
| Cursor at each selected line's end | Shift+Alt+I | Shift+Alt+I |
| Add / remove cursor | Alt+Click | Alt+Click |
| Box (column) select, mouse | Shift+Alt+drag | Shift+Alt+drag |
| Box (column) select, keyboard | Cmd+Shift+Alt+arrows, Ctrl+Shift+Up / Down | Ctrl+Shift+Alt+arrows, Ctrl+Shift+Up / Down |
| Back to one cursor | Esc | Esc |

- Shift+drag is often grabbed by the terminal for its own selection, so the keyboard box select is the reliable path

**Cmd+D in detail (copy VS Code exactly)**
- With an empty cursor: select the word under it, and match **whole words only** from then on
- With text selected: search for that text literally, with the find widget's case and whole-word options (both off by default, so case-insensitive — VS Code's `findOptions` mode)
- Search starts after the most recently added selection and wraps around the file
- Skip matches that are already selected
- Scroll to show the new selection
- Cmd+Shift+L uses the same matching rules but adds every match at once

**Editing at many cursors**
- Typing, Backspace, Delete, Enter, Tab and indent all run at every cursor
- Word and line movement (Alt/Cmd+arrows, Home/End) move every cursor
- Auto-close pairs and auto-indent apply at each cursor
- Copy joins the selections with newlines
- Paste: if the clipboard has as many lines as there are cursors, give each cursor one line; otherwise paste the whole thing at every cursor
- LSP completion is inserted at every cursor

**Rendering**
- The terminal has only one hardware cursor: put it on the primary selection and draw the others as reversed cells
- Draw a selection background for every selection
- Status bar shows "N selections" when there's more than one

**Performance**
- Cmd+Shift+L on a 1 MB file can create a lot of selections: find matches on the rope without copying it to a string, and apply all edits as one batch
- _TBD: cap the number of selections? VS Code has no cap_

### Splits
- Split right / split down
  - Layout is a binary split tree (`layout::SplitTree`); 1-cell divider lines between groups
  - New group shows the active tab's buffer, same cursor and scroll, and gets focus
- Focus groups by keyboard and mouse
  - Cmd+1–8 in reading order; one past the last group splits right (as VS Code)
  - Click in a group's tab bar or text focuses it; mouse wheel scrolls the group under the mouse without focusing
- Resize splits by dragging dividers
  - Minimum group size 12 cols × 4 rows
- Drag tabs with the mouse: along the bar to reorder, onto another group's bar or editor to move it there (an empty group closes), onto an editor within a quarter of its width or height of an edge to split that group on that side and move it into the new split
  - The drop target is shaded while dragging (a theme key); a press that never leaves its tab is a click; Esc or a release outside any target cancels
- Touch layout (`--touch` on the command line, or `touch_layout = true` in `settings.toml`, applied on Reload Settings): every group's tab bar, the terminal area's too, is 3 rows tall with 2 cells of padding, a 3-cell close target, 3-cell `‹` / `›` and a `+` that opens a tab in its group; a swipe on a bar scrolls its tabs, a tap acts on release, a hold lifts a tab to drag to another group or onto a split edge — [tasks/jed_touch.md](tasks/jed_touch.md)
- Touch layout: no side-by-side groups. They merge at start-up (after the session restores) and when a settings reload turns the layout on: each `Right` split's tabs are appended left to right, a buffer in both keeps one view (the focused group's), the focused tab stays active, `Down` splits stay; the session saves the merged layout and nothing is restored when the layout turns off. Split Editor Right, Cmd+N past the last group, the Markdown and commit side splits and a left or right edge drop split down. The terminal area's splits are left alone
- Same buffer open in several views
  - Edits (incl. undo/redo) map every other view's selections and viewport through the changes
  - Cursors at an insertion point in other views stay before the inserted text
- Closing a group's last tab closes the group (never the last group)
- Unsaved-changes prompt only when closing the last tab showing the buffer, across all groups
- Inactive group's active tab drawn dimmer; terminal cursor only in the focused group

### Syntax highlighting
- tree-sitter grammars + `highlights.scm` queries per language
- Start with C/C++ and Python grammars to match the first LSPs
- Re-parse incrementally on edit
- Initial parse off the UI thread; show plain text until it's ready
- Run highlight queries on the visible range (plus a margin) only

### Syntax plugins
More languages without rebuilding jed (the [Syntax plugins](tasks/syntax_plugins.md) task). A plugin is a tree-sitter grammar's sources plus a manifest in `~/.config/jed/languages/<id>/`; jed compiles it with the system C compiler and loads the result as a shared library.
- **Why this is possible:** Rust has no stable ABI, so a Rust `dylib` exposing jed's own types would have to be built with the exact compiler and crate versions jed was, and plugins in that style are out. A tree-sitter grammar isn't one: its whole interface is one C function, `const TSLanguage *tree_sitter_<name>(void)`, and the `TSLanguage` tables it returns carry an ABI version that the `tree-sitter` crate checks (0.27 accepts 13–15). Neovim and Helix load grammars the same way. jed takes the symbol through `libloading`, wraps it with `tree_sitter_language::LanguageFn::from_raw` and checks `Language::abi_version()` before any parse. Queries (`highlights.scm`) are plain text, compiled at runtime as the built-in ones are
- **Layout** (one directory per language, as `~/.config/jed/themes/` holds themes):
  - `language.toml`: `id` (the VS Code / LSP language id, e.g. `lua`), `name` (status bar: `Lua`), `symbol` (default `tree_sitter_<id>`), `[files]` with `extensions`, `filenames` and `shebangs` (program names, as the built-in shebang table), and the `LanguageConfig` fields under their own names: `line_comment`, `brackets` (`["()", "[]", "{}"]`), `pairs` (`[{ open = "'", close = "'", not_in = ["string", "comment"] }]`), `surround`, `insert_spaces`, `tree_tokens`; plus `comment_kinds` / `string_kinds` / `code_kinds` for node kinds the name rule in `Syntax::scope_of` misreads. Missing fields take the plain `config(…)` defaults. Read leniently, like `settings.toml`: unknown keys and bad values are reported, the rest still applies
  - `src/parser.c`, optional `src/scanner.c` or `src/scanner.cc`, `src/tree_sitter/*.h`: as a grammar's repository ships them (no tree-sitter CLI or `grammar.js` step: grammars commit the generated parser)
  - `queries/highlights.scm` (the grammar's own), then an optional `queries/jed.scm` appended after it, as `queries/<lang>.scm` follows the built-in ones (later patterns win)
  - Or, instead of `src/`, a prebuilt `parser.so` / `parser.dylib`, loaded as is
- **Building:** jed writes `parser.so` (Linux) / `parser.dylib` (macOS) next to `src/` with `$CC` (else `cc`; `$CXX` / `c++` when there's a `scanner.cc`): `-shared -fPIC -O2 -I src` (`-dynamiclib` on macOS). `build.toml` beside it records a SHA-256 of the sources, the compiler and the platform, so a build is redone only when one changes (stamps, never file times, as for files on disk). Builds run off the UI thread, one at a time, after startup; until a language's grammar is there its files open as that language but uncoloured, then get coloured. Each build's command line and compiler output go to a tool log (`Tool::Grammar(id)`, a row in the Tools view); a failure is reported once with `App::notify` and the language stays uncoloured. "Languages: Rebuild Syntax Plugins" (palette, unbound) rebuilds all of them
- **Loading:** a library is never unloaded (trees, queries and parsers point into it), so it is leaked for the life of the process; a bad file — missing symbol, ABI outside 13–15, a query that fails to compile (reported with its row and column) — is reported and that language falls back to no grammar. A plugin's grammar runs in jed's process: a crashing grammar crashes jed (the panic hook doesn't see a segfault: crash backups are what protect the text)
- **Languages:** `Language` stays `Copy`: plugins are `Language::Plugin(PluginId)`, an index into a registry filled once in `main` from the manifests (before raw mode, as `settings.toml`), with the grammar and query installed later; `id()`, `name()` and `config()` return the plugin's (leaked, `'static`); `from_id` finds plugin ids, so `.workspace` `[files] associations` and `[lsp.<id>]` work for them unchanged. Captures map through the same `highlight_for` / `KEYS` / `ALIASES` (no new theme keys; unknown captures are plain, logged once at debug). A plugin can't reuse a built-in id (reported; replacing a built-in grammar is deferred). Detection: associations, built-in exact names, then plugin filenames, then plugin extensions, then built-in extensions (a plugin claiming `.h` wins), then shebangs, built-in first
- **Making one is meant to be easy** — copy the template, swap the grammar, check it:
  - **The template:** `jed/examples/languages/cmake/` in the repo is jed's built-in CMake redone as a plugin: a `language.toml` with every key set and commented (what each one does, which VS Code `language-configuration.json` field it matches), tree-sitter-cmake's `src/` (its `LICENSE` beside it) and jed's own `queries/cmake.scm` as `queries/highlights.scm`. Tests keep it honest: its manifest must give exactly the built-in CMake's `LanguageConfig` and detection (`CMakeLists.txt`, `*.cmake`), and once built its highlight spans on the CMake test snippet must equal the built-in's, so the template can't drift from what jed really does
  - **`jed --new-language <id>`** (prints and exits, before raw mode) copies the template into `~/.config/jed/languages/<id>/` with `id`, `name`, `symbol` and the file lists filled in and `src/` left empty for the grammar's files, and prints the steps: copy the grammar repository's `src/` and `queries/highlights.scm` in, edit `language.toml`, run the check
  - **`jed --check-language <id>`** (prints and exits) reads the manifest (every error with its line), builds the grammar (compiler output shown), loads it, compiles the query (errors with row and column), and lists captures that map to no theme key (with the keys they could alias to), the comment / string node kinds `scope_of` will see, and a sample file's highlighting as coloured text when given `--sample <file>`; exit status 0 only when nothing failed
  - **`docs/syntax-plugins.md`**: the walk-through (Lua from scratch with the two commands), every `language.toml` key, how captures become colours (`KEYS` / `ALIASES`, the table of theme keys), the `jed.scm` override rule, ABI versions, and troubleshooting by error message
- **Trust:** only the user's own `~/.config/jed/languages/` is read. A `.workspace` can associate files with a plugin's id but never add, build or point at a plugin: a cloned repository must not be able to make jed compile and load its code
- Above 1 MB: best effort; highlighting off past a configurable limit
- One built-in dark theme, modelled on VS Code Dark+
- Truecolor; fall back to 256 colours where the terminal lacks it
- Custom themes: see [Stretch goals](#stretch-goals)
- Detect language from file extension and shebang

### LSP
- First servers: `clangd`, `ty` (Astral's Rust type checker, `ty server`; chosen over pyright to avoid Node)
- SCons: treat `SConstruct`, `SConscript` and `*.scons` as Python
  - SCons injects globals (`Environment`, `Import`, …) that the server flags as undefined; ship a `__builtins__.pyi` with them if ty treats its names as built-ins (pyright does)
  - _Verify early: ty analyzes files without a `.py` extension when opened with `languageId: python`_
  - Best effort: if ty can't do either, SCons files get what ty gives them and it's noted as deferred
- Server per language set in config / `.workspace`: `[lsp.<id>]` (`command`, `args`, `init_options`) in `.workspace` (when trusted) or in the user's `settings.toml` (always trusted: the user's own file); a trusted `.workspace` entry wins, then `settings.toml`'s, then the built-ins (`clangd`, `ty`, `rust-analyzer`). An id that is neither built-in nor a syntax plugin's is reported
- Incremental text sync (`didChange` with ranges), never full text per keystroke
- Idle stop (the [Stop idle language servers](tasks/lsp_idle_stop.md) task): servers stop after `[lsp] idle_stop_minutes` (default 60, `0` = never; in `settings.toml` and `.workspace`, which wins) without user input (a key, mouse event, paste, focus gained, or a Claude language server query) and start again on the next input, documents reopened; diagnostics stay until the restarted server publishes; the Tools view shows them as "stopped (idle)"
- Request `positionEncoding: utf-8`; fall back to UTF-16 — see [Text positions](#text-positions)
- v1 features:
  - Diagnostics (squiggles plus the Problems list)
  - Completion
  - Hover
  - Go to definition (F12)
  - Find references (Shift+F12)
  - Switch Header/Source (Alt+O): clangd's `textDocument/switchSourceHeader`, else a same-stem file of the other kind in the folder
  - Rename symbol (F2)
  - Format document
- Language features (the [Language features](tasks/lang.md) task):
  - Go to symbol in file: Cmd+Shift+O (`@` in quick open, VS Code): `textDocument/documentSymbol`, flattened with containers; rows: kind icon (like completion's), name, container dimmed; moving the selection previews the place (scrolls the editor, Esc restores), Enter goes there (recorded for back / forward); no server: a message (tree-sitter `tags` queries later)
  - Go to symbol in workspace: `#` in quick open and a palette command, no key (Cmd+T stays Focus Terminal 1): `workspace/symbol`, re-requested as the query changes (debounced, older requests cancelled); same rows plus the file
  - Signature help: `textDocument/signatureHelp` on the server's trigger characters (`(`, `,`) and Cmd+Shift+Space: a popup above the cursor with the signature, the active parameter highlighted (`editorHoverWidget` colours, `popup::place`), its doc below; follows typing, closes on `)` / Esc / leaving the call; Up / Down cycles overloads while shown; coexists with the completion list (completion below, signature above)
  - Breadcrumbs and sticky scroll, a setting each (`breadcrumbs`, `sticky_scroll`), off by default: a row above the editor with the path and the symbols enclosing the cursor (the tree-sitter tree, else `documentSymbol`), a click on a crumb opening a picker of its siblings; sticky scroll pins the enclosing blocks' first lines at the top while scrolling (VS Code's)
- Diagnostics and quick fixes (the [Diagnostics and quick fixes](tasks/fixes.md) task):
  - Diagnostics in hover (VS Code's): resting the mouse on a squiggle shows its diagnostics in the hover popup — today the message is only in the status bar (cursor line) and Problems. Every diagnostic of the buffer's `Marks` under the pointer (`overlapping(at, at + 1)`, plus empty marks at `at`, or at the line end for the char before, where they're drawn), most severe first: the severity icon in its colour (`Severity::icon` / `icon_key`), the message (plain text, multi-line kept, wrapped as hover lines are), then `source(code)` dimmed (`ty(unresolved-reference)`, a theme key such as `editorHoverWidget.source`); several separated by a rule; then a rule and the server's hover below when it gives one
    - The diagnostics show when the rest ends, without waiting for the server; the hover request still goes out and its answer is appended to that popup (same group / buffer / revision / pointer run). No server, no `hoverProvider`, or a null / failed answer leaves the diagnostics-only popup (no "No hover information"). The popup's range is the union of the marks' ranges and the word, so moving along a long squiggle keeps it open; edits, scrolling and tab switches close it as now
    - `app/hover.rs`'s `hover_target` returns `None` on whitespace and past a line's end: a cell carrying a squiggle counts (trailing-whitespace warnings, a squiggle on a space, an empty range at a line end), other whitespace still doesn't
    - "Show Hover" (`editor.showHover`, Cmd+Alt+I) does the same at the cursor; "No hover information" only when neither exists
    - The popup's lines gain kinds (e.g. `Kind::Diagnostic(Severity)` / `Kind::Source`, built by `hover::diagnostic_lines`), so `ui::hover` keeps wrapping, scrolling and sizing one list of lines
  - Code actions / quick fixes: Cmd+. (Ctrl+. on Linux) lists `textDocument/codeAction` for the cursor / selection with the diagnostics there (quick fixes first, preferred marked, disabled ones greyed with their reason) in a popup list at the cursor; applying one runs its `WorkspaceEdit` (`rename::parse_workspace_edit` / `App::apply_*` like rename, one undo step per file) and/or its `command` (`workspace/executeCommand`; server-sent `workspace/applyEdit` answered by applying it, where today `server.rs` refuses it); `codeAction/resolve` when the server needs it (`resolveSupport` for `edit`); a lightbulb `💡` in the gutter on the cursor line when actions exist (requested after a short rest, cached by revision)
    - The request's `context.diagnostics` are the server's own diagnostics as it published them (range, `code`, `data`: rust-analyzer and clangd find their fixes by them), so each published diagnostic keeps its raw JSON alongside `diagnostics::Diagnostic` (in `lsp::diagnostics::Item` / the `Arc`); only that server's diagnostics go to it
  - The hover's diagnostics section ends with a "Quick Fix…" row when the server offers fixes there (asked with the hover): clicking it opens the Cmd+. list for that diagnostic, as VS Code
- Snippets (the [Snippets](tasks/snippets.md) task): completions whose `insertTextFormat` is a snippet keep their tab stops instead of being flattened by `completion::strip_snippet`
  - Advertise `snippetSupport: true` (and `insertReplaceSupport` as now); parse LSP / TextMate snippet syntax: `$1`, `${1:default}` (nested), `$0`, choices `${1|a,b|}` (the first choice inserted; the others as a completion-style list while on that stop), variables (`$TM_FILENAME`, `$TM_SELECTED_TEXT`, `$CLIPBOARD`, `$TM_LINE_NUMBER`, … resolved; unknown ones become a placeholder with their name, VS Code), `\$` / `\}` escapes; transforms (`${1/re/fmt/}`) parsed and applied to mirrors
  - A snippet session per view: each tab stop a set of byte ranges (every mirror of it, at every cursor the snippet was inserted at) mapped through edits like diagnostics' marks; the first stop selected (all its ranges as selections), Tab / Shift+Tab go to the next / previous stop, the last Tab (or `$0`) ends it with the cursor at `$0`; Esc, a click, or an edit / move outside the current stop's ranges ends it; typing in a stop edits every mirror at once (they're selections)
  - Placeholder ranges drawn with `editor.snippetTabstopHighlightBackground` (and `…FinalTabstopHighlightBorder` for `$0`); a `Context::Snippet` (parent `Editor`) holds Tab / Shift+Tab / Esc while a session runs, so Tab indents again afterwards
  - Insertion stays one undo step (`completion::insert`, multi-line text re-indented per line as now); undo inside a session ends it
  - Deferred: user snippets (`~/.config/jed/snippets/<language>.toml` and a picker, VS Code's "Insert Snippet"), snippets from code actions, nested sessions (a snippet completed inside a snippet replaces the outer session)
- Later: inlay hints, semantic tokens

### Git (view and stage only)
Everything else (commit, branch, push, pull, …) is done from the command line.
- Source Control panel: staged, unstaged and untracked files, kept up to date through `notify`
- Gutter markers for added, modified and deleted lines
- Diff view, one file at a time:
  - Open it by clicking or pressing Enter on a file in the Source Control panel, or with "Open Changes" in the command palette for the current file
  - An unstaged file shows the working tree against the index; a staged file shows the index against HEAD
  - Side by side (target terminal width > 120 columns)
  - Opens in an editor tab, so it can be split like any other tab
  - Jump to next / previous change
  - An Open File button in its header opens the file at the cursor's line; "Git: Toggle Changes / File" (`git.toggleChanges`, unbound) switches between a file and its diff tab (the group's own, else its changes), each at the other's cursor line
- Stage / unstage a whole file or a single hunk
  - From the diff view and from the gutter
  - Hunks always come from the file on disk, never the buffer
  - Before staging: no outstanding writes to the file
    - Buffer dirty → prompt to save first
    - Save in flight → wait for it to finish
    - Then recompute the diff from disk and stage
- Git history (the [Git history](tasks/git_history.md) task), read-only:
  - A "Git History" section in the Explorer view, under the tree (the side panel split vertically: a header row with the section's title, collapsible, and a draggable divider between the two; VS Code's Timeline): the commits that touched the active editor's file (a diff tab counts as its file), newest first — summary, author, relative date (`history::ago`), short id dimmed; nothing for a file outside a repository or untracked ("No history")
    - `git log -- <path>` on HEAD: a `git2` revwalk with the path filter (commits whose tree entry for the path differs from every parent's, as git's default history simplification), off the UI thread, read in pages of 200 as the list scrolls; refreshed when HEAD moves; renames are followed (`git log --follow`): each queued commit carries the path it is followed under, and a commit that renames the file in switches to the old name, so the list continues past the rename
    - Selection, scrolling and the scroll bar like the other side lists (`Scrollable`); Enter or a click opens the commit
  - A commit tab (a read-only text tab, as a log tab: one buffer per commit, reused; the editor's cursor, selection, find, copy and splits): the commit as `git show --stat <commit>` prints it, with git's default colours (theme keys): `commit <full id>` (yellow) with `Merge: a b` for a merge, `Author: Name <email>`, `Date:` (git's default date format, the commit's own offset), the message indented four spaces, then the stat — ` path | 12 ++++++--` per file (insertions green, deletions red, the graph scaled to the tab's width as git scales to the terminal's; `Bin 0 -> 1234 bytes` for binary; renames `old => new` with git's default rename detection), then ` 3 files changed, 10 insertions(+), 2 deletions(-)`
    - Diffed against the first parent (what `git show --stat` prints for a merge too, git 2.53); a root commit against the empty tree. The `Merge:` header labels a merge's stat
    - Scrolls, selects and copies like a read-only editor (the text is plain; colours come from the line kinds); the file's own row in the stat is highlighted
    - Enter or a click on a stat row opens that file's change in a diff tab in the group to the right of the commit tab's (split right when there's none; reused for the next file clicked): the parent's text ↔ the commit's (`diff_view::Text::Commit`, a new side: a blob read from a commit's tree by path), titled `name (abc1234)`; no staging or revert buttons
    - The file's full content at a commit, as a read-only version tab titled `a.rs (abc1234)` to select and copy from (and restore selected lines from): Alt+Enter on a commit tab's stat row, or "Git: Open File at Commit" / the Open Version button on a commit diff ([Open and restore earlier versions of a file](tasks/hist_versions.md))
  - Sessions keep commit tabs and commit diff tabs by commit id (dropped when the commit is gone), the section's collapsed state and divider position
- Merge conflicts (the [Merge conflicts](tasks/conflicts.md) task): editing a conflicted file, not merging (`git merge` / `rebase` stay on the command line)
  - A conflict is `<<<<<<<` … (`|||||||` base …, diff3 / zdiff3) `=======` … `>>>>>>>` at line starts, found by a line scan of the buffer (not the tree), cached by revision; nested or unterminated markers aren't a conflict
  - Drawn: the current block, the incoming block and the base block in VS Code's merge colours (`merge.currentHeaderBackground` / `.currentContentBackground`, `merge.incomingHeader…` / `…Content…`, `merge.commonHeader…` / `…Content…`), the marker lines labelled after their text (`(Current Change)` / `(Incoming Change)`, dim, as blame is drawn); an action row of buttons after the `<<<<<<<` line's text: Accept Current · Accept Incoming · Accept Both · Compare (clickable, `HitMap`), dropped from the right when they don't fit
  - Commands (palette, unbound unless noted): "Merge Conflict: Accept Current / Incoming / Both / None" for the conflict at each cursor (or every conflict a selection touches), "… Accept All Current / All Incoming / All Both" for the file, "Next / Previous Conflict" (Alt+F8 / Shift+Alt+F8 — check against F8's problems first), "Compare Current Conflict" (a diff tab of current ↔ incoming, read-only, no staging); each accept is one `EditKind::Other` step through `Buffer::edit`
  - Gutter / scroll bar: none in the milestone (git markers already show the region as changed); the status bar shows "2 conflicts" for a file with markers
  - Source Control: conflicted files in their own "Merge Changes" section above Staged (VS Code), `!` and `gitDecoration.conflictingResourceForeground`; opening one opens the file (not a diff); Stage File on a conflicted file = `git add` (marks it resolved), asking first when the buffer still has markers; a Merge Changes row's right-click menu (and the palette's "Git: Resolve Conflicts Using Ours / Theirs") takes one side whole and stages it (`git checkout --ours|--theirs` + `git add`; `git rm` when that side deleted it)
- Discard and line-level staging (see [Tasks](#tasks)): "Git: Discard Changes" for a whole file and staging / unstaging / reverting only the selected lines — see [Tasks](#tasks)
- Current branch shown in the status bar (read-only)

### Git editor (commit messages)
jed as git's editor (the [Git editor](tasks/git_editor.md) task): `git config --global core.editor "jed --wait"`. git still does the commit; jed only edits the message file, so this stays inside "view and stage only".
- **Languages:** "Git Commit Message" (`git-commit`, VS Code's id) on tree-sitter-gitcommit: `COMMIT_EDITMSG`, `MERGE_MSG`, `SQUASH_MSG`, `TAG_EDITMSG`, `EDIT_DESCRIPTION`, `NOTES_EDITMSG` by name. Coloured: the subject, its overflow past 50 columns (`overflow`, drawn as a warning), the blank line rule (text on line 2 flagged), comments, the status comment's branch names, change kinds and paths, trailers (`Signed-off-by:` keys), and below the scissors line (`# --- >8 ---`, `git commit -v`) the diff by line kinds (`diff --git`, `@@`, `+`, `-`: the diff view's theme keys) since jed has no injections. `LanguageConfig`: `#` line comment (Cmd+/), no auto-closed `'` (apostrophes in prose), `[` `(` brackets
  - "Git Rebase Message" (`git-rebase`, `git-rebase-todo`) opens as that language uncoloured but with `#` comments; its grammar (tree-sitter-git-rebase isn't on crates.io) is deferred — a syntax plugin can supply it. `addp-hunk-edit.diff` (`git add -p`, `e`) is plain text until there's a diff language
  - `core.commentChar` other than `#` (or `auto`): deferred; the grammar assumes `#`
- **Rulers:** a `rulers` setting (column list, default `[]`, VS Code's `editor.rulers`) drawn as a thin vertical line (`editorRuler.foreground`) behind the text; `git-commit`'s `LanguageConfig` defaults it to `[72]` (the body's wrap column; the subject's 50 is the overflow colour); a `rulers` the user set (even `[]`) wins over that default
- **Editor mode:** `jed <file>` where the file is one of git's message files inside a git directory (`.git/`, `.git/worktrees/<name>/`, a bare repo, `$GIT_DIR`: the parent holds `HEAD`), or `--wait` on any file, starts jed lean, for one file:
  - The root is the repository's work tree (so `.workspace` settings and associations apply), but nothing per-workspace happens: no session restored or written, no recent-workspace entry, no trust dialog, no language servers or tasks, no file history (paths under `.git/` never get any); the side and bottom panels stay closed (this is [single file mode](tasks/single_file_mode.md) with the git bits below)
  - The cursor starts at line 1, column 1 (git leaves the message empty above its comments); the status bar hint: "Save and close to commit · an empty message aborts"
  - Closing the file's last tab quits jed (Cmd+W), as does Cmd+Q; unsaved changes prompt as usual; the exit status is 0 — git aborts on an empty message itself, so "abort" is: delete the text, save, close (or quit without saving a message git left empty)
  - Crash backups still run (the message is the one thing worth keeping)
- **From a task terminal** (the [Tasks](#tasks-throwaway-terminals) PTYs): `git commit` run in a task must not start a second jed inside the first. jed listens on a Unix socket and tells its task processes where it is, as VS Code (`VSCODE_IPC_HOOK_CLI` in its integrated terminal), Neovim (`$NVIM` in `:terminal`) and Emacs (`with-editor`'s `emacsclient`) do:
  - The socket: `$XDG_RUNTIME_DIR/jed/<pid>.sock` (else `$TMPDIR/jed-<uid>/`, macOS's `TMPDIR` included), the directory `0700`, removed on quit and in the panic hook; listened on with tokio from `App::start` (not in tests unless a dir is set, as sessions). Only task PTYs get `JED_IPC=<path>` in their environment: nothing is advertised globally, so `jed` in an ordinary shell runs on its own
  - A `jed [--wait] <file>[:line[:col]]` started with `JED_IPC` set connects before doing anything else and sends one JSON line (`{"open": "<abs path>", "line": …, "col": …, "wait": true}`); the running jed opens the file in the active group as quick open does (the git message rules above: language, cursor at 1:1), focuses the editor, and with `wait` answers `{"closed": true}` when the buffer's last tab closes (any group) — the client prints nothing and exits 0; without `--wait` the answer comes at once. jed quitting first drops the connection: the client exits 1 (git then aborts)
  - A stale or refused socket (jed gone, another user's) falls back to starting jed normally, logged
  - Deferred: a global registry (`jed <file>` from any shell opening in an already running jed of that workspace, as `code` does): terminal editors open where they're started, and Recent Workspaces' kitty integration already finds a running jed

### Code review
Review a Gitea, GitHub or GitLab merge request (MR) on its checked-out branch (the [Code review](tasks/mr_review.md) task). git itself stays on the command line: jed talks to the forge's API and never commits, fetches or pushes.
- A Code Review view in the activity bar: the MR's summary, the files changed since the merge base, and its conversations
- Clicking a file opens an inline diff in a new tab; its new side is the file's own buffer, so definition, references and hover work on every line that isn't deleted
- Other people's comments appear between the code lines; comments on lines changed since are listed as outdated
- Selecting lines starts a comment in an inline box; a saved comment goes into the user's pending review on the forge (GitHub's PENDING review, GitLab's draft notes, Gitea's PENDING review; `review_drafts_on_forge`, on by default) and is kept locally as the record of its lines and text. A refresh reads the pending review back (drafts made on the website appear, ones submitted elsewhere go); Submit Review (Comment, Approve or Request Changes) publishes it in one step and Discard Review deletes it. A reply from the box is a draft in the pending review too; the box's [Comment Now] posts a reply or a line comment at once instead, outside the pending review (GitHub and Gitea only while there is none). A draft the forge can't hold stays local and is posted the old way. Claude's drafts (`review_draft_comment`, `review_draft_reply`) join the pending review when made, but only the user publishes it
- The comment box has a formatting toolbar row (bold, italic, underline, strikethrough, code, link, quote, lists, heading: [Formatting buttons](tasks/review_comment_format.md)) that wraps or prefixes the selection with the Markdown the MR's forge renders; each is also a palette command
- Apply Suggestion edits the buffer as one undo step, without committing; it refuses when the lines have changed
- Hosts and token variables come only from `~/.config/jed/forges.toml`, never from a workspace

### Tasks (throwaway terminals)
- A terminal is spawned for one task, then thrown away when it finishes
- Templates: name, command, cwd, env — in `.workspace` and/or `~/.config/jed/tasks.toml` (see [Workspace](#workspace))
- Run from the command palette: "Run Task" (_TBD: shortcut_)
- Each run gets its own tab in the bottom panel
- Runs in a PTY, so tools keep their colours and progress bars
- On exit: show the exit code and keep the output until the tab is closed
- Kill a running task
- Environments (the [Task environments](tasks/task_environments.md) task): named sets of variables (`[environments.<name>]`, in `.workspace` and `tasks.toml`) that a task's `command`, `cwd` and `env` values use as `{{NAME}}` — a Debug and a Release build from one task. "Tasks: Select Environment" (`task.selectEnvironment`) or the status bar's `Env:` item picks one (or none); kept in the session
- Out of scope for tasks: a general-purpose interactive shell — the [Integrated shell](tasks/shell.md) task adds one as its own editor tab
- Later: parse compiler errors into the Problems list (`file:line:col`)

### Tools and logs
- A Tools view in the side panel (its own activity bar icon), like VS Code's Output panel: every tool jed runs, one row each with its state
  - Each language server: name / command, language, root, state (starting / running / failed / exited), its progress if any, a badge when its log has errors
  - Task runs: name and status; the row focuses the run's panel tab (no second copy of its output)
  - "jed": jed's own background work (git, file watcher, parses, workspace search, crash backups) as one log
  - Selection, scrolling and the scroll bar as the other side lists; Enter or a click opens the row's log
- A log is a read-only editor tab, one per tool, reused when opened again (e.g. `rust-analyzer (log)`): find, copy, select all, scrolling and splits work as in any editor; it follows the tail while the cursor is on the last line (as VS Code's Output), else stays put; never dirty, no undo, not typed into
- Each log is an in-memory ring (the last 10,000 lines / 2 MB, the oldest dropped), filled off the UI thread:
  - A language server: its stderr, its lifecycle (start with the command line, the server info from `initialize`, exit / crash with the code), `window/logMessage` / `window/showMessage` (with type); its JSON-RPC traffic only while a protocol trace is on for it
  - "jed": jed's own `tracing` events at the current log level (the same lines as the log file)
- Commands: "Tools: Show" (`tools.show`), "Tools: Open Log" (`tools.openLog`, a picker), "Tools: Clear Log", "Tools: Toggle Protocol Trace" and "Tools: Restart Server" (a language server: a failed one otherwise stays failed until jed restarts); unbound
- Cost: appends batched per frame; drawing reads only the visible lines, as any buffer
- Logs are transient in the editor: log tabs are never saved in sessions (a restart shows none) and the rings start empty
- On disk too: each tool's lines are also appended (off the UI thread, batched) to `<state dir>/logs/tools/<tool>.log` (e.g. `rust-analyzer.log`, `clangd.log`; the language server's name, else its command's file name), each line with time, pid and workspace root so several jed windows can share a file; rotated by size: past 4 MB the file becomes `<tool>.log.1` (older ones shifted, up to `.3`, the oldest removed), under a `File::lock` on `<tool>.log.lock` as `recent.toml` does; "jed" isn't written again — it is already the daily `jed.<date>.log`. A protocol trace goes to the file too while it's on. Write errors are reported once and logging carries on in memory

### Themes
- No colours hard-coded in widgets: everything looks up a named key (`editor.background`, `keyword`, `editorGutter.addedBackground`, …) in the theme; the built-in Dark+ is just the first theme, defined through the same keys
- The [Themes](tasks/themes.md) task:
  - A built-in Light+ (`Theme::light_plus`: every key `dark_plus` has — a test checks both define the same set — with Light+'s colours and its 256-colour fallback)
  - A `theme` setting (`dark` / `light` / a theme file's name, default `dark`), applied live on a `.workspace` reload
  - "Preferences: Color Theme": a picker of the built-in and file themes with live preview (moving the selection redraws with it, Esc restores the old one); Enter sets `theme` in the user's `settings.toml` (keeping its comments; created from the template if missing)
  - Theme files in `~/.config/jed/themes/`: _format decided in the milestone's theme-files task_ — leaning: VS Code's JSON themes (`colors` by jed's key names, `tokenColors` scopes mapped onto jed's capture names), so existing themes can be dropped in; keys a file lacks fall back to the built-in of its kind (dark / light); errors reported like `settings.toml`'s and the theme falls back
  - Task terminals' default colours and ANSI palette come from the theme too (`terminal.*`)

### Command palette and quick open
- Cmd/Ctrl+Shift+P: command palette — every named `Command`, with its current binding
- Cmd/Ctrl+P: quick open file (fuzzy); accepts `file:line[:col]` like the command line
- Ctrl+G: go to line, in the same input widget
- Quick open skips what the explorer skips: `.gitignore`, `.workspace` excludes, `.jed/`

### Workspace search
- Cmd/Ctrl+Shift+F: Search view in the side panel (the activity bar's Search icon)
- Modes, toggled by buttons in the input or by key (see [Keybindings](#keybindings-vs-code-defaults)):
  - Plain text (default): the query matches literally
  - Case sensitive: off by default
  - Regex: Rust `regex` syntax; an invalid pattern shows the error under the input and nothing runs
  - Toggles combine (e.g. case-sensitive regex)
- Same matcher (`search` module) as find in file, so each option means the same thing in both
- Scope: workspace root; skips `.gitignore`d files unless the "Include ignored files" checkbox (unchecked by default) is on, `.workspace` excludes, `.jed/` and binary files
- Open buffers with unsaved changes are searched from the buffer, not the disk
- Files to include / exclude (VS Code's "Toggle Search Details": the `…` button or Cmd/Ctrl+Shift+J shows two inputs under the query; hidden, they still apply and `…` stays lit):
  - Comma-separated globs (`src/**`, `*.rs`, `{a,b}`), relative to the root; a pattern without `/` matches at any depth (`*.rs`, `src` = every folder named `src`), one with a `/` (or a leading `./`) from the root; a folder or path means everything under it (`src` = `src/**`)
  - `!` takes a pattern's matches back out of its own field (`src, !src/gen`); exclude beats include
  - On top of `.gitignore` and `.workspace` excludes; dirty buffers filtered the same way (one matcher, `path_filter`); an invalid glob shows its error like an invalid regex and nothing runs
  - Edits re-search after the debounce, like the query's; Tab / Shift+Tab go query → include → exclude → results
  - Search view state, like the query (not in sessions)
- Off the UI thread (`ignore` walker + `grep-searcher` in `spawn_blocking`)
  - Results stream in as files finish
  - Typing restarts the search (short debounce) and cancels the running one
- Results:
  - Grouped by file with a match count; each line shows its match highlighted
  - Click or Enter opens the file in the focused group with the match selected
  - F4 / Shift+F4: next / previous result
  - Capped at 20,000 matches, with a "results truncated" note (as VS Code)
- Matches stay within one line in v1
- Replace across files, the whole-word toggle and collapsing / dismissing results (the [Search and replace](tasks/replace.md) task):
  - Whole word (`ab|`, Cmd+Alt+W / Alt+W as in the find widget): the `search::Matcher`'s whole-word rule, already shared with find
  - Results: a file row's chevron (click, or Left / Right on it) collapses / expands it; "Dismiss" on a row (a `×` drawn on hover, Delete in the list) drops that match or file from the results (and from what Replace All touches); "Collapse All" / "Expand All" (palette); a re-search brings everything back
  - Replace: a second input under the query (VS Code's `>` toggle beside it, Cmd+Shift+H opens the view with it shown), the same `Replacement` templates as the find widget (`$1`, `\n`); while it's non-empty each result line shows the match struck through (`diffEditor.removedTextBackground`) followed by its replacement (`…insertedTextBackground`)
  - Replace one match / one file / all: buttons on hover of a line / file row and beside the input, plus keys in the list (Cmd+Shift+1 = this match or file, Cmd+Alt+Enter = all, VS Code's); Replace All with more than one file asks first ("Replace 41 occurrences across 6 files?")
  - Where the edit goes: an open buffer through `Buffer::edit` (one `EditKind::Other` step per buffer, left dirty, every view's selections followed); a file not open is rewritten off the UI thread — re-read, re-searched with the same matcher (so the replaced spans are what's there now, not the stale result), written atomically as a save is, recorded in file history (the before-text first, so it can be got back), skipped with a note when it's become binary / not UTF-8; one message with the totals and any files skipped. Results re-search afterwards
  - Click on a result while the replace input is non-empty opens a preview diff tab of that file (`diff_view::Text::Replaced` — the file with every shown match replaced — against its current text; no staging), as VS Code; otherwise it opens the file as now
  - Preserve case (`AB` toggle) deferred

### Native GUI (gpui)
- `jed-gui` draws jed natively with gpui on Linux (Wayland and X11) and macOS. The terminal `jed` stays, and both share `App`.
- Native layout and mouse handling (flex, pixels, gpui handlers). The editor, terminals and hex keep a monospace cell grid sized from the font.
- What it rests on is frontend-neutral and shared with the TUI: model `fit` methods for render-time state, `MouseTarget`s in place of the cell `HitMap`, a neutral theme `Style`, and the event loop's steps as methods.
- Keys stay crossterm `KeyEvent`s through jed's own keymap. IME comes through gpui's input handler.
- Built by the [Native GUI](tasks/gui.md) task (`gui-a` … `gui-k`).

## Keybindings (VS Code defaults)
| Action | macOS | Linux |
|---|---|---|
| Command palette | Cmd+Shift+P | Ctrl+Shift+P |
| Open user settings | Cmd+, | Ctrl+, |
| Quick open | Cmd+P | Ctrl+P |
| Save | Cmd+S | Ctrl+S |
| Save As / Save All | Cmd+Shift+S / Cmd+Alt+S | Ctrl+Shift+S / Ctrl+Alt+S |
| Close tab | Cmd+W | Ctrl+W |
| Toggle sidebar | Cmd+B | Ctrl+B |
| Focus explorer | Cmd+Shift+E | Ctrl+Shift+E |
| Source control | Ctrl+Shift+G | Ctrl+Shift+G |
| Search in workspace | Cmd+Shift+F | Ctrl+Shift+F |
| Split editor right / down | Cmd+\ / Cmd+Alt+\ | Ctrl+\ / Ctrl+Alt+\ |
| Focus group 1–8 | Cmd+1–8 | Ctrl+1–8 |
| Go to tab 1–8 in the group / the last tab | Ctrl+1–8 / Ctrl+9 | Alt+1–8 / Alt+9 |
| Move editor into next / previous group | Ctrl+Cmd+Right / Left | Ctrl+Alt+Right / Left |
| Move editor left / right (in its group) | Cmd+Shift+PageUp / PageDown | Ctrl+Shift+PageUp / PageDown |
| Find / replace | Cmd+F / Cmd+Alt+F | Ctrl+F / Ctrl+H |
| Toggle case / whole word / regex (find, search) | Cmd+Alt+C / W / R | Alt+C / W / R |
| Toggle hex / ASCII find (hex view) | Cmd+Alt+X | Alt+X |
| Image zoom in / out / to fit / actual size (image tab; Cmd+1 / Ctrl+1 there shadows Focus group 1) | Cmd+= / Cmd+- / Cmd+0 / Cmd+1 | Ctrl+= / Ctrl+- / Ctrl+0 / Ctrl+1 |
| Next / previous search result | F4 / Shift+F4 | F4 / Shift+F4 |
| Toggle search details (files to include / exclude) | Cmd+Shift+J | Ctrl+Shift+J |
| Go to line | Ctrl+G | Ctrl+G |
| Open recent workspace | Ctrl+R | Ctrl+R |
| Comment line | Cmd+/ | Ctrl+/ |
| Indent / outdent line | Cmd+] / Cmd+[ (Tab / Shift+Tab over lines) | Ctrl+] / Ctrl+[ (Tab / Shift+Tab over lines) |
| Move line | Alt+Up/Down | Alt+Up/Down |
| Duplicate line | Shift+Alt+Up/Down | Shift+Alt+Up/Down |
| Undo / redo | Cmd+Z / Cmd+Shift+Z | Ctrl+Z / Ctrl+Shift+Z |
| Cut / copy / paste | Cmd+X / Cmd+C / Cmd+V | Ctrl+X / Ctrl+C / Ctrl+V |
| Add next match / all matches | Cmd+D, Cmd+Shift+L | Ctrl+D, Ctrl+Shift+L |
| Toggle panel | Cmd+J | Ctrl+J |
| Go back / go forward | Ctrl+- / Ctrl+Shift+- | Ctrl+Alt+- / Ctrl+Shift+- |
| Emacs-style keys in the editor (macOS's text keys): line start / end, left / right, up / down (in the completion list: its selection), delete left / right | Ctrl+A / E, Ctrl+B / F, Ctrl+P / N (+ Shift to select), Ctrl+H / D | — (Ctrl+D, Ctrl+H, … are VS Code's Linux commands) |

- Configurable through `keybindings.toml`
- Single key combos only — no chords
- A binding can be limited to a context (editor, find widget, palette, explorer, …) so keys like Esc do the right thing
- macOS uses Cmd wherever VS Code on macOS does (a few stay Ctrl, as in VS Code: Go to line, Source control)
- Linux uses Ctrl

### Terminals
- Kitty keyboard protocol required; without it Ctrl+Shift+X = Ctrl+X, Ctrl+H = Backspace, Ctrl+J = Enter, Ctrl+3 = Esc
- Supported: Kitty, Ghostty, WezTerm, iTerm2 (CSI u on), Alacritty
- Startup: query protocol support (`CSI ? u`); if missing, show a warning that some keys won't work
- Cmd arrives as the Super modifier; crossterm reads it
- Terminals grab many Cmd keys themselves (Cmd+C/V/X/Z/W/Q/T/N; Cmd+K clears screen; Cmd+D splits panes in iTerm2/Ghostty)
  - Ship tested config snippets per supported terminal (`docs/terminals/`) that pass through every Cmd key in the default keymap
  - Also clashes: Cmd+1/2/3 switch terminal tabs, Cmd+F opens terminal find, Cmd+J/B/P in some terminals
  - Snippets also turn on Option-as-Alt on macOS (otherwise Option types ∂, ˆ, …)
- Basic terminals (Terminal.app, etc.): see [Stretch goals](#stretch-goals)

## Architecture
- `app` — event loop, owns all state, sends commands where they need to go
- `workspace` — root detection, `.workspace` loading and live reload, session state paths
- `buffer` — rope, undo history, file I/O, text position types and conversions
- `view` — selection list, scroll; many views can share one buffer
- `selection` — selection list type, merge and transform rules; every command works on the list from day one
- `layout` — tree of splits and groups, maps mouse hits to regions
- `ui` — ratatui widgets (tree, tabs, editor, status bar, palette)
- `clipboard` — `arboard` / OSC 52 behind one interface
- `search` — the one matcher (plain / regex, case, whole word) over a rope; used by find, Cmd+D and workspace search
- `syntax` — highlighting, cached per line or range
- `lsp` — client manager, a tokio task per server, channels back into the app
- `git` — status, diff, stage/unstage files and hunks
- `config` — settings, keybindings
- `history` — file history: snapshot on save, index, retention, restore
- `theme` — maps highlight names and UI elements to colours; built-in dark theme only for now
- Every user action is a named `Command`, so keybindings and the palette go through the same path

### Shared crates and jmux
- The repository is a cargo workspace: jed in `jed/`, `crates/jtui` (TUI building blocks), `crates/jterm` (the terminal engine) and `jmux/` (a tmux-like multiplexer built from them; its design is in [jmux/PLAN.md](jmux/PLAN.md))
- A module that moves to a crate leaves a re-export behind, so jed's paths (`crate::tasks::run`, `crate::scrollbar`, …) stay
- Shared code names no application: directory names, env variable names and window titles are passed in
- Not shared: `App`, the event loop, `HitMap`, tabs and groups, the palette, sessions, settings contents, default keys
- Built by the `crates_workspace`, `jtui`, `jterm` and `jmux_*` tasks, in that order

### Text positions
- One set of position types, used by every module — no raw `usize` offsets across module boundaries
- Newtypes so mixing units is a compile error:
  - `ByteIdx` — UTF-8 byte offset; **the canonical unit** (selections, edits, undo, views, tree-sitter, search, git hunks)
    - Always on a char boundary; cursors always on a grapheme boundary
  - `LspPos` — LSP line + column in the negotiated encoding (UTF-8 = no conversion; UTF-16 fallback converts)
  - `DisplayCol` — screen column: tabs expanded, wide CJK = 2, grapheme clusters (emoji, combining marks) as one unit
- All conversions live in `buffer::pos`; nothing else converts
- Convert at the boundary: on the way in to / out of tree-sitter, LSP, git, rendering

### Async and blocking work
- tokio runtime for LSP, file watching, git, file I/O, search
- UI thread never blocks; blocking work goes to `tokio::task::spawn_blocking`:
  - `git2` calls (status, diff, stage)
  - File reads and atomic saves
  - Workspace search and directory walks (`ignore`, `grep-searcher`)
  - tree-sitter initial parse
- `git2::Repository` is `Send` but not `Sync`: open one per blocking task, or own it on a single git thread
- `notify` callbacks are synchronous: forward events into a tokio channel
- Main loop: `tokio::select!` over crossterm `EventStream` and app channels
- Render when state is dirty; coalesce bursts of events into one frame; no fixed tick

### Logging
- `tracing` everywhere; never write to stdout/stderr while the UI is up (corrupts the screen)
- Log file: `~/.local/state/jed/logs/jed.YYYY-MM-DD.log`, rotated daily, keep last 7; shared by every running jed: each line has the pid after its time, and each event is one append (`O_APPEND`, one `write_all`), so lines of concurrent instances never interleave
- Level from `--log-level` or the `JED_LOG` env var (`EnvFilter` syntax, e.g. `JED_LOG=jed::lsp=trace,jed::git=debug`); default `info`
- Targets are module paths (`jed::app`, `jed::buffer`, …) so each can be turned up alone; plus `input` and `panic`
- LSP:
  - `lsp::wire` at `trace`: every JSON-RPC message in and out, tagged with server name
  - Server stderr captured and logged under `lsp::stderr`
- Timing:
  - Span per `Command` with duration
  - Warn on slow frames (> 16 ms render) and slow blocking tasks
- Key and mouse events at `trace` under `input` (for keybinding / terminal debugging)
- Command palette: "Open Log File", "Set Log Level"

### Panic hook
- Installed at startup, before entering raw mode
- On panic:
  - Back up dirty buffers to `~/.local/state/jed/backup/` (best effort)
  - Restore the terminal: pop kitty keyboard flags, disable mouse capture and bracketed paste, leave alternate screen, disable raw mode
  - Write the panic message and backtrace to the log
  - Then print them to stderr

## Milestones
Milestones 1–13 are done and keep their numbers; each lives in a `tasks/milestone_<N>.md` file. Everything after them is a [task](#tasks).

<!-- milestones:index:start -->
1. ✅ **Skeleton** — open a file, edit, save, scroll, status bar — [tasks/milestone_1.md](tasks/milestone_1.md)
2. ✅ **Layout** — workspace root, `.workspace` loading and trust dialog, activity bar, explorer tree, tabs, mouse support — [tasks/milestone_2.md](tasks/milestone_2.md)
3. ✅ **Splits** — editor groups, resizing, focus switching — [tasks/milestone_3.md](tasks/milestone_3.md)
4. ✅ **Clipboard** — copy, cut, paste — [tasks/milestone_4.md](tasks/milestone_4.md)
5. ✅ **Palette** — command palette, quick open, keybinding config with contexts — [tasks/milestone_5.md](tasks/milestone_5.md)
6. ✅ **Multi-cursor and find** — Cmd+D, Cmd+Shift+L, add above/below, Alt+Click, box select, paste spread across cursors, find/replace in the file — [tasks/milestone_6.md](tasks/milestone_6.md)
7. ✅ **Workspace search** — plain text, case-sensitive and regex search across the workspace — [tasks/milestone_7.md](tasks/milestone_7.md)
8. ✅ **Highlighting** — grammars and the built-in dark theme — [tasks/milestone_8.md](tasks/milestone_8.md)
9. ✅ **LSP** — clangd and ty — [tasks/milestone_9.md](tasks/milestone_9.md)
10. ✅ **Git** — SCM panel, gutter markers, side-by-side diff view, stage/unstage hunks — [tasks/milestone_10.md](tasks/milestone_10.md)
11. ✅ **File history** — snapshot on save, history list, compare (diff view), restore — [tasks/milestone_11.md](tasks/milestone_11.md)
12. ✅ **Tasks** — templates, PTY runner, task tabs in the bottom panel — [tasks/milestone_12.md](tasks/milestone_12.md)
13. ✅ **Sessions and recent workspaces** — restore open tabs, splits and layout per workspace; jump between workspaces — [tasks/milestone_13.md](tasks/milestone_13.md)
<!-- milestones:index:end -->

## Tasks
Everything still to build, and the finished work after milestone 13: build whichever is wanted next with `/task <name>`. Each task lives in a `tasks/<id>.md` file — see [tasks/README.md](tasks/README.md); the list below is generated with `scripts/tasks index`. A task is either:
- **single**: one agent, one commit (most of them), or
- **with subtasks**: a feature too big for one commit. It has a short id (`tools`, `soft_wrap`, …) for its subtask ids (`tools-a`, `tools-b`, …), commit subjects (`Tools view and logs (tools-a): …`), test file (`jed/src/<id>_tests.rs`) and test names (`<id>_*`), plus "Needs", "Done when" and a `Subtasks (one agent and one commit each):` list, each subtask leaving the checks green. A single task that turns out too big is split this way (or into several single tasks).

A task that adds a Cmd binding also updates `docs/terminals/` (the `terminal_docs_list_every_cmd_binding` test fails otherwise) — see [Terminals](#terminals). A finished task keeps its file with `status: done`; its full entry (what was built, "Deferred", hand checks) stays in that file.

<!-- tasks:index:start -->
- **Block comment and bracket jumps** (`block_comment_bracket`): toggle block comments per selection, and go to / select a bracket — [tasks/block_comment_bracket.md](tasks/block_comment_bracket.md)
- **Bug reporter** (`bug_report`): write a self-contained bug report with app state — [tasks/bug_report.md](tasks/bug_report.md)
- **Change End of Line Sequence** (`change_eol`): change a buffer's line endings to LF or CRLF — [tasks/change_eol.md](tasks/change_eol.md)
- **Expand / shrink selection** (`expand_shrink_selection`): grow / shrink each selection to enclosing syntax nodes — [tasks/expand_shrink_selection.md](tasks/expand_shrink_selection.md)
- **Feature-based end-to-end test files** (`feature_test_files`): reorganize milestone test files into per-feature files — [tasks/feature_test_files.md](tasks/feature_test_files.md)
- **Finding merge requests** (`review_find_mr`): the Code Review panel finds a fork's merge request on the upstream repository, shows a branch's merged or closed merge request, and maps an SSH host alias to its forge — [tasks/review_find_mr.md](tasks/review_find_mr.md)
- **Fresh diagnostics for Claude** (`claude_diagnostics`): `get_diagnostics` says whether the servers have caught up with each file, can wait until they have and can cover a file that isn't open; a PostToolUse hook tells Claude the new errors in a file it just edited — [tasks/claude_diagnostics.md](tasks/claude_diagnostics.md)
- **Keyboard resize of splits** (`keyboard_resize_splits`): resize the active group's split by keyboard — [tasks/keyboard_resize_splits.md](tasks/keyboard_resize_splits.md)
- **Language server setup docs** (`language_server_docs`): docs for installing and configuring language servers — [tasks/language_server_docs.md](tasks/language_server_docs.md)
- **Minimap** (`minimap`): a syntax-coloured, git-aware overview of the file beside the editor, in the TUI and the GUI — [tasks/minimap.md](tasks/minimap.md)
- **Open File by path** (`open_file_path`): open a file by typing a path with completion — [tasks/open_file_path.md](tasks/open_file_path.md)
- **Performance pass** (`performance_pass`): startup time, memory, and 1 MB file performance; check slow-frame warnings — [tasks/performance_pass.md](tasks/performance_pass.md)
- **Proportional fonts in the GUI editor** (`gui_proportional_fonts`): jed-gui's editor laid out and hit-tested by shaped glyph widths, so any font works — [tasks/gui_proportional_fonts.md](tasks/gui_proportional_fonts.md)
- **PTY smoke tests** (`pty`): end-to-end tests running the real binary in a pseudo-terminal — [tasks/pty.md](tasks/pty.md)
- **SCons: a real SCons for `site_scons` in the docs** (`scons_docs`): document a real SCons install for ty's `site_scons` helpers — [tasks/scons_docs.md](tasks/scons_docs.md)
- **Self-update from GitHub releases** (`update`): check for and install a newer release from GitHub — [tasks/update.md](tasks/update.md)
- **Separate untracked files in Source Control** (`scm_untracked_section`): a `[settings] untracked_changes` option splitting the Source Control view's Changes into tracked changes and an Untracked section — [tasks/scm_untracked_section.md](tasks/scm_untracked_section.md)
- **Side panel resizing, finished** (`side_panel_resize`): make the side panel's resize sash discoverable and smooth — [tasks/side_panel_resize.md](tasks/side_panel_resize.md)
- **Snippets** (`snippets`): LSP snippet completions with tab stops, mirrors and choices — [tasks/snippets.md](tasks/snippets.md)
- **Stale cargo check diagnostics** (`stale_cargo_check`): dim cargo-check diagnostics until the next save — [tasks/stale_cargo_check.md](tasks/stale_cargo_check.md)
- **Themes** (`themes`): a built-in Light+, a `theme` setting, a picker with live preview and theme files — [tasks/themes.md](tasks/themes.md)
- **Transform, sort and dedupe lines** (`transform_sort_dedupe`): change case, sort, and deduplicate lines — [tasks/transform_sort_dedupe.md](tasks/transform_sort_dedupe.md)
- **VHDL: tree-sitter and VHDL-LS** (`vhdl`): VHDL files get syntax colours, comment / pair / indent behaviour and a language server (`vhdl_ls` from rust_hdl), as C++ / Python / Rust do — [tasks/vhdl.md](tasks/vhdl.md)
- **Multiple git repos in one workspace** (`multi_repo` [p-10]): source control, quick diff marks, blame, history and the git tools work with several repositories under one workspace folder, as VS Code does — [tasks/multi_repo.md](tasks/multi_repo.md)
- ✅ **Back / forward navigation** (`back_forward`): `nav.back` / `nav.forward` on Ctrl+- / Ctrl+Shift+- (Ctrl+Alt+- on Linux), VS Code's Go Back / Go Forward — [tasks/back_forward.md](tasks/back_forward.md)
- ✅ **Basic file information** (`file_info`): a path tooltip on hovered tabs, and a minimal, extensible right-click context menu (copy relative / full path, open in the file manager, file history) on tabs and the editor — [tasks/file_info.md](tasks/file_info.md)
- ✅ **Cargo workspace for shared crates** (`crates_workspace`): the repository becomes a cargo workspace (jed at the root, empty `crates/jtui` and `crates/jterm`) with the checks, CI and docs covering every member — [tasks/crates_workspace.md](tasks/crates_workspace.md)
- ✅ **Cheap merge-conflict scan** (`conflict_scan`): ✅ the conflict-marker scan searches the rope's chunks with memchr instead of walking every line (1 MB: 1.03 ms → ~40 µs per edit) — [tasks/conflict_scan.md](tasks/conflict_scan.md)
- ✅ **CI** (`ci`): CI on GitHub Actions (Linux and macOS): fmt, clippy, build, test, and release tarballs — [tasks/ci.md](tasks/ci.md)
- ✅ **Claude Code integration** (`claude_ide`): `claude` in a jed shell sees the active file, recent shell commands and output, the environment and the open merge request's review threads (queuing replies and resolves as drafts for the user to submit), via a Claude Code plugin (stdio MCP server + hooks) found by `$JED_IPC` with no state files; MCP traffic logged in the Tools view — [tasks/claude_ide.md](tasks/claude_ide.md)
- ✅ **Clear terminal scrollback** (`clear_scrollback`): clear a shell / task tab's scrollback and screen, back to the last shell prompt mark when the integration is installed — [tasks/clear_scrollback.md](tasks/clear_scrollback.md)
- ✅ **Close tabs and go to the Nth tab** (`close_tabs_nth`): close all / others / saved tabs, and go to the Nth tab in a group — [tasks/close_tabs_nth.md](tasks/close_tabs_nth.md)
- ✅ **Code review** (`mr_review`): review a Gitea, GitHub or GitLab merge request in jed — changed files, inline diffs with language server navigation, comments, drafts and suggestions — [tasks/mr_review.md](tasks/mr_review.md)
- ✅ **Code review conversation** (`review_conversation`): a merge request's description and comments in full in a conversation tab, times on every comment, merge request comments posted / edited / deleted, and Submit Review's overall summary — [tasks/review_conversation.md](tasks/review_conversation.md)
- ✅ **Code review fixes** (`review_fixes`): the Code Review panel lists only the merge request's files, FILES collapses, shows who approved, opens threads out of their file's context in a thread tab, and places threads on a branch behind the merge request — [tasks/review_fixes.md](tasks/review_fixes.md)
- ✅ **Code review follow-ups** (`review_followups`): the 2026-11 code review's fixes — idle mouse moves draw no frame, long lines drawn from the left edge, a cached explorer tree, shared editor overlay walkers, ListScroll, AppEvent nested by area (15 variants) — [tasks/review_followups.md](tasks/review_followups.md)
- ✅ **Code review forge fixes** (`review_forge_fixes`): suggestions read as GitLab reads them, a Request Changes that Gitea accepts, fork merge requests matched the same way on every forge, drafts GitHub would refuse named before the submit, and the adapters' smaller differences — [tasks/review_forge_fixes.md](tasks/review_forge_fixes.md)
- ✅ **Code review links and verdicts** (`review_links`): Code Review: Open on Forge / Copy Link (only https links on the review's own host), Withdraw My Review on Gitea, GitHub and GitLab, and an `outdated on <forge>` tag on Gitea and GitHub threads jed places but the forge calls outdated — [tasks/review_links.md](tasks/review_links.md)
- ✅ **Command-driven tests** (`command_driven_tests`): jed's and jmux's tests run features through their `Command` instead of pressing platform keys; a routing suite per app (with a snapshot of each platform's default keys) checks that every key reaches its command, and a guard keeps new raw Ctrl / Cmd / Alt presses out — [tasks/command_driven_tests.md](tasks/command_driven_tests.md)
- ✅ **Commit hash in inline blame** (`blame_hash`): inline blame starts with the commit's short hash; clicking it opens the commit tab — [tasks/blame_hash.md](tasks/blame_hash.md)
- ✅ **Compare any two files or buffers** (`compare_files`): compare any two files or buffers (dirty or untitled) in a diff tab and move hunks between the sides; both sides can be edited by hand — [tasks/compare_files.md](tasks/compare_files.md)
- ✅ **Conf / config / INI files** (`conf_files`): `.conf`, `.config`, `.ini` and `.cfg` files open with syntax colours and Cmd+/ comment toggling — [tasks/conf_files.md](tasks/conf_files.md)
- ✅ **Cursor style setting** (`cursor_style`): `cursor_style` and `cursor_blinking` settings for the terminal cursor — [tasks/cursor_style.md](tasks/cursor_style.md)
- ✅ **Diagnostics and quick fixes** (`fixes`): a squiggle's diagnostics in the hover popup, and code actions / quick fixes (Cmd+., Ctrl+. on Linux), as VS Code — [tasks/fixes.md](tasks/fixes.md)
- ✅ **Discard changes in Source Control** (`discard_changes`): discard a file's or all changes in Source Control — [tasks/discard_changes.md](tasks/discard_changes.md)
- ✅ **Double-click selection in the terminal** (`term_select_word`): double-click in a shell or task tab selects the text under the pointer — a run of path characters (alphanumeric, /, :, -, _, .) — highlighted and copied by Cmd/Ctrl+C — [tasks/term_select_word.md](tasks/term_select_word.md)
- ✅ **Drag terminals back into the terminal area** (`drag_to_terminal_area`): a shell tab in an editor group can be dragged onto the terminal area (its bar, screen or edge) to dock it there, as "Move Terminal into Terminal Area" does — [tasks/drag_to_terminal_area.md](tasks/drag_to_terminal_area.md)
- ✅ **Drag-and-drop tabs** (`drag_tabs`): mouse-dragging a tab along its bar reorders it, onto another group's bar or editor moves it there, and onto an editor's edge (a quarter-wide snap band) splits that group on that side, the drop zone shaded — [tasks/drag_tabs.md](tasks/drag_tabs.md)
- ✅ **Editor group number label and more focus-group keys** (`focus_groups`): a number in each editor group's tab-bar corner, Cmd/Ctrl+1-8 focus keys, and focus next / previous editor group — [tasks/focus_groups.md](tasks/focus_groups.md)
- ✅ **Explorer path commands** (`explorer_path_commands`): copy paths, reveal in Finder, and collapse folders in the explorer — [tasks/explorer_path_commands.md](tasks/explorer_path_commands.md)
- ✅ **Fake shell for tests** (`fake_shell`): a small test-only shell (`fakesh`) with a fixed prompt and the few commands the tests type, so jed's and jmux's terminal tests stop depending on whether `/bin/sh` is bash or dash, the user is root, or readline is ready — [tasks/fake_shell.md](tasks/fake_shell.md)
- ✅ **File History section in the Explorer** (`history_view`): the active file's snapshots as an Explorer section above the commit history, with keys, Compare and Restore — [tasks/history_view.md](tasks/history_view.md)
- ✅ **First reveal in a never-drawn list** (`first_reveal`): a first selection reveal in a never-drawn list defers to the first draw — [tasks/first_reveal.md](tasks/first_reveal.md)
- ✅ **Folder filter in the Search view** (`search_folder_filter`): VS Code's files-to-include and files-to-exclude fields under the query — [tasks/search_folder_filter.md](tasks/search_folder_filter.md)
- ✅ **Formatting buttons in review comments** (`review_comment_format`): a toolbar in the review comment box (bold, italic, underline, strikethrough, code, link, quote, lists, heading) that inserts the Markdown the merge request's forge supports — [tasks/review_comment_format.md](tasks/review_comment_format.md)
- ✅ **Git change marks in the scroll bar** (`git_marks`): each editor's scroll-bar column shows a coloured mark per changed line — unstaged lines in the gutter's colours, staged ones in their darker variants — and a diff tab marks its hunks — [tasks/git_marks.md](tasks/git_marks.md)
- ✅ **Git change marks in their own column** (`git_marks_column`): changed-line marks in a column of their own beside the scroll bar, clear of the thumb — [tasks/git_marks_column.md](tasks/git_marks_column.md)
- ✅ **Git editor** (`git_editor`): jed as `core.editor` — commit messages coloured, a lean one-file editor mode, and `git commit` from a task terminal opening in the running jed — [tasks/git_editor.md](tasks/git_editor.md)
- ✅ **Git history** (`git_history`): a file's commits in the Explorer view, each commit shown as `git show --stat` in its own tab, and a file's change in a commit as a diff — [tasks/git_history.md](tasks/git_history.md)
- ✅ **Go** (`golang`): Go files get syntax colours, comment / pair / indent behaviour (tabs, as gofmt) and a language server (`gopls`); `go.mod` / `go.work` get colours too — [tasks/golang.md](tasks/golang.md)
- ✅ **gpui from crates.io** (`gpui_crates`): jed-gui builds on the standalone gpui 0.3.0 from crates.io, with gpui's async window opening — [tasks/gpui_crates.md](tasks/gpui_crates.md)
- ✅ **Hex view** (`hex`): binary files open read-only as a `hexdump -C`, rows a power of two bytes wide, with byte find in ASCII or hex — [tasks/hex.md](tasks/hex.md)
- ✅ **Hex view: large files and a data inspector** (`hex_more`): hex tabs open files of any size by reading only the pages on screen; a data inspector shows the bytes at the cursor as char / short / int / long / float values in either byte order, with word grouping, follow pointer and copy as C / Rust / Python / base64 — [tasks/hex_more.md](tasks/hex_more.md)
- ✅ **Horizontal scrolling and its scroll bar** (`hscroll`): the wheel scrolls text tabs sideways, and text and diff tabs get a horizontal scroll bar — [tasks/hscroll.md](tasks/hscroll.md)
- ✅ **I-beam pointer over text** (`text_pointer`): show the mouse pointer as an I-beam (OSC 22 `text`) over the editor text and the text inputs — [tasks/text_pointer.md](tasks/text_pointer.md)
- ✅ **Image viewer** (`image_viewer`): image files open in a read-only image tab with zoom and pan, drawn with the kitty graphics protocol (half blocks elsewhere) in the terminal and natively in jed-gui — [tasks/image_viewer.md](tasks/image_viewer.md)
- ✅ **Indent / outdent lines** (`indent_outdent`): Tab with a multi-line selection indents, Shift+Tab / Cmd+] / Cmd+[ outdent, one undo step — [tasks/indent_outdent.md](tasks/indent_outdent.md)
- ✅ **Indentation** (`indentation`): detect spaces vs tabs and the indent size per buffer, switch between them, and convert a file's indentation — [tasks/indentation.md](tasks/indentation.md)
- ✅ **Inline git blame** (`git_blame`): the cursor line's blame after its text, VS Code's inline blame — [tasks/git_blame.md](tasks/git_blame.md)
- ✅ **Integrated shell** (`shell`): a new kind of editor tab hosting the user's own interactive shell, with jed's socket exported in it and the user's regular init run — [tasks/shell.md](tasks/shell.md)
- ✅ **jed in its own directory** (`jed_dir`): jed's package (`src/`, `build.rs`, `assets/`, `examples/`, `NOTICES.md`, its `[package]`) lives in `jed/` beside `jmux/`; the root `Cargo.toml` is a virtual workspace (`default-members = ["jed"]`) — [tasks/jed_dir.md](tasks/jed_dir.md)
- ✅ **jmux in CI, releases and the install script** (`jmux_release`): CI builds `jed` and `jmux` in one cargo build and packages a tarball of each (artifact `dist-<os>-<arch>`); a `v<N>` release publishes both; `scripts/install [--only jed|jmux]` installs both; shared dependency versions live in `[workspace.dependencies]` — [tasks/jmux_release.md](tasks/jmux_release.md)
- ✅ **jmux: commands side bar** (`jmux_commands`): a side bar listing the session's running and finished commands; picking one focuses its terminal and scrolls to where it ran — [tasks/jmux_commands.md](tasks/jmux_commands.md)
- ✅ **jmux: sessions, server and client** (`jmux_server`): a `jmux` binary with named sessions — a detached server per session owning one full-screen shell, a thin client that attaches, detaches and re-attaches; `new`, `attach`, `ls`, `kill-session`, `rename-session` — [tasks/jmux_server.md](tasks/jmux_server.md)
- ✅ **jmux: settings, keybindings, docs and release** (`jmux_config`): `settings.toml` and `keybindings.toml` for jmux (Reload Settings re-reads both), the status bar's session, terminal and running counts, `jmux/README.md`, and `jmux` built and published beside `jed` — [tasks/jmux_config.md](tasks/jmux_config.md)
- ✅ **jmux: tab bars at the bottom** (`jmux_tabs_at_bottom`): `tabs_at_bottom` in jmux's `settings.toml` docks each group's tab bar on its last row; Reload Settings moves the bars at once — [tasks/jmux_tabs_at_bottom.md](tasks/jmux_tabs_at_bottom.md)
- ✅ **jmux: tabs, splits and terminal features** (`jmux_layout`): many terminals per session in jed's layout — tab bars, split groups, dividers, tab drag and drop — with selection, copy / paste, scrollback, search and links in each — [tasks/jmux_layout.md](tasks/jmux_layout.md)
- ✅ **jmux: touch gestures in a terminal** (`jmux_touch_terminal`): in the touch layout a finger swipe in a terminal scrolls its scrollback, a tap clicks, and a hold then drag selects text, as jed's touch layout does in a shell — [tasks/jmux_touch_terminal.md](tasks/jmux_touch_terminal.md)
- ✅ **jmux: touch gestures on the tab bar** (`jmux_touch_gestures`): in the touch layout a finger swipe on a tab bar scrolls its tabs, a tap acts on release, and a tab is moved only after a hold picks it up — [tasks/jmux_touch_gestures.md](tasks/jmux_touch_gestures.md)
- ✅ **jmux: touch layout** (`jmux_touch`): `jmux attach --touch` (also `jmux --touch` and `jmux new --touch`) draws taller, wider tab bars with bigger close and scroll targets for a touch screen, for as long as that client stays attached — [tasks/jmux_touch.md](tasks/jmux_touch.md)
- ✅ **jmux: touch menu in place of the tab bars** (`jmux_touch_menu`): with `--touch` the groups lose their tab bars and the status bar gains a ☰ button opening a tall, padded list of the tabs to pick from, then New Tab and further actions — [tasks/jmux_touch_menu.md](tasks/jmux_touch_menu.md)
- ✅ **jterm: shared terminal engine** (`jterm`): jed's terminal engine lives in `crates/jterm` (PTY run, vt100 screen and compressed scrollback, command records, selection, search, key and mouse encoding, shell tab model, shell integration, screen drawing), jed re-exporting it; app names, the IPC env variables and the command ring size are passed in — [tasks/jterm.md](tasks/jterm.md)
- ✅ **jtui: shared TUI building blocks** (`jtui`): jed's application-neutral TUI pieces (host terminal setup, clipboard, dirs and sockets, split tree, borders, scroll bars, text field, context menu, theme and keymap machinery) live in `crates/jtui`, jed re-exporting them — [tasks/jtui.md](tasks/jtui.md)
- ✅ **Keep the terminal selection across new output** (`term_select_keep`): highlighted text in a shell or task tab follows its text when output scrolls the screen; cleared only when the rows under it change — [tasks/term_select_keep.md](tasks/term_select_keep.md)
- ✅ **Keyboard cheat sheet overlay** (`cheat_sheet`): a popup over the editor listing the navigation keys, built from the live Keymap — [tasks/cheat_sheet.md](tasks/cheat_sheet.md)
- ✅ **Keyboard Shortcuts view** (`keys`): a full-screen, fuzzy-searchable list of every command with its key, context and source, plus record-keys mode and an Enter-to-rebind stub — [tasks/keys.md](tasks/keys.md)
- ✅ **Kitty keyboard protocol in the hosted terminal** (`kitty_keys_passthrough`): programs in jmux panes and jed's shell / task tabs can turn on the kitty keyboard protocol and get its key encoding, so jed inside jmux (or neovim, helix, fish) gets Ctrl+Shift and the other disambiguated keys — [tasks/kitty_keys_passthrough.md](tasks/kitty_keys_passthrough.md)
- ✅ **Language features** (`lang`): go to symbol in file (`@`, Cmd+Shift+O) and workspace (`#`), signature help (Cmd+Shift+Space), breadcrumbs and sticky scroll (settings, off by default) — [tasks/lang.md](tasks/lang.md)
- ✅ **Language server queries for Claude** (`claude_lsp`): MCP tools that ask jed's running language servers on Claude's behalf: definition, references, hover, a file's symbols and workspace symbols, answered without moving the user's cursor or opening a popup — [tasks/claude_lsp.md](tasks/claude_lsp.md)
- ✅ **Live diagnostics while editing** (`live_diagnostics`): pull diagnostics (`textDocument/diagnostic`) after a typing pause, on open and on refresh; pushed and pulled sets kept apart per server — [tasks/live_diagnostics.md](tasks/live_diagnostics.md)
- ✅ **Live reload of settings** (`live_reload_settings`): `settings.toml` and `keybindings.toml` reloaded live when they change (`.workspace` already was) — [tasks/live_reload_settings.md](tasks/live_reload_settings.md)
- ✅ **LSP semantic tokens** (`semantic_tokens`): C/C++ (and any server that offers them) get semantic highlighting from the language server on top of tree-sitter, and clangd's compiled-out `#if` code is dimmed — [tasks/semantic_tokens.md](tasks/semantic_tokens.md)
- ✅ **macOS app bundle** (`macos_app`): jed-gui is a Jed.app with the jed icon, installed by scripts/install and attached to releases; it opens files from Finder and the Dock and finds the login shell's tools — [tasks/macos_app.md](tasks/macos_app.md)
- ✅ **Markdown preview** (`markdown_preview`): Cmd+Alt+V (Ctrl+Alt+V on Linux) renders the active Markdown file in a read-only preview tab split off to the right and following the source, with distinct headings, highlighted code blocks and box-drawn tables — [tasks/markdown_preview.md](tasks/markdown_preview.md)
- ✅ **Merge conflicts** (`conflicts`): conflict markers coloured with Accept Current / Incoming / Both in the editor, and a Merge Changes section in Source Control — [tasks/conflicts.md](tasks/conflicts.md)
- ✅ **More line commands** (`more_line_commands`): delete, select, join, and insert lines — [tasks/more_line_commands.md](tasks/more_line_commands.md)
- ✅ **Most-recently-used commands and files** (`mru`): the command palette and quick open list the last 20 commands picked from the palette and the last 20 files opened first, most recent first, when the input is empty — [tasks/mru.md](tasks/mru.md)
- ✅ **Mouse back / forward buttons** (`mouse_back_forward`): the mouse's back / forward buttons run `nav.back` / `nav.forward` — [tasks/mouse_back_forward.md](tasks/mouse_back_forward.md)
- ✅ **Mouse in the hosted terminal** (`term_mouse`): forward xterm mouse events to a shell or task tab's program — [tasks/term_mouse.md](tasks/term_mouse.md)
- ✅ **Mouse selection in the terminal** (`term_select`): the complement of `term_mouse` — when the program inside a shell or task tab has *not* asked for the mouse, a left-drag over its screen selects text, drawn highlighted, and Cmd/Ctrl+C copies it — [tasks/term_select.md](tasks/term_select.md)
- ✅ **Mouse selection in the terminal scrollback** (`term_select_scrollback`): select scrolled-back terminal output with the mouse; a scroll keeps the selection on its text — [tasks/term_select_scrollback.md](tasks/term_select_scrollback.md)
- ✅ **Move tabs** (`move_tabs`): move the active tab into the next / previous group, or left / right within its group — [tasks/move_tabs.md](tasks/move_tabs.md)
- ✅ **Native chrome in the GUI** (`gui_native_chrome`): jed-gui's tab bars, dividers, popups, palette, dialogs and find widget laid out by the GUI from content models, not terminal cell boxes, in a VS Code look with native tab dragging — [tasks/gui_native_chrome.md](tasks/gui_native_chrome.md)
- ✅ **Native GUI (gpui)** (`gui`): a jed-gui binary drawing jed natively with Zed's gpui, sharing App with the TUI (gui-a groundwork, gui-b fitting, gui-c mouse targets, gui-d theme / event loop, gui-e window / runtime / editor, gui-f tabs / groups, gui-g1–g4 activity bar / side panel and gui-h1–h4 popups and overlays, gui-i1–i5 diff, hex and typeset Markdown tabs, review threads and the changed-on-disk banner, gui-j1–j4 shell and task terminals, the bottom panel and the terminal area, gui-k1–k4 the status bar, scroll bars and marks columns, window polish and docs; the task done) — [tasks/gui.md](tasks/gui.md)
- ✅ **Nested languages (injections)** (`injections`): a language's highlighter can run another language's over part of its text (cpp in Markdown fences), for built-in and plugin languages alike — [tasks/injections.md](tasks/injections.md)
- ✅ **Neutral pointer input** (`gui_pointer_input`): the core takes pointer events in its own vocabulary (button, click count, fractional wheel deltas), not crossterm's mouse events in cells — [tasks/gui_pointer_input.md](tasks/gui_pointer_input.md)
- ✅ **Objective-C and Swift** (`apple_langs`): Objective-C and Swift files get syntax colours, comment / pair / indent behaviour and language servers (`clangd` for Objective-C, `sourcekit-lsp` for Swift) — [tasks/apple_langs.md](tasks/apple_langs.md)
- ✅ **Open and restore earlier versions of a file** (`hist_versions`): a file's earlier version — a saved snapshot, or its blob at a commit — opens as a read-only text tab so its text can be selected, copied and searched, and the lines a selection touches restore into the file's buffer as one undo step. — [tasks/hist_versions.md](tasks/hist_versions.md)
- ✅ **Remove tui-term** (`remove_tui_term` [p-10]): draw a shell / task tab's vt100 screen straight into the buffer and drop the tui-term dependency — [tasks/remove_tui_term.md](tasks/remove_tui_term.md)
- ✅ **Render whitespace** (`render_whitespace`): VS Code's `editor.renderWhitespace` setting, plus a View: Toggle Render Whitespace command — [tasks/render_whitespace.md](tasks/render_whitespace.md)
- ✅ **Reopen closed tab** (`reopen_closed_tab`): reopen the last closed tab (Cmd+Shift+T) — [tasks/reopen_closed_tab.md](tasks/reopen_closed_tab.md)
- ✅ **Replies in the pending review** (`review_pending_replies`): the comment box adds a reply to the pending review by default, Comment Now in the box posts a reply or line comment at once, and Claude's drafts join the pending review (never published by Claude) — [tasks/review_pending_replies.md](tasks/review_pending_replies.md)
- ✅ **Revert hunks in the diff view** (`revert_hunks`): a Revert button on each hunk of an unstaged diff, restoring the working tree — [tasks/revert_hunks.md](tasks/revert_hunks.md)
- ✅ **Review drafts on the forge** (`review_forge_drafts`): a saved review comment goes into the user's pending review on the forge (visible there as a draft) instead of only jed's local store; Submit Review submits that pending review, and drafts made on the website show in PENDING — [tasks/review_forge_drafts.md](tasks/review_forge_drafts.md)
- ✅ **Rust language server** (`rust_lsp`): `rust-analyzer` as a built-in server for Rust — [tasks/rust_lsp.md](tasks/rust_lsp.md)
- ✅ **SCons settings in `.workspace`** (`scons_settings`): a `[scons]` table for `sconstruct`, `scons_path` and `enabled` — [tasks/scons_settings.md](tasks/scons_settings.md)
- ✅ **Scroll bars in the editors** (`editor_scrollbars`): a vertical scroll bar per editor group, click and drag to scroll — [tasks/editor_scrollbars.md](tasks/editor_scrollbars.md)
- ✅ **Scroll bars in the side bar's lists** (`sidebar_scrollbars`): the one-column scroll bar on the explorer, Search results and Source Control lists — [tasks/sidebar_scrollbars.md](tasks/sidebar_scrollbars.md)
- ✅ **Search and replace** (`replace`): replace across files from the Search view, plus its whole-word toggle and collapsing / dismissing results — [tasks/replace.md](tasks/replace.md)
- ✅ **Search history** (`search_history`): Up / Down in the Search view's query step through its last 50 searches (kept in the session); the find widget gets the same, in memory only — [tasks/search_history.md](tasks/search_history.md)
- ✅ **Selection and editing in diff tabs** (`diff_edit`): select text on either side of a diff tab and edit the file's working-tree text in place — [tasks/diff_edit.md](tasks/diff_edit.md)
- ✅ **Selection highlight** (`selection_highlight`): every other occurrence of the selected text is highlighted in the editor, and the status bar counts them (unless the find widget is open) — [tasks/selection_highlight.md](tasks/selection_highlight.md)
- ✅ **Settings files** (`settings`): "Preferences: Open User / Workspace Settings" (Cmd+, / Cmd+Alt+,) open `settings.toml` and `.workspace`; `invalid` highlighting and local completion from a schema, also for `keybindings.toml` — [tasks/settings.md](tasks/settings.md)
- ✅ **Shell integration and OSC titles** (`shell_integration`): the shell tab's title follows the shell through OSC codes and an opt-in shell integration, replacing the `/proc` foreground watcher — [tasks/shell_integration.md](tasks/shell_integration.md)
- ✅ **Shell tab shows the foreground process** (`shell_title`): the tab name follows what runs in the shell, as tmux's `automatic-rename` — [tasks/shell_title.md](tasks/shell_title.md)
- ✅ **Show ignored files** (`search_ignored_files`): gitignored files always visible in the explorer (dimmer), and an "Ig" toggle in workspace search to include them — [tasks/search_ignored_files.md](tasks/search_ignored_files.md)
- ✅ **Single file mode** (`single_file_mode`): a lean one-file editor (`jed -s <file>`) — [tasks/single_file_mode.md](tasks/single_file_mode.md)
- ✅ **Smooth pixel scrolling in the GUI** (`gui_smooth_scroll`): jed-gui scrolls by pixels (editors, diff, hex, terminals, lists, pixel scroll bars) and eases command-driven jumps; the TUI is unchanged — [tasks/gui_smooth_scroll.md](tasks/gui_smooth_scroll.md)
- ✅ **Soft wrap** (`soft_wrap`): wrap long lines at the editor's width, with movement, scrolling and the mouse on screen rows — [tasks/soft_wrap.md](tasks/soft_wrap.md)
- ✅ **Source Control branch history** (`scm_branch_history`): a commits pane under the Source Control view listing the current branch's history; a click opens the commit tab — [tasks/scm_branch_history.md](tasks/scm_branch_history.md)
- ✅ **Spell checker** (`spell_check`): misspelled words in comments, strings and identifiers are underlined (camelCase / snake_case split into words), with suggestions and a user dictionary for words to accept — [tasks/spell_check.md](tasks/spell_check.md)
- ✅ **Stage / unstage / revert selected lines** (`stage_selected_lines`): stage, unstage or revert just the selected lines, from a text tab or a diff tab's selection — [tasks/stage_selected_lines.md](tasks/stage_selected_lines.md)
- ✅ **Stop idle language servers** (`lsp_idle_stop`): language servers stop after jed has had no input for an hour (`[lsp] idle_stop_minutes`) and start again on the next input (or a Claude language server query), so jed instances left in the background hold little memory — [tasks/lsp_idle_stop.md](tasks/lsp_idle_stop.md)
- ✅ **Streamed git history** (`history_stream`): the Explorer's Git History and the Source Control view's commits pane show their first commits at once (a resumable walk kept alive per list, streamed in chunks) and fill in as it goes on — [tasks/history_stream.md](tasks/history_stream.md)
- ✅ **Streamed inline blame** (`blame_stream`): inline blame from our own blame walk over the file's history (resumable, streamed in pieces, cancelled when HEAD moves) instead of libgit2's blame_file, so recent lines show at once and the whole file is done in a fraction of the time — [tasks/blame_stream.md](tasks/blame_stream.md)
- ✅ **Syntax highlighting in the diff view** (`diff_syntax`): diff tabs draw both sides with the file's syntax colours — [tasks/diff_syntax.md](tasks/diff_syntax.md)
- ✅ **Syntax plugins** (`syntax_plugins`): tree-sitter grammars from `~/.config/jed/languages/<id>/`, built with the system C compiler and loaded at runtime — [tasks/syntax_plugins.md](tasks/syntax_plugins.md)
- ✅ **Task environments** (`task_environments`): named sets of variables (Debug, Release) filled into task commands as {{NAME}} — [tasks/task_environments.md](tasks/task_environments.md)
- ✅ **Terminal area** (`term_area`): interactive terminals (shell tabs) get an area in the editor's column above the status bar that behaves like an editor group, but only terminal tabs dock there — [tasks/term_area.md](tasks/term_area.md)
- ✅ **Terminal config snippets** (`terminal_config_snippets`): `docs/terminals/<terminal>.md` snippets passing every Cmd binding through, with Option-as-Alt — [tasks/terminal_config_snippets.md](tasks/terminal_config_snippets.md)
- ✅ **Terminal integration for recent workspaces (kitty first)** (`kitty_recent`): switch to a running workspace's terminal window / tab, or open a new one, through kitty's remote control protocol on a socket — [tasks/kitty_recent.md](tasks/kitty_recent.md)
- ✅ **Terminal scroll bars** (`term_scrollbar`): a shell tab and each task tab keep their last column for a vertical scroll bar, exactly like every other scrolled surface — [tasks/term_scrollbar.md](tasks/term_scrollbar.md)
- ✅ **Terminal window identity** (`terminal_identity`): the window title, kitty user vars and OSC 7 — [tasks/terminal_identity.md](tasks/terminal_identity.md)
- ✅ **Text field mouse** (`text_field_mouse`): click, drag, Shift+click, double and triple click in the find widget, Search view and palette inputs — [tasks/text_field_mouse.md](tasks/text_field_mouse.md)
- ✅ **Text field selection and keys** (`text_field_selection`): selection and keys in the find widget, Search view, palette and prompts (one `field::TextField`) — [tasks/text_field_selection.md](tasks/text_field_selection.md)
- ✅ **Tighter side bar in the GUI** (`gui_side_padding`): jed-gui's side panel loses its wasted space — a history section's divider is a 1 px line on its header (no blank row, a collapsed one is just its header), rows reach the panel's edge under an overlaid scroll bar, the tree indents 8 px, every side size is in `style.rs` — [tasks/gui_side_padding.md](tasks/gui_side_padding.md)
- ✅ **Tools view and logs** (`tools`): a side panel view of every tool jed runs, each with its log in a read-only editor tab — [tasks/tools.md](tasks/tools.md)
- ✅ **Touch layout** (`jed_touch`): `jed --touch` (or `touch_layout = true`) draws taller, wider tab bars with bigger close and scroll targets for a touch screen, using jmux's touch metrics; text and shells scroll by swipe, a hold opens the context menu, the side panel floats over the editor and hides once it opens a tab, the bottom panel hides after a jump, side-by-side editor groups merge into one, and lines wrap — [tasks/jed_touch.md](tasks/jed_touch.md)
- ✅ **TypeScript and JavaScript** (`typescript`): JavaScript, JSX, TypeScript and TSX files get syntax colours, comment / pair / indent behaviour and a language server (`typescript-language-server`) — [tasks/typescript.md](tasks/typescript.md)
- ✅ **Untitled files and Save As** (`untitled`): new untitled buffers, Save As and Save All — [tasks/untitled.md](tasks/untitled.md)
- ✅ **Warn when the shell integration is missing or stale** (`shell_integration_check`): the first shell tab of a run checks its shell's integration off-thread and warns once when it isn't installed or is out of date, pointing at "Terminal: Install Shell Integration" — [tasks/shell_integration_check.md](tasks/shell_integration_check.md)
- ✅ **Window identity from `.workspace`** (`window_identity`): `[window]` `title` and `status_bar` name the window and tint the status bar — [tasks/window_identity.md](tasks/window_identity.md)
- ✅ **Windows in the GUI** (`gui_windows`): several jed-gui windows in one process — a second launch hands off to the running one, every window in the macOS Window menu, Open Recent / New Window / Close Window focusing or opening windows — [tasks/gui_windows.md](tasks/gui_windows.md)
- ✅ **Word-based completion** (`word_completion`): offer words from open buffers when no server suggests — [tasks/word_completion.md](tasks/word_completion.md)
- ✅ **Word-wise selection on double-click drag** (`word_drag_select`): double-click and drag selects whole words, the end rounded out to the word under the pointer, in editors, shells and task tabs — [tasks/word_drag_select.md](tasks/word_drag_select.md)
<!-- tasks:index:end -->

## Stretch goals
Very low priority. Don't build these yet, but don't make design choices that would block them.

### Basic terminals
- Terminals without the kitty keyboard protocol (Terminal.app, plain xterm, …)
- Needs a separate fallback keymap: many Ctrl/Ctrl+Shift combos can't be told apart, Cmd isn't sent at all
- **Keep in mind when designing:**
  - Keymaps are data, selected at startup; no key combos hard-coded in commands

### Minimap
- Now a task: [Minimap](tasks/minimap.md), syntax-coloured and git-aware, in both frontends

## Open questions
- _Add your own_
