# Crates

The repository is one cargo workspace (root `Cargo.toml`): the root is a virtual workspace and jed is the `jed/` package (`jed/src/`, the
default member, so plain `cargo build --release` builds only `target/release/jed`; CI builds `-p jed -p jmux` and `scripts/install` adds `-p jed-gui` (unless `--no-gui`), in one invocation so shared dependencies compile once); the libraries are
`crates/*`; `jmux/` (a tmux-like multiplexer, design in `jmux/PLAN.md`) is a member too. Tests that need the repository root (docs, scripts) use `test_util::repo_root()` (`jed/src/test_util.rs`), not `CARGO_MANIFEST_DIR`.

| Crate | Path | Holds |
| --- | --- | --- |
| `jtui` | `crates/jtui` | TUI building blocks: host terminal setup, clipboard, per-user dirs and sockets, split tree, border junctions, scroll bars, tab-drop helpers (`split::gap_at` / `snap_side`), `TextField`, context menu, `Theme` / `Keymap` machinery, a byte-stream ratatui backend |
| `jterm` | `crates/jterm` | The terminal engine: PTY run, `vt100` screen and scrollback, command records, selection, search, key / mouse encoding, shell tab model, shell integration snippets, drawing a screen |
| `fakesh` | `crates/fakesh` | Test-only shell with fixed behaviour (prompt `$ `, bracketed paste on, a few builtins) for the terminal tests: `jterm::testing::fake_shell()`; [testing.md](testing.md#terminal-tests-the-fake-shell) |
| `jed` | `.` | The editor |
| `jed-gui` | `jed-gui` | The native GUI frontend (binary `jed-gui`; gpui over jed's `App` through the `jed::gui` facade): one window with every view the TUI has — editor, tabs and groups, the side panel's views, the bottom panel, the terminal area, popups, palette, dialogs, diff / hex / Markdown tabs, shell and task terminals and the status bar — driven by gpui keys, the input method and the pointer. Its modules, event loop, elements, layout and tests: [gui.md](gui.md); how to build it below |
| `jmux` | `jmux` | The multiplexer (binary `jmux`): `protocol` (frames and messages), `session` (socket directory); server and client follow |

`jterm` depends on `jtui`; neither depends on jed or jmux. `jed` is a library (`jed/src/lib.rs`, every module) plus a tiny `main.rs` calling `jed::run_tui`; `jed-gui` depends on the library (modules stay private until it needs them).

## Building jed-gui

`jed-gui` draws with [gpui](https://github.com/zed-industries/gpui) (Zed's GPU UI framework, Apache-2.0; nothing is taken from Zed's GPL crates), from crates.io: `gpui` and `gpui_platform` at one version (all lines in `jed-gui/Cargo.toml`; the platform crates they pull in are pinned to it with `=`). To bump it: read upstream's `RELEASE_NOTES.md` "Breaking changes", change the version on every gpui line, `cargo update -p gpui`, build, fix the API changes, check upstream's `rust-toolchain.toml` against ours. Its dependency tree turns on some features for the whole workspace (serde_json's `preserve_order`), so tests mustn't depend on key order (`cargo build -p jed` alone, as CI's release build does, has serde_json's sorted maps; the workspace build and `jed-gui` have insertion order). A cold build adds about 100 s to clippy and 100 s to the test build and roughly 13 GB to `target/`; `scripts/check --no-gui` skips it.

- **Fedora:** `sudo dnf install clang cmake pkgconf-pkg-config alsa-lib-devel fontconfig-devel freetype-devel openssl-devel vulkan-loader-devel wayland-devel libxcb-devel libX11-devel libxkbcommon-devel libxkbcommon-x11-devel` (plus a Vulkan driver, e.g. `mesa-vulkan-drivers`).
- **Ubuntu / Debian:** `sudo apt install clang cmake pkg-config libasound2-dev libfontconfig-dev libfreetype-dev libssl-dev libvulkan-dev libwayland-dev libx11-xcb-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev` (CI installs these on Linux).
- **macOS:** Xcode itself (not only the command line tools): gpui's Metal shaders are compiled at build time with `xcrun metal`, so run `sudo xcode-select -s /Applications/Xcode.app`, accept the licence, and install the Metal toolchain (`xcodebuild -downloadComponent MetalToolchain`) if `xcrun -sdk macosx -f metal` finds nothing (CI does this on macOS). No other packages. (Only the command line tools: enable gpui_platform's `runtime_shaders` feature, which compiles the shaders at run time instead; not the default.)
- **macOS app bundle:** `scripts/bundle-macos [--release-dir DIR] OUT_DIR` assembles `Jed.app` from a built, stripped `jed-gui`: `assets/macos/Info.plist` (a template; `@VERSION@` is filled with what `jed-gui --version` prints, `vN` tag as `N`; `CFBundleVersion` is that number, else `0`), `assets/jed.icns`, then an ad-hoc `codesign` (Apple Silicon needs a signature; signed last so the seal covers the plist and icon) and `codesign --verify`. `scripts/install` on macOS bundles into `~/Applications` (`$JED_APP_DIR`) and links `<bin>/jed-gui` to the bundle's binary; CI's tag `dist` job zips it (`ditto`) as `Jed-macos-<arch>.zip`. Not notarized. A test in `jed-gui/src/main.rs` keeps the template honest.
- Run it with `cargo run -p jed-gui [folder | file]` (Wayland, else X11): the same arguments and files as `jed`. `scripts/gui-vnc start` runs it on a virtual display in podman, drivable over VNC ([testing.md](testing.md#driving-the-real-window-over-vnc-jed-gui)). Its tests (`gui_tests.rs`) run `Root` in gpui's test platform over `Loaded::scratch` with a tokio runtime entered and no loop task (`Root::new(app, None, cx)`: a tokio worker waking the test scheduler panics), turns by hand.

`jtui` holds: `paths` (per-app XDG dirs, `~` display, `file:line:col`), `url`, `socket` (socket dir
for a pid), `clipboard` (arboard / OSC 52 / in-process `memory()`, `base64` / `base64_decode`, `osc52_sequence(text)`: the OSC 52 bytes for a process that sends them on, as jmux's server does), `clicks` (`ClickTracker`: single / double / triple), `touch` (`Press::new(at)` / `moved` / `held` / `released` -> `Gesture` { `Idle`, `Tap`, `Swipe { dx, dy }`, `Lifted`, `Drag`, `Drop` }: a finger's press on a bar or a view as a state machine with no clock, the app runs the `HOLD` timer; `SLOP`: jmux's touch terminals and menu, jed's bars and views), `tabs` (`TabMetrics { rows, pad, close, arrow, new_tab }`, `NORMAL` and `TOUCH`: a tab bar's height, padding and target widths (`new_tab`: the `+` at the bar's end, 0 for none), `tab_width(title)`; jmux's bars read it, jed's touch layout will), `terminal` (host terminal
setup, `Identity`, `CursorShape`), `scrollbar` (model) and `scrollbar_draw` (bars and marks, colours via the
`style::Styles` trait: `Theme` implements it), `field` (`TextField`) with `field_draw` (`draw_field`: one input row, scrolled, placeholder, selection) and `text` (its `&str` grapheme and word
steps), `context_menu` (generic over the command type; jed aliases it to `Command`), `split` (the split tree,
`Divider`, `SplitDir`, `DropSide`, `MIN_GROUP_*`; serde form is the session file's), `borders` (junction glyphs,
colours via `Styles`), `style` (the neutral `Style { fg, bg, underline: Option<Rgb>, mods: Mods }` entries are written in; the `theme.rs` files alone name colours), `theme` (`Theme::new(entries, truecolor)` stores neutral styles and converts to ratatui once (`get` / `find`, 24-bit or the nearest of 256); `style(key)` is the neutral RGB for the GUI; `dim` / `ansi` /
`terminal_cell`, `rgb`, `squiggle`; `widget_entries()`: the keys the shared widgets read,
which an app's theme starts from; jed's `Theme` wraps it and adds the editor / syntax entries), `keymap`
(`KeyCombo`, `Platform`, `Source`, `Binding<Ctx, Cmd>`, `Keymap<Ctx, Cmd>` and the keybindings file reader,
generic over the app's `KeyContext` / `KeyCommand` types; defaults and the file name are passed in).
`stream_backend` (`StreamBackend::new(cols, rows)`: a ratatui `Backend` over `CrosstermBackend<Vec<u8>>` whose `size()` / `window_size()` come from `set_size`, never the tty, `get_cursor_position` the last one set; `take_output()` drains the bytes a server sends to its client). jed passes `crate::APP` where a name is needed.
Stayed in jed (tied to its tab kinds or tool logs): `logging.rs`, `palette.rs`, `group.rs`, `ui/tabs.rs`,
`HitMap` and the hit structs, `session.rs`; also jed's `Context`, `defaults`, command names and keybindings
file template.
Anything jed's tests rely on is compiled unconditionally in a crate: `cfg(test)` doesn't cross crates.

## jterm: the terminal engine

Modules: `spec` (`Spec`, `DEFAULT_ENV`, and the `StartGate` test latch), `run`, `keys`, `mouse`,
`select`, `search`, `shell`, `shell_integration`, `draw`. Log target of the moved modules is `jterm::run` etc. (was `jed::tasks::run`). The app passes what it names:
`run::EnvNames { ipc, terminal }` (jed: `JED_IPC`, `JED_TERMINAL`) and the command ring's size in `run::StartOptions`
(jed's `tasks::START_OPTIONS`). Test hooks jed uses are compiled always, `#[doc(hidden)]`: `Spec::start_gate`,
`run::NO_SPAWN`, `Run::test_hold_state` / `test_screen_free`, `select::test_parser`. Real-shell tests of `Run` are
`run/real_tests.rs` (a small `Tasks` stand-in builds the specs); jed's `tasks/mod.rs` tests keep what concerns `Tasks`.
The `testing` feature (jed's and jmux's dev-dependencies turn it on) adds `testing`: `fake_shell()` / `FAKE_PROMPT` (the `fakesh` binary), and prompt checks for the few real-shell tests

jed has a `testing` feature too (`jed-gui`'s dev-dependency turns it on; a normal build never has it): fixtures jed-gui's tests need and jed's own `cfg(test)` can't give it, today `review_rows::demo_review` (a loaded Code Review without a forge). `scripts/check --no-gui` builds without it.
(`has_prompt`, `ends_with_prompt`, `after_prompt`, `line_is`: a row is a line alone or after a prompt) that accept root's `#` as well as `$`, since CI containers run as root.
Kitty keyboard protocol for the hosted program (`run.rs`, `keys.rs`): `TitleCallback` keeps the flag stacks (main / alternate, capped at 256) from `CSI > < = u` and queues the answers to `CSI ? u`, DA1, DSR (`CSI 5 n` status, `CSI 6 n` cursor position) and DECRQM for mode 2026 (nothing else is answered); `process_chunk` hands them to the reader, which sends them as `Input::Reply`; `feed` clears the stacks on `ESC c`. `Run::kitty_flags()` is the active screen's flags, `keys::encode(key, KeyModes { application_cursor, kitty_flags })` the encoder (0 = xterm's bytes).

Synchronized output (`CSI ? 2026 h` … `l`, `run/sync.rs`): the reader thread holds an update's output back unparsed in `Shared::hold` and feeds it in one go at its end, so a redraw never shows a half-drawn frame; the notifier task lets an update through after 1 s, the reader at 4 MiB held or the end of output.

`run` (`Run::start(id, spec, rows, cols, sink, scrollback, StartOptions)`: `Status::Starting`, the spawn (`openpty` + fork / exec, `portable-pty`; clears an inherited `EnvNames::ipc` variable before applying the spec's env, so a nested app's tasks never get the outer app's socket) in `spawn_blocking`, then per run a reader thread (PTY output → `vt100::Parser` with the `scrollback` setting's lines (`SCROLLBACK` 5000 by default), behind a mutex: `screen()` for drawing; `scrollbar_extent()` reads `scrollback_len()` for `TerminalScroll`, the run's scroll bar as a `Scrollable`; `vt100` is the jimcx fork of 0.18.1, path-patched in `Cargo.toml`, with `Screen::mark_prompt()` (the cursor row starts a prompt; the mark travels with the row into scrollback and is lost when it is cleared or trimmed) and `clear_before_prompt() -> bool` (drops everything above the last mark, false when none)), a waiter thread (`waitid(WNOWAIT)`, waits ≤ 250 ms for the reader's end of output, then reaps with the state locked: a kill never signals a reaped pid; `Exited` means the screen has all the output) and a tokio notifier task (at most one `Event::Output` per `FRAME`, 20 ms); `Event::{Started, Output, Ended}(RunId)`, `Run::pointer()` (the program's OSC 22 shape, kitty's set / `>` push / `<` pop, a stack per screen, only `jtui::terminal::POINTER_NAMES` (CSS names, some X11 aliases) passed on, cleared by `ESC c` and the end of output), `Run::alternate_scroll()` (`Some(application_cursor)` on the alternate screen without mouse reporting unless `CSI ? 1007 l`; `mouse::alternate_scroll` makes the keys), `Run::set_focused(bool)` (the host's say on whether the terminal has the focus — jed's `sync_terminal_focus` (`active_terminal` while the window is focused), jmux's (the active group's tab, attached, window focused, side bar not); on a change a program that set `CSI ? 1004 h` gets `CSI I` / `CSI O`; `ESC c` and the end of output turn the mode off), `Event::Clipboard { id, text }` (a program's OSC 52 copy, decoded, ≤ `CLIPBOARD_MAX` (1 MiB); empty / invalid ones and reads `52;c;?` dropped) and `Event::Foreground { id, name, idle, error }` (the terminal's OSC codes through a `Sink` closure: `TitleCallback` on the run's parser — a program's OSC 0 / 2 window title, sanitized, and FinalTerm's `133;A` prompt start (`mark_prompt()` on the cursor row, no event), `133;B` preexec (a command runs; the snippet's OSC 0 names it by its first word, which `program_of` turns into the program a wrapper runs — `sudo dnf update` → `dnf`, past `NAME=value` and `WRAPPERS`' options — when the `633;E` line starts with it) / `133;D;<code>` precmd (idle at the shell's base name; a non-zero `code` sets `error`); the same codes plus `633;E;<command line>` (VS Code escaping) and OSC 7 (`file://host/path`, the cwd) fill a ring of the last `StartOptions::command_ring` (jed: 50) `CommandRecord { id, command, cwd, started, started_at (wall clock), finished, exit, start_row, end_row }` (absolute rows: `scrolled_lines` + cursor row), read with `Run::commands()` and `Run::command_output(id, max_lines) -> CommandOutput { text, truncated, running }` (see conventions "Terminal command capture"); `Run::start` adds `EnvNames::terminal=<RunId>` next to a spec's `EnvNames::ipc` variable (and the spawn clears inherited ones); `status()` → `Status::{Starting, Running, Exited(Exit { code, signal, killed }), Failed(message)}` (missing cwd, spawn error); `pid()`; `resize(rows, cols)` (screen + PTY, SIGWINCH; a size change clears the mouse selection); `write(bytes)` (input, through a writer thread so a process that doesn't read never blocks; while `Starting` queued and sent first once it runs, dropped if it fails to start; false once ended); `write_mouse(bytes, motion)` (mouse reports, same thread: the writer takes everything queued at once, keeps only the newest of consecutive motion reports and drops all mouse reports if the screen's mouse mode is `None` by write time, so a backlog under load can't leak `35;12;4M` into the shell after the program exits); `scroll(lines)` / `scroll_to(top)` (the vt100 scrollback view, 0 = live; the mouse selection stays on its text) and `scroll_by_frac(rows)` / `scroll_frac()` (a pixel frontend's wheel: the same view plus a sub-row fraction, non-zero only while scrolled back, zeroed by `scroll`; its carry is `jtui::scrollbar::carry_frac`, which lists reuse); `clear()` (Terminal / Tasks: Clear, Cmd+K, parser only, never the PTY: `clear_before_prompt()` at a prompt (`TitleCallback` not between `133;B` and `133;D`) with a `133;A` mark — the last prompt, all its lines, stays at the top — else (no mark, or a command runs) `ESC[2J ESC[H` + `clear_scrollback()`; drops the selection); `append_line(text)` (the end note); `kill()` = SIGHUP (+ SIGCONT) to the process group — the child is a session leader, so its group is everything the shell started — and SIGKILL to the group after `KILL_GRACE` (1 s) if the leader still runs or processes it started still hold the PTY; `force_kill()`; a kill while starting applies once spawned; **dropping a `Run` kills it** (and leftovers of an exited one still holding the PTY)), `keys` (`encode(key, KeyModes { application_cursor, kitty_flags })`: at flags 0 a key as xterm sends it (kitty's protocol otherwise, see `keys.rs`'s `//!`) — UTF-8 chars, Ctrl+letter C0, Alt = Esc prefix, `CSI` / `SS3` cursor keys with xterm modifier parameters, `CSI n ~`, F1–F12; Cmd never; `paste(text, bracketed)`), `mouse` (`encode(event, mode, encoding)`: a mouse event as xterm sends it — nothing while the mode is `None`; SGR `CSI < b ; x ; y M` / release `m`, X10 / UTF-8 `CSI M` and three bytes (press-only in mode `Press`, release code 3), motion while a button is held (`ButtonMotion`, +32) and any motion (`+35`), the wheel as buttons 64–67, Shift / Alt / Ctrl +4 / +8 / +16; the event's 0-based cells + 1, X10 clamped to 223), `select` (`Selection { anchor, head }`: a drag's scroll-independent `Cell`s `(line, col)`, line 0 the live screen's first row and scrollback negative (`cell_at` from a viewport cell, `viewport_row` back); `path_run(screen, (row, col))` is a double-click's seed: the (start, end) cells of the run of ASCII alphanumerics and `/ : - _ .` around a cell on its row (none on any other cell); `rows()` puts it in row order for `contents_between` (the end column is excluded, so a click selects nothing), `copy_text(screen, selection)` scrolls the screen window by window (restored) and is `contents_between` over it with trailing spaces trimmed per line and soft-wrapped rows joined, in view or not, `screen_cell(screen, area, x, y)` (a pointer cell to a viewport cell), `shift_drag_cell` / `round_run_drag` (a drag's anchor following scrolled output, word-wise rounding; moved from jed's `app/mouse.rs`), and `top_row(screen, height)` — the first row an ended run's screen taller than its area is drawn from — moved here from jed's `ui/task.rs`; every `Run` carries one behind a mutex: `selection()`, `set_selection(sel)`, `clear_selection()`, `copy_selection() -> Option<String>` — the mouse (`terminal_select`), `ui::task`'s highlight and `app::terminal_copy` share it, and a resize / Clear / a click clear it; a scroll doesn't, and new output keeps it on its text: the reader (`process_chunk`) takes `select::snapshot` before each chunk and `select::follow` after (shift by `Screen::scrolled_lines`'s delta, clear when a covered live row's text changed where it scrolled to, rows the cap pushed out skipped; while `set_dragging(true)` only the anchor moves and `take_drag_lines` feeds `Drag::Terminal`'s anchor copy; the rule is `select.rs`'s `//!`))

`links` (OSC 8 hyperlinks, recorded by the run's `TitleCallback` as spans of absolute rows with their text and checked against it on lookup, `ESC c` clears them; `Run::link_at(viewport cell)`; `web(uri)` (`http(s)` only) and `local_file(uri, host)` (`file://` with no host, `localhost` or `jtui::terminal::hostname()`): jed's Cmd/Ctrl+click opens a web one in the browser and a local file in the editor before looking at the text, jmux only web ones; the module's `//!`). `search` (`Match { line, start, end }` in `select::Cell` space; `find_all(&mut Screen, query, case)`, windowed like `select::copy_text` with the view restored; `find_visible` for the rows shown, per frame; `find_in(&Run, ..)`, `reveal(&Run, Match)` and `step_pick` / `newest` (which match a step or an edit lands on) are the apps' shared glue; `TermSearch`, the bar's state over a `jtui::field::TextField`, with `label()`; literal, per screen row, case-insensitive unless asked). `shell` (`ShellTab { run, title, base, number, idle, error }`, `ShellTab::new(id, spec, rows, cols, sink, scrollback, StartOptions, number)` starts the run; `title(base, number, state)`: `zsh ○` at the prompt, `make ●` while `make` runs, `zsh (2) ○` for the next shell, glyphs `IDLE_GLYPH` / `RUNNING_GLYPH`; `base(program)`; `spec(program, root, ipc: Option<(var name, socket)>)`: argv is the program alone, no `-c` / `--norc`, so the user's init runs, cwd = root, `DEFAULT_ENV` plus the IPC variable). `shell_integration` (opt-in zsh / bash / fish snippets, templates rendered by `snippets(&Names { app, guard, prefix })` from `@@APP@@` / `@@GUARD@@` / `@@PREFIX@@`, which never occur in shell syntax and are asserted gone; jed's `NAMES`: `jed`, `JED_IPC`, `_jed`, pinned by `jed/src/testdata/shell-integration.*`. Each opens with a guard on the IPC variable, so sourcing it elsewhere does nothing; preexec sends `133;B`, `633;E;<escaped command line>` then `OSC 0 <first word>`, precmd `133;D;<exit code>` then OSC 7 `file://host/<cwd>`; `133;A` leads the whole prompt: zsh's precmd prepends it to `PS1` once, bash's `<prefix>_mark` (appended to `PROMPT_COMMAND`, after any user hook that rebuilds `PS1`) likewise inside `\[ \]`, fish wraps `fish_prompt`; bash's `<prefix>_precmd` is prepended to the user's `PROMPT_COMMAND` (string or array) and returns the real `$?`; the DEBUG trap skips both and each `;` / newline piece of `PROMPT_COMMAND`; the snippet FILE is written once, so users re-run the install command to refresh it. Blocking `write_snippets(names, state_dir)`; `init_for(home, config_home, state_dir, shell_base)` → `Init { snippet, init, source }` (`~/.zshrc`, `~/.bashrc`, `<config_home>/fish/config.fish`; `None` for `sh`, …), `source` single-quoted; blocking `append_line(init, line)` (creates the file and folder, one `O_APPEND` write, a newline first when the file has text and doesn't end in one); blocking `status(names, home, config_home, state_dir, shell_base)` reads the init file (a line exactly the `source` line) and the snippet file: `NotInstalled` / `Stale` / `UpToDate`, `None` for `sh`).

`draw` (`draw_cells(buf, area, screen, top)`, `cursor_in`, `draw_screen(f, area, run, &jtui::Theme, focused, search) -> DrawnScreen` (cells, every one through `Theme::terminal_cell`, the selection in `editor.selection`'s background, the search's matches and bar, the cursor; returns the scrollback and, when it placed the cursor, `program_cursor`: the program's DECSCUSR shape, `None` for none / `CSI 0 q`), `draw_search`, `render_shell(f, area, &ShellTab, theme, focused, search) -> Option<CursorShape>` (that shape); reads the run's status before its screen: the spawn holds the state lock while it takes the screen's. `draw::KEYS` lists the theme keys it reads besides `terminal.*`: an app's theme must define them, jed's `theme.rs` test checks Dark+ does). The app draws its own frame (jed's `ui::task::render`: info line, scroll bar) around it.

## jmux

User docs: `jmux/README.md` (install, sessions, keys, settings; keep it in step with `cli.rs`, `keymap.rs`, `settings.rs`). Releases ship `jmux` beside `jed` (`build.yml`: one `dist-<os>-<arch>` artifact with both tarballs; `scripts/install [--only jed|jmux]`; `scripts/changelog` groups tasks named `jmux: …`). Its Cmd keys must be rows of `docs/terminals/README.md` (test `jmux_every_cmd_binding_is_in_the_terminal_docs`).

`APP = "jmux"` (`main.rs`) is what it passes to jtui. Modules: `protocol` (`ClientMsg` / `ServerMsg` / `ByeReason`;
a frame is a u32 big-endian length of the rest, a kind byte (0 JSON, 1 raw `Output`), the payload; `encode_*`, the
incremental `FrameReader`, async `read_msg` / `write_all_msg` and blocking `read_msg_blocking`; crossterm's `Event`
travels through its `serde` feature, which jmux enables), `session` (names `[A-Za-z0-9_.-]{1,64}`, `<dir>/<name>.sock`,
`list` / `remove_stale` / `next_free_name` / `most_recent`, blocking: they connect to the sockets; every function takes the
directory, tests pass a temp dir) and the server:

- `server`: `spawn_server(exe, socket_dir, name, cwd)` (blocking; what `jmux new` calls) re-executes the binary as the hidden
  `jmux server --session <name> --socket-dir <dir>` (`setsid`, stdio null, in `cwd` or the caller's) and polls until the socket accepts;
  `run(socket_dir, Config)` is that process: bind (a live socket is `AddrInUse`, a stale file replaced; a guard removes the
  socket on every exit), then one loop over an unbounded `AppEvent` channel (drain the burst, redraw once). Each connection is
  a reader task (`AppEvent::Client` / `Closed`) and a writer task fed by a channel, so the app never waits on a client; the
  session end drops the queues and awaits the writers (2 s) so `Bye` is delivered.
- `app`: `App` (shape of jed's: owns everything, `handle(AppEvent)`, `needs_redraw`, `redraw(&mut Terminal<StreamBackend>)`).
  `groups: Groups` of `ShellTab`s (`$SHELL`, `JMUX` / `JMUX_TERMINAL` set; the first started in `start` at 24x80, every shell
  resized to its group's area each frame, a hidden tab keeps its last size); `execute(Command)` runs new / close / next /
  previous / Nth tab (new = after the active tab, numbered per program `sh (2)`; a tab with a running command, `!idle`
  from the shell integration, asks first: `confirm`, drawn over the status bar, y / Enter close, n / Esc cancel, other
  keys and the mouse swallowed). A shell that exits closes its tab; the last tab closing ends the session.
  One attached client: a `Hello` replaces it (the old one gets `Bye TakenOver`), sets the stream backend's size, clears and
  redraws in full; `Detach` / the connection closing leave the server running and drawing nothing. `key` looks the key up in `keymap`
  (`Context::Terminal` / `Confirm`), unbound keys go to the active shell, as do paste and mouse (`HitMap`: tab bar clicks
  pick / close (x or middle click) / scroll, terminal events keep their offset below the bar); `Bye SessionEnded` and the
  process exits with the last tab. Splits: `SplitRight` / `SplitDown` put a new group (one new shell, focused) beside the
  active one; `FocusSide` (`group::neighbour`, over the layout's rects), next / previous / Nth group; `Hit::Divider(i)`
  (checked first) starts a drag (`App.drag`) that owns the mouse until release and calls `Groups::set_ratio`. The pointer
  shape is the server's call: `desired_pointer` (resize arrows over / while dragging a divider; over a live terminal the
  shape its program set with OSC 22 (`Run::pointer`), else the I-beam unless its program has mouse reporting on) is appended to the frame as OSC 22 in `redraw` when it changed (reset on an
  attach); the client's `restore_terminal` puts it back. The cursor shape likewise: `ui::render` records the focused shell's `render_shell` shape in `App.terminal_cursor` and `redraw` sends it (or `cursor_style`'s, blinking, once it is `None`) when it differs from `sent_cursor` (reset on an attach: the client starts with its own `cursor_style`). Tab drag (`tab_drag`, jed's `drag_tabs` rules without a terminal
  strip or `can_dock`): a press on a tab activates it and starts `Drag::Tab` (identified by its `RunId`; owns the mouse like
  a divider drag, cleared on attach); the target is a gap in a bar (`jtui::split::gap_at`, marker `tab.dropMarker`) or a
  terminal (`snap_side`: an edge band splits, the centre joins right of the active tab; `terminal.dropBackground` shades
  `shade_rect`); the release calls `Group::move_tab` / `Groups::move_between` / `move_to_split` (the shells keep running,
  an emptied group leaves the tree).
  Inside a terminal (jed's shell tab rules): each group's area below the bar is the shell's cells (`GroupHit::text`, what the run
  is resized to) plus a one-column scroll bar at its right edge (`GroupHit::scroll`, `Hit::ScrollBar`, drawn with
  `jtui::scrollbar_draw`; click / drag via `Drag::ScrollBar`, thumb in half cells as jed). A program with mouse reporting gets the events
  (`terminal_mouse`; Shift or a scrolled-back view keeps them for jmux); a reported press starts `Drag::Report`, which sends
  the moves and release to that program wherever the pointer goes (clamped into its cells; a press outside ends a stale one);
  otherwise the wheel sends 3 cursor keys to a full-screen program (`Run::alternate_scroll`) or scrolls 3 lines and a left press starts
  `Drag::Terminal` (owns the mouse until release, pointer held as the I-beam): double click selects the path-like run, triple
  the row, Shift+click extends; `jterm::select` does the rest. `Command::Copy` (Ctrl+Shift+C, Cmd+C on macOS) puts `copy_selection()`
  as OSC 52 in `App::out`, appended to the next frame's bytes (the server never writes to a tty), as is a program's own OSC 52 copy
  (`Event::Clipboard`); the scrollback commands
  (`PageUp` / `PageDown` Shift+PageUp / PageDown, `ScrollUp` / `ScrollDown` Ctrl+Shift+Up / Down, `ScrollTop` / `ScrollBottom` Ctrl+Home / End)
  and a typed key back to the live screen follow jed. Paste arrives as the client's bracketed paste (`Input::Paste`), so no paste key.
  Search (`app/search.rs`, jed's `term_search` over the shared `jterm::search`): `Command::Search(Open)` (Ctrl+Shift+F, Cmd+F) puts
  `App.search` (a `TermSearch` over the active run, seeded from a one-line selection) in front of that terminal; while it shows
  (`search_active`: its run is the active tab) `Context::Search` (parent `Terminal`, so tab / split / scroll keys still work) takes
  the keys: Enter / F3 step (Shift back, wrapping), Alt+C (Cmd+Alt+C) toggles case, Esc closes, `Command::Field(FieldCommand)`
  edits the query, any other key is typed into it and none reaches the shell; paste goes into the query. Every edit re-searches the
  whole scrollback and `reveal`s the match; `render_shell` draws the matches and the bar for the matching run only. Closing the tab
  drops it. Links: a Ctrl / Cmd + left press on a URL (`select::wrapped_line` + `jtui::url::url_at`, before the mouse reporting and
  selection) calls `Config::open_url` (`jtui::url::open`) in `spawn_blocking`, a failure logged; the tests pass a recorder, so none
  launches a browser. File paths are not links (no editor).
  Side bar (`side`, `ui_side`, `app/side.rs`): `App.side: SideBar` (`visible`, `width` asked for, `focused`, the filter `TextField`,
  `view_rows`) is server state, so detach / attach keep it. `ui::body(rows, cols, &side)` is the groups' area right of the bar and its
  1-column border (`term_size` and `cells` use it too, so new shells start at the right size); `side::clamp_width` keeps `MIN_WIDTH` 12
  and leaves the groups 20 columns. `ui_side::render` draws the filter box, the rows (glyph, command, title, duration (+ age from 44
  columns), closed rows `commands.closed`), the scroll bar and the empty text (`side::empty_text`: how to install the integration while
  `App.integration_missing`), and writes `HitMap::side` (`Hit::SideBorder` / `SideFilter` / `SideRow(i)` / `SideScrollBar` / `Side`).
  Keys: Ctrl+Shift+B toggles (Cmd+B), Ctrl+Shift+E focuses (Cmd+Shift+E); `Context::Side` (parent `Terminal`, so the terminal keys
  still work and take the keys back) has Up / Down / PageUp / PageDown / Home / End, Enter (`SideCommand::Open`), Esc (back), and the
  field keys (`Command::Field` goes to the filter while the bar is focused); other keys are typed into the filter, never a shell. Mouse:
  a row click selects and opens, the wheel and scroll bar scroll, the border drags (`Drag::SideBorder`, col-resize pointer), a press
  elsewhere takes the keys back. Opening a row (`open_row`): a closed terminal's row does nothing; else the tab is focused and
  `Run::scroll_to_command(id)` puts the command's first row at the top, or a notice says the scrollback lost it. `AppEvent::Tick` (a
  1 s tokio interval started by `App::start`) sets `needs_redraw` only while the bar shows and there are rows.
  Commands (`history`, `integration`, `app/commands.rs`): `App.history` is a
  `History` (model, no drawing): one list of every terminal's `CommandRecord`s, running first then finished newest first, capped at
  `Config::command_history` (`COMMAND_HISTORY` 500; the oldest finished rows go, a running one never), rows keyed `(RunId, record id)`,
  filter (substring, case-insensitive), selection kept by identity, scroll; `Row::glyph` / `duration_text` / `age_text` are pure
  fns of the record and `now`. `run_event` feeds it from `Run::commands()` on `Foreground` and `Ended`; `close_tab` calls `close` (rows
  stay, `closed`, a running one ends with no exit: glyph `·`). `integration` is `jterm::shell_integration` with jmux's `NAMES`
  (`JMUX` guard) and `Dirs { home, config_home, state }` (`Config::dirs`, `None` in tests that need no check; tests pass temp dirs,
  never the real ones): `check`, `notice`, `install` (blocking). The first shell started runs `check` in `spawn_blocking` and a
  missing / stale integration sets `App.notice` (drawn over the status bar's title, `statusBar.notice`, cleared by the next key);
  `Command::InstallShellIntegration` (Ctrl+Shift+I) and `jmux install-shell-integration` (`cli::install_shell_integration`, `$SHELL`)
  run `install` (no confirmation: the command is the ask). Results come back as `AppEvent::Integration`.
  `Query` / `Kill` / `Rename { name }` as a connection's first message never attach: answered (`Info` / `Done` / `Error`)
  and closed. `Kill` ends the session; `Rename` moves the socket file (the guard follows; running shells keep the old
  `$JMUX`).
- `client`: `attach(stream, &Terminal, input stream, out, signal) -> Outcome` (`Bye(reason)` / `ServerGone` / `Hangup`;
  `Outcome::message` is the one line, `exit_code`), driven by tests with a channel of events; `run_attached(socket, name)`
  is the real one: raw mode (`jtui::terminal::enter`, kitty when supported: the detach key needs it), a panic hook that
  restores first, SIGHUP / SIGTERM, `terminal::restore()` on every outcome, then the line.
- `cli`: `parse` -> `Cmd`; blocking functions of a socket dir (`ls`, `find`, `start`, `kill`, `rename`, `request`) and
  `nested(jmux_env)` (the `$JMUX` refusal); `main::run_cli(cmd, dir, jmux_env)` ties them to `client::run_attached`.
- `command` (`Command`, `Context`; `KeyCommand` names like `terminal.new`; plain Ctrl+letter passes through to the shell),
  `keymap` (`defaults(Platform)` as data: Ctrl+` / Ctrl+Shift+T new, Ctrl+Shift+W close, Ctrl+PageDown / PageUp, Alt+1..9,
  Ctrl+Shift+D detach; jed's `cmd` is Ctrl / Cmd: `cmd+\` split right, `cmd+alt+\` down, `cmd+1..8` group N,
  Ctrl+Shift+, / . previous / next group, Alt+Shift+arrows (Cmd+Alt on macOS) focus by side; `keymap::load` / `reload` put `keybindings.toml` over them, jed's file format via `Keymap::load`/`reload`), `group` (`Group` = tabs + active + bar scroll; `Groups` over
  `jtui::split::SplitTree`, an emptied group leaves the tree), `hit` (`HitMap` with the dividers / `Hit`, written by
  `ui::render`), `tab_drag`, `app/touch` (the touch layout's swipe / tap / hold in a terminal and on the menu: `Drag::Press`, `AppEvent::Hold(serial)`; a terminal's tap / hold replay the press through `terminal_pointer`), `menu` / `app/menu` / `ui_menu` (the tab menu the touch layout has in place of tab bars: `App.menu: Option<Menu>`, `menu::actions()` the list after the tabs, `Hit::{Menu, MenuItem}` + `HitMap::{menu_button, menu}`, `Context::Menu`, `menu.toggle`; `App::tab_metrics()` is 0 rows in the touch layout, so `ui::bar_and_term` gives the whole group to the terminal), `tabbar` (` title × ` tabs by `jtui::tabs::TabMetrics`, state glyph colours, `‹ ›` overflow arrows; a plain client's),
  `ui` (`render(f, &mut App)`: each group's tab bar and terminal, the dividers (`jtui::borders`), above a one-row status bar: session name / title / detach
  hint from the keymap), `theme` (the only file
  with colours: `jterm::draw::KEYS` + `statusBar*` over `widget_entries`), `logging` (`<state dir>/jmux/logs/<name>-<pid>.log`,
  `JMUX_LOG`, panics logged).
- `settings`: `settings.toml` (`shell`, `scrollback`, `scrollback_compression`, `command_history`, `side_bar_width`, `cursor_style`);
  `parse(text) -> (Settings, errors)` is lenient per key (a bad one is `settings.toml: line N: ...` and skipped; a syntax error
  means defaults). `main::run_server` loads it before the runtime (`Config.settings` / `settings_path` / `settings_errors`, the
  first notice); `Command::ReloadSettings` (Ctrl+Shift+R) reads it in `spawn_blocking` (`App::reload_settings`, the one job a
  reload's other files join) and `AppEvent::Settings` applies it (`apply_settings`: the next terminal's shell and scrollback,
  the history cap, the side bar width; the notice). `App::program()` is `shell` else `$SHELL`. The client reads `cursor_style`
  at attach only. Tests pass the file's path (`jmux/src/jmux_config_tests.rs`, `jmux_config_a_*`).
  `keybindings.toml`: `main::run_server` loads it too (`Config.keymap` / `keybindings_path`; its problems join `settings_errors`);
  the same reload job re-reads it (`Keymap::reload`: an unparsable file is an error and the old keymap stays; `AppEvent::Settings`
  carries `Option<Settings>`, `Option<JmuxKeymap>`, errors). The status bar (`ui::status_bar`) shows the session, `App::counts()`
  (terminals, running; also `info`) and the title (dropped first when narrow), and the detach key; tests `jmux_config_b_*`.
- Tests: `jmux/src/jmux_server_tests.rs` runs a real server (own thread and runtime, `/bin/sh`) in a temp dir (a subfolder:
  `prepare_dir` insists on `0700`) and drives it with a client over the socket that feeds `Output` into a `vt100::Parser`, or
  with `client::attach` (`Attached`: events in a channel, output into a parser). `jmux/tests/cli.rs` runs the binary
  (`CARGO_BIN_EXE_jmux`, env via `Command::env`): `kill -9` of the server, `ls`, kill / rename, the `$JMUX` refusal.
  `jmux/src/jmux_layout_tests.rs` drives an `App` in-process (`Harness`: `settle` runs the event loop's steps until a
  condition, a `vt100` screen fed by the connection's `Output`) with real shells.
  Every harness shares `jmux/src/test_harness.rs`, methods on `App` (`#[cfg(test)]`, sending as the attached client): `run(Command)`
  (what `App::key` does around a command, minus the key: the side bar gives the keys back for a terminal command, then `execute`),
  `press_bound(Command)` (the key `lookup` resolves to it in the current context; panics naming command and context),
  `press(code, mods)`, `type_text`, `send_mouse`, `send_input`. **New tests run the command (`app.run(Command::..)`)**; they press a
  Ctrl / Cmd / Alt key only when the test is about key handling, and then with `press_bound`, never a raw platform key.
  Key routing is tested once, in `jmux/src/command_driven_tests.rs` (keymap level on both platforms, one app per context with the
  record switch `App::test_dispatch_log` on and every applicable binding pressed, the dispatch's special cases; the snapshot
  `command_driven_keys.txt` is rewritten with `JMUX_BLESS_KEYS=1 scripts/check test default_keys`). jed's guard test
  (`jed/src/command_driven_tests.rs`) covers `jmux/src` too: a `.press(` (or `KeyEvent::new(`) with Ctrl / Cmd / Alt in any other
  file fails unless its `ALLOWED_LINES` entry says why (the server tests' keys over the wire, the shell's plain Ctrl+letters).

## Rules

- **Shared code names no application:** directory names, env variable names and window titles are
  passed in by the app, never written in a crate.
- **Not shared** (each app has its own): `App`, the event loop, mouse dispatch, `HitMap`, tabs and
  groups, the palette, sessions, settings contents, default key bindings, theme colours.
- **Moving a jed module into a crate:** move the file to `crates/<c>/src/`, `pub mod` it in that
  crate's `lib.rs`, and leave a re-export at the old path in jed (`pub use jtui::scrollbar;` in
  `lib.rs`, or `pub use jtui::scrollbar::*;` in a stub module) so `crate::scrollbar::…` keeps working.
- **Dependencies:** versions shared by several members live in the root `[workspace.dependencies]`;
  members use `{ workspace = true }`. `edition.workspace = true`.
- **Root config covers every member:** `rustfmt.toml`, `rust-toolchain.toml`, `[patch.crates-io]`
  (crossterm and vt100 forks) and `[profile.*]`. `jed/build.rs` and `JED_VERSION` are jed's alone.

## Tests

- A crate's unit tests sit at the bottom of the module in `crates/<c>/src/`; integration tests in
  `crates/<c>/tests/` only when a module's tests can't do.
- jed's end-to-end tests stay in `jed/src/`; jmux's go in `jmux/src/<task id>_tests.rs`, named `<task id>_*`.
- `scripts/check` runs fmt, clippy and tests for the whole workspace (`--workspace`); `scripts/check test <filter>`
  finds a test in any member. CI does the same.