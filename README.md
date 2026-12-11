# jed

A terminal text editor that works like VS Code: the same layout, the same keybindings, mouse and keyboard both
fully supported. Not modal, nothing like vim. Written in Rust (ratatui, crossterm, tokio, ropey, tree-sitter).

```
┌──┬────────────┬──────────────────────┬──────────────────────┐
│A │ Side panel │ Editor group 1       │ Editor group 2       │
│c │ (explorer, │ [tab][tab][tab]      │ [tab][tab]           │
│t │  search,   │                      │                      │
│i │  git,      │                      │                      │
│v │  tools)    │                      │                      │
│i │            ├──────────────────────┴──────────────────────┤
│t │            │ Panel (problems / tasks)                    │
│y │            │                                             │
├──┴────────────┴─────────────────────────────────────────────┤
│ Status bar: branch · diagnostics · Ln/Col · lang · encoding │
└─────────────────────────────────────────────────────────────┘
```

## Features

- **Editing:** multi-cursor (Cmd+D, Cmd+Shift+L, add cursor above / below, Alt+Click, box select), auto-close and
  auto-indent, bracket matching, comment / move / duplicate lines, undo grouped as VS Code does; smooth on 1 MB files
  and tens of thousands of cursors
- **Workspace:** file explorer, fuzzy quick open (Cmd+P), command palette (Cmd+Shift+P), find / replace,
  workspace-wide search and replace with include / exclude filters, split editor groups, back / forward
- **Syntax highlighting** (tree-sitter): C, C++, Python, Rust, Markdown, YAML, JSON / JSONC, XML, TOML, shell,
  CMake, Makefile, Dockerfile
- **Language servers:** clangd, ty, rust-analyzer, sourcekit-lsp, typescript-language-server and gopls out of the box (others configurable) — diagnostics,
  completion, hover, go to definition, references, rename, formatting, code actions
- **Git** (view and stage): Source Control view, gutter markers, side-by-side diffs, stage / unstage hunks, inline
  blame, file and commit history
- **File history:** a snapshot on every save; compare with or restore an earlier version
- **Tasks:** build / test / run commands in throwaway terminal tabs (PTY, so colours and progress bars work)
- **Sessions:** open tabs, splits and layout restored per workspace; recent workspaces; crash backups of unsaved
  work; files changed on disk reload or warn
- **Tools view:** every language server and task with its log, like VS Code's Output panel
- OSC 52 clipboard over SSH
- **jmux:** a companion terminal multiplexer built from jed's terminal engine (sessions that survive detaching, tabs,
  splits, scrollback, find, a side bar of your commands); see [jmux/README.md](jmux/README.md)

Platforms: macOS first, Linux too. Windows is not supported.

## Building

```sh
cargo build --release -p jed -p jmux    # target/release/jed and target/release/jmux, one build
./target/release/jed [--touch] [<folder> | <file>[:line[:col]]]
scripts/install                         # build, strip and copy jed, jmux and jed-gui into ~/.local/bin (or $1 / $PREFIX_BIN); --no-gui, --only jed|jmux|jed-gui; on Linux also the GUI's icon (assets/jed.svg) and desktop entry; on macOS jed-gui becomes Jed.app
```

The toolchain is pinned in `rust-toolchain.toml`; rustup picks it up.

On macOS `scripts/install` bundles the GUI as `~/Applications/Jed.app` (or `$JED_APP_DIR`, replacing an older one;
ad-hoc signed) and makes `~/.local/bin/jed-gui` a symlink into it, so launching `jed-gui` from a terminal runs as the
app: the Dock shows the icon and it shares the single instance. A release's `Jed-macos-<arch>.zip` holds the same
`Jed.app`: unzip it, move it to Applications, and clear the quarantine flag, since it isn't notarized:
`xattr -dr com.apple.quarantine Jed.app`.

- `jed <folder>` opens the folder as the workspace
- `jed <file>` walks up to the nearest `.workspace` file, else uses the file's folder
- `jed` alone opens the current directory
- `jed --touch` starts the touch layout (padded three-row tab bars with bigger targets; swipe, tap and hold work on them); `touch_layout = true` in `settings.toml` does it for every run

## Terminal setup

jed needs a terminal with the **kitty keyboard protocol** (Kitty, Ghostty, WezTerm, iTerm2, Alacritty); without it
keys such as Ctrl+Shift+X and Ctrl+H can't be told apart. jed's shell and task tabs and jmux's panes pass the protocol on to programs that ask for it, so jed finds it there too. On macOS most terminals also keep Cmd keys for themselves
(Cmd+W may even close the terminal window), so set yours up first:

**→ [docs/terminals/](docs/terminals/README.md)** — a tested config snippet per terminal, and every Cmd binding jed
uses.

## Configuration

| File | What it holds | Docs |
|---|---|---|
| `~/.config/jed/settings.toml` | Editor settings (tab width, whitespace, cursor, …). "Preferences: Open User Settings" creates it with every key at its default | [jed/src/config/settings.rs](jed/src/config/settings.rs) (table at the top) |
| `~/.config/jed/keybindings.toml` | Your own key bindings (`[[binding]]` with `key`, `command`, optional `context`); command names are shown in the palette | [PLAN.md — Keybindings](PLAN.md#keybindings-vs-code-defaults) |
| `~/.config/jed/tasks.toml` | Task templates for every workspace | [docs/tasks.md](docs/tasks.md) |
| `~/.config/jed/forges.toml` | Merge-request hosts, API URLs and token variables for review | [docs/forges.md](docs/forges.md) |
| `~/.config/jed/languages/<id>/` | Syntax plugins: more languages from tree-sitter grammars, no rebuild | [docs/syntax-plugins.md](docs/syntax-plugins.md) |
| `<project>/.workspace` | Per-project settings, language servers, tasks, excludes, file associations, history limits. Meant to be committed; jed asks before trusting the commands in it | [PLAN.md — Workspace](PLAN.md#workspace) |

Language servers:

- [docs/clangd.md](docs/clangd.md) — C and C++ with clangd
- [docs/ty.md](docs/ty.md) — Python with ty (including SCons projects)
- [docs/sourcekit-lsp.md](docs/sourcekit-lsp.md) — Swift with sourcekit-lsp
- [docs/typescript-language-server.md](docs/typescript-language-server.md) — JavaScript and TypeScript with typescript-language-server
- [docs/gopls.md](docs/gopls.md) — Go, `go.mod` and `go.work` with gopls

## Keybindings

VS Code's defaults, Cmd on macOS and Ctrl on Linux. The full list is in
[PLAN.md — Keybindings](PLAN.md#keybindings-vs-code-defaults); the command palette shows each command's current key.

## Documentation map

For users:

- [docs/terminals/](docs/terminals/README.md) — terminal setup (start here)
- [jmux/README.md](jmux/README.md) — jmux: install, sessions, keys, settings, shell integration
- [docs/tasks.md](docs/tasks.md) — configuring tasks
- [docs/forges.md](docs/forges.md) — configuring forges for merge-request review
- [docs/git-editor.md](docs/git-editor.md) — jed as git's `core.editor`
- [docs/claude.md](docs/claude.md) — Claude Code in a jed terminal: the plugin, its tools and code review
- [docs/syntax-plugins.md](docs/syntax-plugins.md) — adding languages with tree-sitter grammars
- [docs/clangd.md](docs/clangd.md), [docs/ty.md](docs/ty.md), [docs/sourcekit-lsp.md](docs/sourcekit-lsp.md), [docs/typescript-language-server.md](docs/typescript-language-server.md), [docs/gopls.md](docs/gopls.md) — language servers

For contributors:

- [PLAN.md](PLAN.md) — the design and scope: features, keybindings, architecture, milestones, the task list
- [tasks/](tasks/README.md) — the task list and finished milestones and tasks, one file each
- [CLAUDE.md](CLAUDE.md) — the codebase summary: module map, data flow, invariants, how to add a command, tests,
  commit style
- [docs/dev/modules.md](docs/dev/modules.md) — every module and the data flow step by step
- [docs/dev/app.md](docs/dev/app.md), [docs/dev/ui.md](docs/dev/ui.md) — the app state and the drawing code in full
- [docs/dev/conventions.md](docs/dev/conventions.md) — rules for specific features
- [docs/dev/testing.md](docs/dev/testing.md) — test helpers per feature

jed is developed with Claude Code: the `CLAUDE.md` files and `docs/dev/` are written for it, and read
as well by people. The `/task`, `/task-review` and `/release` workflows are in `.claude/commands/`.

## Development

```sh
scripts/check            # fmt, clippy and tests, quiet output
scripts/check test foo   # one test or module
cargo test --release milestone -- --nocapture --test-threads=1   # performance budgets
```

All checks must pass before a commit. See [CLAUDE.md](CLAUDE.md#toolchain-and-checks).
