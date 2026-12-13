//! jed, the terminal text editor: every module and the start-up code (`run_tui`). The `jed` binary
//! (`main.rs`) only calls `run_tui`; `jed-gui` is the second frontend over the same `App`.

/// The application's name, passed to `jtui` for the directory, socket and window names it derives.
pub const APP: &str = "jed";

mod app;
#[cfg(test)]
mod apple_langs_tests;
mod assets;
mod backup;
mod blame;
#[cfg(test)]
mod blame_stream_tests;
mod brackets;
mod breadcrumbs;
mod buffer;
mod bundle;
mod canvas;
mod cheatsheet;
mod claude;
#[cfg(test)]
mod claude_ide_tests;
#[cfg(test)]
mod claude_lsp_tests;
#[cfg(test)]
mod clear_scrollback_tests;
mod clipboard;
mod code_action;
mod column;
mod command;
#[cfg(test)]
mod command_driven_tests;
mod comment;
mod comment_format;
mod commit_view;
#[cfg(test)]
mod compare_files_tests;
mod completion;
mod config;
mod conflict;
#[cfg(test)]
mod conflicts_tests;
mod context_menu;
mod diagnostics;
mod dialog_rows;
mod diff_caret;
#[cfg(test)]
mod diff_edit_tests;
mod diff_rows;
mod diff_view;
mod disk;
#[cfg(test)]
mod drag_tabs_tests;
mod edit;
mod editor_rows;
mod explorer;
mod explorer_rows;
mod field;
mod file_history_view;
mod find;
mod find_rows;
#[cfg(test)]
mod fixes_tests;
#[cfg(test)]
mod focus_groups_tests;
mod forge;
mod format;
#[cfg(test)]
mod fuzz_tests;
mod git;
mod git_editor;
#[cfg(test)]
mod git_editor_tests;
mod git_history;
#[cfg(test)]
mod git_history_tests;
#[cfg(test)]
mod git_marks_tests;
mod git_show;
#[cfg(test)]
mod golang_tests;
mod group;
mod grouped;
#[cfg(test)]
mod gui_b_tests;
#[cfg(test)]
mod gui_c_tests;
#[cfg(test)]
mod gui_d_tests;
#[cfg(test)]
mod gui_e_tests;
#[cfg(test)]
mod gui_f_tests;
#[cfg(test)]
mod gui_g_tests;
#[cfg(test)]
mod gui_h_tests;
#[cfg(test)]
mod gui_i_tests;
#[cfg(test)]
mod gui_j_tests;
#[cfg(test)]
mod gui_k_tests;
#[cfg(test)]
mod gui_native_chrome_tests;
#[cfg(test)]
mod gui_pointer_input_a_tests;
#[cfg(test)]
mod gui_pointer_input_b_tests;
#[cfg(test)]
mod gui_pointer_input_c_tests;
#[cfg(test)]
mod gui_pointer_input_d_tests;
#[cfg(test)]
mod gui_smooth_scroll_tests;
#[cfg(test)]
mod gui_windows_tests;
mod hex;
#[cfg(test)]
mod hex_more_tests;
mod hex_rows;
#[cfg(test)]
mod hex_tests;
#[cfg(test)]
mod hist_versions_tests;
mod history;
mod history_rows;
#[cfg(test)]
mod history_stream_tests;
#[cfg(test)]
mod history_view_tests;
mod hover;
#[cfg(test)]
mod hscroll_tests;
mod image_tab;
#[cfg(test)]
mod image_viewer_tests;
mod indent;
mod indentation;
#[cfg(test)]
mod indentation_tests;
#[cfg(test)]
mod injections_tests;
mod ipc;
#[cfg(test)]
mod jed_touch_tests;
mod keys;
#[cfg(test)]
mod keys_tests;
#[cfg(test)]
mod kitty_keys_passthrough_tests;
#[cfg(test)]
mod kitty_recent_tests;
#[cfg(test)]
mod lang_tests;
mod layout;
mod lines;
mod locations;
mod logging;
mod login_env;
mod logs;
mod lsp;
#[cfg(test)]
mod lsp_idle_stop_tests;
mod markdown;
mod markdown_blocks;
#[cfg(test)]
mod markdown_preview_tests;
mod markdown_tab;
#[cfg(test)]
mod milestone10_tests;
#[cfg(test)]
mod milestone11_tests;
#[cfg(test)]
mod milestone12_tests;
#[cfg(test)]
mod milestone13_tests;
#[cfg(test)]
mod milestone2_tests;
#[cfg(test)]
mod milestone3_tests;
#[cfg(test)]
mod milestone4_tests;
#[cfg(test)]
mod milestone5_tests;
#[cfg(test)]
mod milestone6_tests;
#[cfg(test)]
mod milestone7_tests;
#[cfg(test)]
mod milestone8_tests;
#[cfg(test)]
mod milestone9_tests;
#[cfg(test)]
mod milestone_tests;
mod mouse_target;
#[cfg(test)]
mod mr_review_tests;
mod mru;
mod multicursor;
mod navigation;
mod occurrences;
mod overlay_rows;
mod pairs;
mod palette;
mod panel_rows;
mod panic;
mod path_filter;
mod paths;
mod perf;
mod popup_place;
mod popup_rows;
mod problems;
mod query_history;
mod quick_diff;
mod recent;
mod rename;
#[cfg(test)]
mod replace_tests;
mod review;
mod review_anchor;
mod review_blocks;
#[cfg(test)]
mod review_comment_format_tests;
#[cfg(test)]
mod review_conversation_tests;
mod review_drafts;
#[cfg(test)]
mod review_fixes_tests;
#[cfg(test)]
mod review_followups_tests;
#[cfg(test)]
mod review_forge_drafts_tests;
#[cfg(test)]
mod review_forge_fixes_tests;
#[cfg(test)]
mod review_links_tests;
#[cfg(test)]
mod review_pending_replies_tests;
mod review_rows;
mod review_write;
mod scm;
mod scm_rows;
mod scrollbar;
mod scrollbar_rows;
mod search;
mod search_rows;
mod search_view;
mod selection;
mod semantic;
#[cfg(test)]
mod semantic_tokens_tests;
mod session;
mod shell;
mod shell_integration;
#[cfg(test)]
mod shell_tests;
mod shift;
mod side_sections;
mod signature;
#[cfg(test)]
mod soft_wrap_tests;
#[cfg(test)]
mod spell_check_tests;
mod spell_dict;
mod spell_scope;
mod spell_state;
mod spellcheck;
mod splash;
#[cfg(test)]
mod stage_selected_lines_tests;
mod status_rows;
mod suggestion;
mod symbols;
mod syntax;
#[cfg(test)]
mod syntax_plugins_tests;
mod tab_bar;
mod tasks;
#[cfg(test)]
mod term_area_tests;
#[cfg(test)]
mod term_link_tests;
mod term_rows;
#[cfg(test)]
mod term_search_tests;
#[cfg(test)]
mod term_select_tests;
mod termctl;
mod terminal;
#[cfg(test)]
mod test_util;
mod theme;
#[cfg(test)]
mod todo_tests;
mod tools_rows;
#[cfg(test)]
mod tools_tests;
mod tools_view;
#[cfg(test)]
mod typescript_tests;
mod ui;
#[cfg(test)]
mod untitled_tests;
mod url;
mod version;
mod view;
mod watcher;
mod word_completion;
mod workspace;
mod workspace_search;
mod wrap;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffer::Buffer;
use config::keymap::{self, Keymap, Platform};
use workspace::Workspace;
use workspace::trust::TrustStore;

const USAGE: &str = "usage: jed [--log-level <filter>] [--perf] [--touch] [<folder> | <file>[:<line>[:<col>]]]\n       \
                     jed [--log-level <filter>] [--perf] [--touch] -s | --single | --wait <file>[:<line>[:<col>]]   (single file mode)\n       \
                     jed --new-language <id>   (start a syntax plugin in ~/.config/jed/languages/<id>)\n       \
                     jed --check-language <id> [--sample <file>]   (build, load and check a syntax plugin)\n       \
                     jed claude mcp | hook session-start | hook prompt   (Claude Code integration)";

/// A syntax plugin authoring command (`syntax::authoring`): prints and exits.
#[derive(Debug, PartialEq)]
enum Authoring {
    New(String),
    Check { id: String, sample: Option<PathBuf> },
}

#[derive(Debug, PartialEq)]
struct Args {
    target: Option<String>,
    log_level: Option<String>,
    /// `-s` / `--single`: single file mode (`app::Mode::SingleFile`).
    single: bool,
    /// `--wait`: editor mode on any file (git's `core.editor = "jed --wait"`); IPC will make it
    /// wait for a running jed.
    wait: bool,
    /// `--new-language` / `--check-language`: run instead of the editor.
    authoring: Option<Authoring>,
    /// `--perf`: log timings around file opens and git reads (target `perf`).
    perf: bool,
    /// `--touch`: the touch layout for this run (`App::touch`), whatever `touch_layout` says.
    touch: bool,
    /// `jed claude …`: run instead of the editor.
    claude: Option<claude::Cli>,
}

fn parse_args() -> Result<Args, String> {
    parse_args_from(std::env::args().skip(1))
}

fn parse_args_from(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut target = None;
    let mut log_level = None;
    let mut single = false;
    let mut wait = false;
    let mut authoring = None;
    let mut sample = None;
    let mut perf = false;
    let mut touch = false;
    let mut args = args.into_iter().peekable();
    if args.peek().map(String::as_str) == Some("claude") {
        let rest: Vec<String> = args.skip(1).collect();
        return Ok(Args {
            target: None,
            log_level: None,
            single: false,
            wait: false,
            authoring: None,
            perf: false,
            touch: false,
            claude: Some(claude::parse_cli(&rest)?),
        });
    }
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Err(USAGE.into()),
            "-V" | "--version" => return Err(format!("jed {}", env!("JED_VERSION"))),
            "--log-level" => log_level = Some(args.next().ok_or("--log-level needs a value")?),
            "-s" | "--single" => single = true,
            "--wait" => wait = true,
            "--perf" => perf = true,
            "--touch" => touch = true,
            "--new-language" => authoring = Some(Authoring::New(args.next().ok_or("--new-language needs an id")?)),
            "--check-language" => {
                let id = args.next().ok_or("--check-language needs an id")?;
                authoring = Some(Authoring::Check { id, sample: None });
            }
            "--sample" => sample = Some(PathBuf::from(args.next().ok_or("--sample needs a file")?)),
            a if a.starts_with('-') => return Err(format!("unknown option {a}\n{USAGE}")),
            a if target.is_none() => target = Some(a.to_string()),
            _ => return Err(format!("only one file or folder can be opened\n{USAGE}")),
        }
    }
    if let Some(Authoring::Check { sample: slot, .. }) = &mut authoring {
        *slot = sample.take();
    }
    if sample.is_some() {
        return Err(format!("--sample only goes with --check-language\n{USAGE}"));
    }
    if authoring.is_some() && (target.is_some() || single || wait) {
        return Err(format!(
            "--new-language and --check-language take no file or folder\n{USAGE}"
        ));
    }
    if (single || wait) && target.is_none() {
        return Err(format!("single file mode needs a file\n{USAGE}"));
    }
    Ok(Args {
        target,
        log_level,
        single,
        wait,
        authoring,
        perf,
        touch,
        claude: None,
    })
}

/// `file:12:5` → (`file`, Some((12, 5))), unless a file with the full name exists.
fn split_position(arg: &str) -> (PathBuf, Option<(usize, usize)>) {
    if Path::new(arg).exists() {
        return (arg.into(), None);
    }
    match paths::strip_position(arg) {
        Some((path, at)) => (path.into(), Some(at)),
        None => (arg.into(), None),
    }
}

/// A file to open and an optional 1-based line and column.
type FileArg = (PathBuf, Option<(usize, usize)>);

/// Workspace root, plus the file to open (if a file was given).
fn resolve_target(target: Option<&str>) -> Result<(PathBuf, Option<FileArg>), String> {
    let Some(target) = target else {
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        return Ok((workspace::normalize(&cwd), None));
    };
    let (path, goto) = split_position(target);
    let path = workspace::normalize(&path);
    if path.is_dir() {
        return Ok((path, None));
    }
    Ok((workspace::root_for_file(&path), Some((path, goto))))
}

/// Single file mode's root and file: the file must not be a folder; a missing one (its folder
/// existing) opens empty and is created on save.
fn resolve_single(target: &str) -> Result<(PathBuf, FileArg), String> {
    let (path, goto) = split_position(target);
    let path = if path.exists() {
        workspace::normalize(&path)
    } else {
        let dir = path
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let Some(name) = path.file_name() else {
            return Err(format!("{}: not a file", path.display()));
        };
        if !dir.is_dir() {
            return Err(format!("{}: no such folder", dir.display()));
        }
        workspace::normalize(dir).join(name)
    };
    if path.is_dir() {
        return Err(format!(
            "{}: single file mode opens a file, not a folder",
            path.display()
        ));
    }
    Ok((workspace::root_for_file(&path), (path, goto)))
}

/// Runs a plugin authoring command before the UI (or logging) exists: prints its text, then the
/// exit status says whether it worked.
fn run_authoring(command: Authoring) -> ExitCode {
    let dir = paths::config_dir().join("languages");
    match command {
        Authoring::New(id) => match syntax::authoring::new_language(&dir, &id) {
            Ok(text) => {
                print!("{text}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("jed: {e}");
                ExitCode::FAILURE
            }
        },
        Authoring::Check { id, sample } => {
            let tools = syntax::build::Toolchain::from_env();
            let (text, ok) = syntax::authoring::check_language(&dir, &id, sample.as_deref(), &tools);
            print!("{text}");
            if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
    }
}

/// How jed starts: from the arguments, before anything is loaded.
struct Start {
    mode: app::Mode,
    root: PathBuf,
    file: Option<FileArg>,
    /// Editor mode on a git message file: the status bar text (`App::editor_hint`).
    hint: Option<&'static str>,
}

/// The mode, root and file for `args`. Editor mode (`--wait`, or a git message file without
/// any flag) is single file mode with the repository's work tree as the root.
///
/// Blocking (`git2`): call before the runtime and raw mode.
fn start_of(args: &Args) -> Result<Start, String> {
    start_of_in(args, None)
}

/// `start_of`, with `default_dir` as the workspace when `args` give no target (jed-gui's Finder
/// launch, `finder_launch_dir`) instead of the current directory.
///
/// Blocking (`git2`): call before the runtime and raw mode.
fn start_of_in(args: &Args, default_dir: Option<&Path>) -> Result<Start, String> {
    let message = args
        .target
        .as_deref()
        .and_then(|t| git_editor::kind(&workspace::normalize(&split_position(t).0)));
    let single = args.single || args.wait || message.is_some();
    let mode = if single {
        app::Mode::SingleFile
    } else {
        app::Mode::Workspace
    };
    let (root, file) = match args.target.as_deref() {
        Some(target) if single => {
            let (root, file) = resolve_single(target)?;
            (git_editor::root(&file.0).unwrap_or(root), Some(file))
        }
        None => match default_dir {
            Some(dir) => (workspace::normalize(dir), None),
            None => resolve_target(None)?,
        },
        target => resolve_target(target)?,
    };
    Ok(Start {
        mode,
        root,
        file,
        hint: message.map(git_editor::Kind::hint),
    })
}

/// The socket in `jed_ipc` (`$JED_IPC`) and the request for `args`' file target (not a folder; a
/// missing file is sent too, single file mode makes it), if both exist.
fn ipc_request(args: &Args, jed_ipc: Option<std::ffi::OsString>) -> Option<(PathBuf, ipc::Request)> {
    let socket = PathBuf::from(jed_ipc.filter(|v| !v.is_empty())?);
    let (path, at) = split_position(args.target.as_deref()?);
    let path = workspace::normalize(&path);
    if path.is_dir() {
        return None;
    }
    let request = ipc::Request {
        open: path,
        line: at.map(|(l, _)| l),
        col: at.map(|(_, c)| c),
        wait: args.wait,
        ..Default::default()
    };
    Some((socket, request))
}

/// Everything a frontend loads before it has a screen: the command line's mode, root and file, the
/// settings, plugins, keymap and logging. Both frontends build it with `load` (the same arguments
/// and files), then make the `App` with `into_app` (jed-gui: `into_app_gui`) inside the tokio
/// runtime they enter.
pub struct Loaded {
    mode: app::Mode,
    workspace: Workspace,
    trust_store: TrustStore,
    initial: Option<app::InitialFile>,
    initial_hex: Option<(PathBuf, hex::HexDoc)>,
    /// The command line's file is an image: its tab (decoded after the start).
    initial_image: Option<PathBuf>,
    identity: terminal::Identity,
    hint: Option<&'static str>,
    touch: bool,
    user_tasks: std::collections::BTreeMap<String, workspace::config::Task>,
    user_servers: std::collections::BTreeMap<String, lsp::config::ServerConfig>,
    errors: Vec<String>,
    /// `None`: the defaults (`Loaded::scratch`).
    keymap: Option<Keymap>,
    /// A scratch start (`Loaded::scratch`): no sessions, no file watching, an in-process clipboard.
    scratch: bool,
    log: Option<logging::LevelHandle>,
    tool_logs: logs::Logs,
}

impl Loaded {
    /// The `App` for a terminal start. Starts no background work (`App::start` does, from the
    /// frontend's event loop); `kitty` says whether the terminal has the keyboard protocol.
    pub fn into_app(self, kitty: bool) -> app::App {
        self.finish(app::KeySource::terminal(kitty))
    }

    /// The `App` for jed-gui: no terminal, so no start-up warning about the kitty keyboard
    /// protocol (gpui reports every key itself).
    pub fn into_app_gui(self) -> app::App {
        self.finish(app::KeySource::Gui)
    }

    fn finish(self, keys: app::KeySource) -> app::App {
        let mut app = app::App::new_in(
            self.mode,
            self.workspace,
            self.trust_store,
            self.initial,
            self.identity,
            keys,
        );
        app.editor_hint = self.hint;
        app.touch_flag = self.touch;
        if let Some((path, doc)) = self.initial_hex {
            app.open_initial_hex(path, doc);
        }
        if let Some(path) = self.initial_image {
            app.open_initial_image(path);
        }
        app.tasks.user = self.user_tasks;
        app.lsp.builtins.user = self.user_servers;
        app.syntax_plugins = syntax::plugin::PluginId::all();
        match self.keymap {
            Some(keymap) => app.set_keymap(keymap, self.errors),
            None => app.report_errors(self.errors),
        }
        if self.scratch {
            app.state_dir = None;
            app.disable_file_watching();
            // Not the user's clipboard (nor one shared by parallel tests).
            app.clipboard = jtui::clipboard::Clipboard::memory();
        }
        app.log = self.log;
        app.logs = self.tool_logs;
        app
    }
}

impl Loaded {
    /// A start for tests and tools: an empty workspace in `dir` (its trust decisions in
    /// `dir/trust.toml`), `file` open if given, the default keymap and settings, no user files
    /// read, no sessions, no file watching, no logging set up, an in-process clipboard.
    ///
    /// Blocking: reads `file`.
    pub fn scratch(dir: &std::path::Path, file: Option<&std::path::Path>) -> Result<Loaded, String> {
        let workspace = Workspace::load(workspace::normalize(dir));
        // The file under the normalized path too, as the app opens files: macOS's temp dir
        // (`/var/…`) is a link to `/private/var/…`, and a file outside the root has no git state.
        let initial = match file.map(workspace::normalize) {
            Some(path) => Some(app::InitialFile {
                buffer: Buffer::open_with(&path, workspace.settings().indentation())
                    .map_err(|e| format!("{}: {e}", path.display()))?,
                goto: None,
            }),
            None => None,
        };
        let mode = app::Mode::Workspace;
        let identity = terminal::Identity::new(APP, &workspace.root, None, &paths::home())
            .with_title(workspace.window_title().as_deref());
        Ok(Loaded {
            mode,
            trust_store: TrustStore::load(dir.join("trust.toml")),
            workspace,
            initial,
            initial_hex: None,
            initial_image: None,
            identity,
            hint: None,
            touch: false,
            user_tasks: Default::default(),
            user_servers: Default::default(),
            errors: Vec::new(),
            keymap: None,
            scratch: true,
            log: None,
            tool_logs: logs::Logs::default(),
        })
    }
}

/// What a process loads once, whatever workspaces it opens: the settings, plugins, servers, tasks,
/// keymap and logging. `Loaded::for_path` builds each further workspace on it. Cheap to clone (a
/// window's blocking load takes a copy into `spawn_blocking`).
#[derive(Clone)]
pub struct Process {
    touch: bool,
    user_settings: config::settings::SettingsOverrides,
    user_window: workspace::config::WindowConfig,
    user_lsp_idle_stop: Option<u64>,
    user_tasks: std::collections::BTreeMap<String, workspace::config::Task>,
    user_servers: std::collections::BTreeMap<String, lsp::config::ServerConfig>,
    keymap: Keymap,
    log: Option<logging::LevelHandle>,
    tool_logs: logs::Logs,
}

/// The `window` request a second jed-gui sends for `start` (the file with its position, else the
/// folder); `None` in single file mode, which never hands off.
fn window_request(start: &Start) -> Option<ipc::Request> {
    if start.mode.is_single() {
        return None;
    }
    let (path, at) = match &start.file {
        Some((path, at)) => (path.clone(), *at),
        None => (start.root.clone(), None),
    };
    Some(ipc::Request {
        window: Some(path),
        line: at.map(|(l, _)| l),
        col: at.map(|(_, c)| c),
        ..Default::default()
    })
}

/// Hands `start` to the jed-gui listening on `socket`: `Some(exit code)` when one answered (or
/// went away mid-request), `None` to carry on as the first instance.
///
/// Blocking: call before the runtime.
fn hand_off(socket: &Path, start: &Start) -> Option<u8> {
    let request = window_request(start)?;
    let mut connection = ipc::client::Connection::connect(socket, Some(ipc::client::NO_WAIT_TIMEOUT)).ok()?;
    match connection.request(&request) {
        Ok(reply) => match reply.error {
            Some(why) => {
                eprintln!("jed: the running jed-gui refused the request: {}", why.escape_debug());
                Some(1)
            }
            None => Some(0),
        },
        // It has the request or may have: starting another would open the folder twice.
        Err(_) => Some(1),
    }
}

/// jed-gui's start before logging: the target of `args` handed to a running jed-gui over `gui.sock`
/// in `dir`. `Err(code)`: one answered (or failed mid-request), exit with `code`; `Ok`: carry on as
/// the first instance, with the target `start_of` made (so it isn't computed twice).
///
/// Blocking: call before the runtime.
fn gui_hand_off(args: &Args, dir: &Path, default_dir: Option<&Path>) -> Result<Result<Start, String>, u8> {
    let target = start_of_in(args, default_dir);
    if let Ok(start) = &target
        && ipc::prepare_dir(dir).is_ok()
        && let Some(code) = hand_off(&ipc::gui_socket_path(dir), start)
    {
        return Err(code);
    }
    Ok(target)
}

/// Whether jed-gui was started by LaunchServices (Finder, the Dock, `open`) rather than from a shell:
/// no target, no terminal on stdin or stderr, not the detached copy of a terminal launch
/// (`foreground`: it has no terminal either), and the working directory is `/` or the executable is
/// inside an app bundle. A terminal launch in `/` has a tty and still opens `/`.
fn launched_by_launch_services(
    gui: bool,
    target: Option<&str>,
    cwd: &Path,
    exe: &Path,
    tty: bool,
    foreground: bool,
) -> bool {
    let in_bundle = exe.to_string_lossy().contains(".app/Contents/MacOS/");
    gui && target.is_none() && !tty && !foreground && (cwd == Path::new("/") || in_bundle)
}

/// The workspace of a Finder launch: the most recent of `recent` (most recent first), else `home`
/// (never `/`).
fn finder_launch_dir(recent: Vec<PathBuf>, home: PathBuf) -> PathBuf {
    recent.into_iter().next().unwrap_or(home)
}

/// Set (to anything) to keep jed-gui in the foreground of the terminal it was started from; the
/// detached copy gets it so it doesn't detach again.
const GUI_FOREGROUND: &str = "JED_GUI_FOREGROUND";

/// Whether a first-instance jed-gui hands itself to a detached copy and returns the shell: only
/// when started from a terminal (`stderr_tty`), not in single file mode (`-s`, `--wait`, a git
/// message file: the caller waits for it) and without `JED_GUI_FOREGROUND`. A target that didn't
/// resolve, or a file that can't be opened (`load_workspace`'s only failure), stays too, so its
/// error is printed here and not into the detached copy's null stderr.
///
/// Blocking: opens the target file.
fn gui_detaches(target: &Result<Start, String>, stderr_tty: bool, foreground: Option<std::ffi::OsString>) -> bool {
    let Ok(start) = target else { return false };
    stderr_tty
        && foreground.is_none()
        && !start.mode.is_single()
        && start
            .file
            .as_ref()
            .is_none_or(|(path, _)| std::fs::File::open(path).is_ok())
}

/// Starts this program again with the same arguments in its own session (`setsid`: closing the
/// terminal doesn't hang it up) with null stdio and `JED_GUI_FOREGROUND` set, not waited for.
/// A new process rather than a `fork`: macOS's frameworks don't survive a fork.
///
/// Blocking: call before the runtime (`pre_exec` makes std fork, cheap this early).
fn spawn_detached() -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(std::env::args_os().skip(1))
        .env(GUI_FOREGROUND, "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: setsid is async-signal-safe and touches no memory.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command.spawn().map(drop)
}

impl Process {
    /// Parses the command line and starts the process: logging, the user's settings, plugins,
    /// tasks and keymap. Returns it with the start-up problems found (shown by the first window
    /// only; later windows report none) and the first workspace's `Start`. `Err` is the exit code
    /// of a run that finished here (see `load`).
    ///
    /// Blocking: call before the runtime.
    ///
    /// With `gui` (jed-gui), a second launch hands its folder or file to the running jed-gui over
    /// `gui.sock` first (before logging), and `Err(0)` ends it; single file mode never does.
    /// Started from a terminal, the first instance then detaches (`gui_detaches`): `Err(0)` too.
    fn start(gui: bool) -> Result<(Process, Vec<String>, Start), ExitCode> {
        let args = match parse_args() {
            Ok(a) => a,
            Err(msg) => {
                eprintln!("{msg}");
                return Err(ExitCode::from(2));
            }
        };
        if let Some(command) = args.authoring {
            return Err(run_authoring(command));
        }
        if let Some(cli) = args.claude {
            return Err(claude::run(cli));
        }
        if args.perf {
            perf::enable();
        }
        // Started from a task terminal of a running jed: open the file there instead.
        let ipc_fallback = match ipc_request(&args, std::env::var_os(ipc::ENV)) {
            Some((socket, request)) => match ipc::client::open(&socket, &request) {
                ipc::client::Outcome::Done(code) => return Err(ExitCode::from(code)),
                ipc::client::Outcome::Fallback(reason) => Some(reason),
            },
            None => None,
        };
        let mut early = None;
        let mut env_warning = None;
        let mut finder_dir = None;
        if gui {
            use std::io::IsTerminal;
            let (stdin_tty, stderr_tty) = (std::io::stdin().is_terminal(), std::io::stderr().is_terminal());
            let foreground = std::env::var_os(GUI_FOREGROUND).is_some();
            // Before anything reads the environment (git, servers, tasks): see `login_env`.
            // launchd's bare environment is a macOS matter; elsewhere a GUI launch has the session's.
            if cfg!(target_os = "macos") && login_env::should_import(gui, stdin_tty, stderr_tty, foreground) {
                env_warning = login_env::import().err();
            }
            let cwd = std::env::current_dir().unwrap_or_default();
            let exe = std::env::current_exe().unwrap_or_default();
            if launched_by_launch_services(
                gui,
                args.target.as_deref(),
                &cwd,
                &exe,
                stdin_tty || stderr_tty,
                foreground,
            ) {
                // Blocking, fine: before the runtime and any window.
                finder_dir = Some(finder_launch_dir(gui::recent_workspaces(), paths::home()));
            }
            match gui_hand_off(&args, &ipc::default_socket_dir(), finder_dir.as_deref()) {
                Ok(target) => {
                    if gui_detaches(
                        &target,
                        std::io::IsTerminal::is_terminal(&std::io::stderr()),
                        std::env::var_os(GUI_FOREGROUND),
                    ) {
                        match spawn_detached() {
                            Ok(()) => return Err(ExitCode::SUCCESS),
                            Err(e) => eprintln!("jed-gui: can't detach, staying in the foreground: {e}"),
                        }
                    }
                    early = Some(target);
                }
                Err(code) => return Err(ExitCode::from(code)),
            }
        }
        let tool_logs = logs::Logs::default();
        let log = match logging::init(args.log_level.as_deref(), tool_logs.clone()) {
            Ok(handle) => Some(handle),
            Err(e) => {
                eprintln!("jed: logging disabled: {e}");
                None
            }
        };
        if let Some(warning) = env_warning {
            tracing::warn!(%warning, "login shell environment not imported");
        }
        if let Some(dir) = &finder_dir {
            tracing::info!(dir = %dir.display(), "launched by LaunchServices: opening the recent workspace or home");
        }
        let start = match early.unwrap_or_else(|| start_of(&args)) {
            Ok(start) => start,
            Err(e) => {
                eprintln!("jed: {e}");
                return Err(ExitCode::FAILURE);
            }
        };
        if let Some(reason) = ipc_fallback {
            tracing::info!(%reason, "JED_IPC unusable, starting normally");
        }
        let single = start.mode.is_single();
        tracing::info!(version = env!("JED_VERSION"), root = %start.root.display(), single, "starting");

        let user_settings = config::settings::load(&paths::config_dir().join(config::settings::FILE_NAME));
        // Syntax plugins: only the user's own directory, never the workspace's.
        let plugin_errors = syntax::plugin::load_and_register(&paths::config_dir().join("languages"));
        // Needs the plugins: `[lsp.<id>]` may name one.
        let (user_servers, server_errors) = lsp::config::user_servers(&user_settings.lsp);
        let user_tasks = tasks::templates::load(&paths::config_dir().join(tasks::templates::FILE_NAME));
        let (keymap, keymap_errors) = Keymap::load(&paths::config_dir().join(keymap::FILE_NAME), Platform::current());
        let mut errors = user_settings.errors;
        errors.extend(server_errors);
        errors.extend(user_tasks.errors);
        errors.extend(plugin_errors);
        errors.extend(keymap_errors);
        let process = Process {
            touch: args.touch,
            user_settings: user_settings.overrides,
            user_window: user_settings.window,
            user_lsp_idle_stop: user_settings.lsp_idle_stop_minutes,
            user_tasks: user_tasks.tasks,
            user_servers,
            keymap,
            log,
            tool_logs,
        };
        Ok((process, errors, start))
    }

    /// The workspace for `start`: `Workspace::load`, the identity, the initial file or hex doc and
    /// the trust store, on this process's settings. `errors` are the start-up problems the new
    /// `App` reports.
    ///
    /// Blocking: reads the workspace's files and the initial file.
    fn load_workspace(&self, start: Start, errors: Vec<String>) -> Result<Loaded, String> {
        let Start { mode, root, file, hint } = start;
        let workspace = Workspace::load(root)
            .with_user_settings(self.user_settings.clone())
            .with_user_window(self.user_window.clone())
            .with_user_lsp_idle_stop(self.user_lsp_idle_stop);
        // A binary file opens in a hex tab.
        let mut initial_hex = None;
        let mut initial_image = None;
        let single_file = file
            .as_ref()
            .filter(|_| mode.is_single())
            .map(|(path, _)| path.as_path());
        let identity = terminal::Identity::new(APP, &workspace.root, single_file, &paths::home())
            .with_title(workspace.window_title().as_deref());
        let initial = match file {
            // An image file (by its bytes) opens in an image tab.
            Some((path, _)) if image_tab::sniff(&path).ok().flatten().is_some() => {
                initial_image = Some(path);
                None
            }
            // A big binary file opens as a paged hex tab: it is never read whole into a buffer.
            Some((path, _)) if hex::is_big_binary(&path).unwrap_or(false) => match hex::read(&path) {
                Ok(Some(doc)) => {
                    initial_hex = Some((path, doc));
                    None
                }
                Ok(None) | Err(_) => return Err(format!("{}: can't open the file", path.display())),
            },
            Some((path, goto)) => match Buffer::open_with(&path, workspace.settings().indentation()) {
                Ok(buffer) => Some(app::InitialFile { buffer, goto }),
                // Single file mode: a new file, created on save.
                Err(buffer::file::LoadError::Io(e)) if mode.is_single() && e.kind() == std::io::ErrorKind::NotFound => {
                    Some(app::InitialFile {
                        buffer: Buffer::new_file(&path),
                        goto,
                    })
                }
                Err(buffer::file::LoadError::Binary(bytes)) => {
                    initial_hex = Some((path, hex::HexDoc::new(bytes)));
                    None
                }
                Err(e) => return Err(format!("{}: {e}", path.display())),
            },
            None => None,
        };
        Ok(Loaded {
            mode,
            workspace,
            trust_store: TrustStore::load(TrustStore::default_path()),
            initial,
            initial_hex,
            initial_image,
            identity,
            hint,
            touch: self.touch,
            user_tasks: self.user_tasks.clone(),
            user_servers: self.user_servers.clone(),
            errors,
            keymap: Some(self.keymap.clone()),
            scratch: false,
            log: self.log.clone(),
            tool_logs: self.tool_logs.clone(),
        })
    }
}

impl Loaded {
    /// A workspace window's start in a running process: the folder `path` (normalized), `file`
    /// open if given (a `(path, goto)` pair as the command line makes it). No start-up problems
    /// are reported: the first window showed them.
    ///
    /// Blocking: call from `spawn_blocking`.
    pub fn for_path(process: &Process, path: PathBuf, file: Option<FileArg>) -> Result<Loaded, String> {
        let start = Start {
            mode: app::Mode::Workspace,
            root: workspace::normalize(&path),
            file,
            hint: None,
        };
        process.load_workspace(start, Vec::new())
    }
}

/// jed-gui's start: the process (for `Loaded::for_path`) and the first window's `Loaded`, from the
/// command line. `Err` as for `load`.
///
/// Blocking: call before the runtime.
pub fn start() -> Result<(Process, Loaded), ExitCode> {
    start_with(true)
}

fn start_with(gui: bool) -> Result<(Process, Loaded), ExitCode> {
    let (process, errors, start) = Process::start(gui)?;
    match process.load_workspace(start, errors) {
        Ok(loaded) => Ok((process, loaded)),
        Err(e) => {
            eprintln!("jed: {e}");
            Err(ExitCode::FAILURE)
        }
    }
}

/// Parses the command line and loads what the editor starts from. `Err` is the exit code of a run
/// that finished here instead (a usage error, `jed claude ...`, a language check, a file opened
/// in a running jed, a file that can't be read); the message is already printed.
///
/// Blocking: call before the runtime and before the terminal is taken over.
pub fn load() -> Result<Loaded, ExitCode> {
    start_with(false).map(|(_, loaded)| loaded)
}

/// What jed-gui builds on: the app, its start-up (`load`), the editor's row model, the mouse
/// targets and the types they mention. Everything else in this crate stays private; a new frontend
/// need goes here. The frontend drives `App` like `run` does: `begin`, then per turn its input
/// through `handle_event` / `workspace_mouse` (a resolved `MouseTarget` and `DragPoint`; the
/// pointer carries no cell), `Wake`s through
/// `handle_wake`, `before_frame`, drawing from `tree_view` / `tab_bar_model` / `group_content`, `after_frame`, `end_turn`; `shutdown` after `should_quit`.
pub mod gui {
    /// The Markdown preview's block model (`markdown_blocks.rs`) and its span styles.
    pub mod markdown {
        pub use crate::markdown::{Span, SpanStyle};
        pub use crate::markdown_blocks::*;
    }
    pub use crate::app::{
        ActivityItem, App, BreadcrumbsRow, Deadline, Drag, EditorGrid, EditorPopups, EventSource, Focus, GroupContent,
        GroupContentFrame, GroupHits, GroupLayout, GroupLayouts, GroupRows, HoverPop, ListPop, ListSurface, Mode,
        PanelPoint, PeekPop, PopupArea, SideBar, SideExplorer, SidePoint, SideScm, SideTools, TabTipPop, Wake,
    };
    pub use crate::app::{ImageView, MarkdownView};
    pub use crate::app::{TabDrop, WindowRequest, WindowRoots, can_dock};
    pub use crate::breadcrumbs::SEP as BREADCRUMB_SEP;
    pub use crate::buffer::Buffer;
    pub use crate::buffer::pos;
    pub use crate::code_action::BULB;
    pub use crate::command::SearchCommand;
    pub use crate::command::{Command, Motion};
    pub use crate::context_menu::{MenuRowView, MenuView};
    pub use crate::dialog_rows::{DialogInput, DialogLine, DialogPiece, DialogView, Tone as DialogTone};
    pub use crate::diff_rows::DiffRows;
    pub use crate::diff_view::Pair;
    pub use crate::disk::{BannerAction, BannerView};
    pub use crate::edit::{CursorStyle, Settings};
    pub use crate::editor_rows::*;
    pub use crate::explorer_rows::{ExplorerRow, FieldText};
    pub use crate::find::Field as FindField;
    pub use crate::find_rows::{FindToggle, FindView};
    pub use crate::grouped::RowKey as SearchRowKey;
    pub use crate::hex_rows::HexRows;
    pub use crate::history_rows::{CommitParts, CommitText, EntryText, HistoryCells, HistoryRow, SideHistory};
    pub use crate::image_tab::State as ImageState;
    pub use crate::layout::{
        ACTIVITY_WIDTH, CellPos, CellRect, DiffHit, HexHit, ListHit, MIN_EDITOR_HEIGHT, MIN_EDITOR_WIDTH,
        MIN_PANEL_HEIGHT, MIN_SIDE_WIDTH, PanelTab, ScrollTarget, SidePanel,
    };
    pub use crate::layout::{BarHit, BreadcrumbsHit, DividerId, DropSide, GroupId, NodeView, SplitDir};
    pub use crate::mouse_target::*;
    pub use crate::overlay_rows::{
        CheatColumn, CheatLine, CheatView, KeysPane, KeysRowView, LabelRun, PALETTE_ROWS, PaletteRowView, PaletteView,
    };
    pub use crate::panel_rows::PanelView;
    /// The panic hook (backs up every window's dirty buffers, removes the task sockets, exits).
    pub use crate::panic::install as install_panic_hook;
    pub use crate::popup_rows::{
        Chrome, HOVER, HoverContent, HoverLine, ListContent, ListRow, PEEK_CLOSE, PEEK_STAGE, PeekContent, PopupRun,
    };
    pub use crate::review::Pane as ReviewPane;
    pub use crate::review_rows::*;
    pub use crate::scm::RowKey as ScmRowKey;
    pub use crate::scm_rows::{ScmRow, ScmRowKind};
    pub use crate::scrollbar::MIN_THUMB_PX;
    pub use crate::scrollbar_rows::{BarView, GroupBarViews, MarksView, PxThumb};
    pub use crate::search_rows::{
        LINE_INDENT, PieceKind, REPLACE_ALL, REPLACE_ROW, SearchRow, SearchRowKind, SideSearch, TOGGLES,
    };
    pub use crate::search_view::Input as SearchInput;
    pub use crate::splash::{Item as SplashItem, items as splash_items};
    pub use crate::status_rows::StatusView;
    pub use crate::tab_bar::{TabBarModel, TabItem, TabKind};
    pub use crate::term_rows::TermRows;
    /// The neutral mouse pointer shape (`OSC 22`'s vocabulary): a GUI maps it to its own cursor.
    pub use crate::terminal::Pointer;
    pub use crate::theme::Theme;
    pub use crate::tools_rows::ToolRow;
    pub use crate::tools_view::RowKey as ToolsRowKey;
    /// The image view's checkerboard greys (`ui::image`, shared with the terminal drawing).
    pub use crate::ui::checker_colours;
    pub use crate::view::View;
    pub use crate::{Loaded, Process, load, start};

    /// jed-gui's single instance: where a `window` request goes in `target`'s terms. A folder is
    /// its own root; a file goes to the deepest of `roots` (open windows' roots) holding it, else
    /// to the root `jed-gui <file>` would pick. Returns the root and the file, if one.
    ///
    /// Blocking: call from `spawn_blocking`.
    pub fn route_target(
        target: &std::path::Path,
        roots: &[std::path::PathBuf],
    ) -> (std::path::PathBuf, Option<std::path::PathBuf>) {
        if target.is_dir() {
            return (target.to_path_buf(), None);
        }
        let deepest = roots
            .iter()
            .filter(|r| target.starts_with(r))
            .max_by_key(|r| r.components().count());
        let root = deepest
            .cloned()
            .unwrap_or_else(|| crate::workspace::root_for_file(target));
        (root, Some(target.to_path_buf()))
    }

    /// The recent workspaces, most recent first (`recent::list`).
    ///
    /// Blocking: call from `spawn_blocking`.
    pub fn recent_workspaces() -> Vec<std::path::PathBuf> {
        crate::recent::list(&crate::paths::state_dir(), std::path::Path::new("")).unwrap_or_default()
    }

    /// A `window` request as the running jed-gui gets it.
    pub struct HandOff {
        /// The folder or file.
        pub path: std::path::PathBuf,
        pub at: Option<(usize, usize)>,
    }

    pub use crate::ipc::{Reply, Responder};

    /// jed-gui's `gui.sock`, listening until dropped (which removes the file); the panic hook
    /// removes it too.
    pub struct Instance {
        server: crate::ipc::Server,
    }

    impl Drop for Instance {
        fn drop(&mut self) {
            crate::panic::set_ipc_socket(crate::panic::NO_APP_OWNER, self.server.path().to_path_buf(), None);
        }
    }

    /// Listens on `socket` (a stale file is replaced; the directory must exist, see
    /// `ipc::prepare_dir`): `on_window` gets every `window` request with the responder to answer
    /// once it is routed; anything else is answered with an error. Needs a tokio runtime.
    pub fn serve_instance(
        socket: &std::path::Path,
        on_window: impl Fn(HandOff, Responder) + Send + Sync + 'static,
    ) -> std::io::Result<Instance> {
        let server = crate::ipc::Server::start(socket, move |request, responder| match request.window {
            Some(path) if path.is_absolute() => {
                let at = request.line.map(|l| (l, request.col.unwrap_or(1)));
                on_window(HandOff { path, at }, responder);
            }
            Some(_) => responder.answer(Reply::error("a window request needs an absolute path")),
            None => responder.answer(Reply::error("jed-gui only takes window requests")),
        })?;
        crate::panic::set_ipc_socket(
            crate::panic::NO_APP_OWNER,
            socket.to_path_buf(),
            Some(socket.to_path_buf()),
        );
        Ok(Instance { server })
    }

    /// The default `gui.sock` path, with its directory made.
    pub fn instance_socket() -> std::io::Result<std::path::PathBuf> {
        let dir = crate::ipc::default_socket_dir();
        crate::ipc::prepare_dir(&dir)?;
        Ok(crate::ipc::gui_socket_path(&dir))
    }
    /// The key and mouse event types `App::handle_event` takes (the patched crossterm).
    pub use crossterm;
    /// `fakesh` and its prompt, for jed-gui's terminal tests (the `testing` feature).
    #[cfg(any(test, feature = "testing"))]
    pub use jterm::testing::{FAKE_PROMPT, fake_shell};
    /// The neutral `Style` the row model uses.
    pub use jtui;
}

pub fn run_tui() -> ExitCode {
    let loaded = match load() {
        Ok(l) => l,
        Err(code) => return code,
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("jed: can't start runtime: {e}");
            return ExitCode::FAILURE;
        }
    };

    panic::install();
    let kitty = terminal::kitty_supported();
    tracing::info!(kitty, "keyboard protocol");
    let graphics = terminal::graphics_supported(std::time::Duration::from_millis(250));
    let cursor = terminal::cursor_shape(&loaded.workspace.settings());
    let result = terminal::enter(kitty, cursor, &loaded.identity)
        .map_err(anyhow::Error::from)
        .and_then(|mut term| {
            runtime.block_on(async {
                let mut app = loaded.into_app(kitty);
                app.startup_terminal = true;
                app.graphics.enabled = graphics;
                app.graphics.cell = terminal::cell_pixels().unwrap_or(ui::kitty::DEFAULT_CELL);
                app.run(&mut term).await
            })
        });
    terminal::restore();

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("{e:#}");
            eprintln!("jed: {e:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_in_arguments() {
        assert_eq!(split_position("a.rs:12:5"), ("a.rs".into(), Some((12, 5))));
        assert_eq!(split_position("a.rs:12"), ("a.rs".into(), Some((12, 1))));
        assert_eq!(split_position("a.rs"), ("a.rs".into(), None));
        assert_eq!(split_position("a:b.rs:3"), ("a:b.rs".into(), Some((3, 1))));
        assert_eq!(split_position("a.rs:x"), ("a.rs:x".into(), None));
        assert_eq!(split_position(":3"), (":3".into(), None));
    }

    fn parse(args: &[&str]) -> Result<Args, String> {
        parse_args_from(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn unknown_options_are_rejected_and_plain_arguments_parse() {
        for flag in ["--bogus", "-x"] {
            let Err(err) = parse(&[flag]) else {
                panic!("{flag} should be an error")
            };
            assert!(err.contains("unknown option"), "{err}");
        }
        assert_eq!(parse(&["a.rs:3"]).unwrap().target.as_deref(), Some("a.rs:3"));
    }

    #[test]
    fn launch_services_launch_is_no_target_no_tty_and_root_cwd_or_bundle() {
        let root = Path::new("/");
        let plain = Path::new("/usr/local/bin/jed-gui");
        let bundle = Path::new("/Users/alice/Applications/Jed.app/Contents/MacOS/jed-gui");
        let f = launched_by_launch_services;
        assert!(f(true, None, root, plain, false, false), "cwd / and no tty");
        assert!(
            !f(true, None, root, plain, true, false),
            "a terminal in / still opens /"
        );
        assert!(!f(true, Some("x"), root, plain, false, false), "a target was given");
        assert!(
            !f(true, None, root, plain, false, true),
            "detached copy of a terminal launch"
        );
        assert!(
            f(true, None, Path::new("/Users/alice/x"), bundle, false, false),
            "bundle exe"
        );
        assert!(
            !f(true, None, Path::new("/Users/alice/x"), plain, false, false),
            "plain exe elsewhere"
        );
        assert!(!f(false, None, root, plain, false, false), "the terminal UI");
    }

    #[test]
    fn finder_launch_opens_the_recent_workspace_else_home() {
        let home = PathBuf::from("/Users/alice");
        let recent = vec![PathBuf::from("/Users/alice/a"), PathBuf::from("/Users/alice/b")];
        assert_eq!(finder_launch_dir(recent, home.clone()), PathBuf::from("/Users/alice/a"));
        assert_eq!(finder_launch_dir(vec![], home.clone()), home);
    }

    #[test]
    fn a_default_dir_is_the_workspace_only_without_a_target() {
        let tmp = tempfile::tempdir().unwrap();
        let args = |target: Option<&str>| Args {
            target: target.map(String::from),
            log_level: None,
            single: false,
            wait: false,
            authoring: None,
            perf: false,
            touch: false,
            claude: None,
        };
        let start = start_of_in(&args(None), Some(tmp.path())).unwrap();
        assert_eq!(start.root, workspace::normalize(tmp.path()));
        assert!(start.file.is_none());
        let other = tempfile::tempdir().unwrap();
        let start = start_of_in(&args(other.path().to_str()), Some(tmp.path())).unwrap();
        assert_eq!(start.root, workspace::normalize(other.path()));
    }

    #[test]
    fn gui_detaches_only_from_a_terminal_outside_single_file_mode() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a.rs");
        std::fs::write(&file, "").unwrap();
        let start = |mode, file: Option<&Path>| {
            Ok(Start {
                mode,
                root: tmp.path().to_path_buf(),
                file: file.map(|f| (f.to_path_buf(), None)),
                hint: None,
            })
        };
        let folder = start(app::Mode::Workspace, None);
        assert!(gui_detaches(&folder, true, None));
        assert!(gui_detaches(&start(app::Mode::Workspace, Some(&file)), true, None));
        assert!(
            !gui_detaches(&start(app::Mode::SingleFile, Some(&file)), true, None),
            "-s / --wait: the caller waits"
        );
        assert!(!gui_detaches(&folder, false, None), "not started from a terminal");
        assert!(!gui_detaches(&folder, true, Some("1".into())), "JED_GUI_FOREGROUND");
        assert!(
            !gui_detaches(&Err("no such folder".into()), true, None),
            "a target error is printed in the foreground"
        );
        let missing = tmp.path().join("missing.rs");
        assert!(
            !gui_detaches(&start(app::Mode::Workspace, Some(&missing)), true, None),
            "a file that can't be opened is reported in the foreground"
        );
    }

    #[test]
    fn single_file_flag() {
        for flag in ["-s", "--single"] {
            let args = parse(&[flag, "msg.txt:3"]).unwrap();
            assert!(args.single);
            assert_eq!(args.target.as_deref(), Some("msg.txt:3"));
        }
        assert!(!parse(&["a.rs"]).unwrap().single);
        assert!(parse(&["-s"]).is_err());
    }

    #[test]
    fn perf_flag() {
        assert!(parse(&["--perf", "a.rs"]).unwrap().perf);
        assert!(parse(&["--perf"]).unwrap().perf);
        assert!(!parse(&["a.rs"]).unwrap().perf);
    }

    #[test]
    fn touch_flag() {
        assert!(parse(&["--touch", "a.rs"]).unwrap().touch);
        assert!(parse(&["--touch"]).unwrap().touch);
        assert!(!parse(&["a.rs"]).unwrap().touch);
        assert!(parse(&["--touch", "-s"]).is_err(), "still needs a file");
    }

    #[test]
    fn wait_flag() {
        let args = parse(&["--wait", "msg.txt"]).unwrap();
        assert!(args.wait && !args.single);
        assert_eq!(args.target.as_deref(), Some("msg.txt"));
        assert!(!parse(&["a.rs"]).unwrap().wait);
        assert!(parse(&["--wait"]).is_err());
    }

    #[test]
    fn ipc_request_for_file_targets_only() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("msg.txt");
        std::fs::write(&file, "").unwrap();
        let file = workspace::normalize(&file);
        let env = || Some(std::ffi::OsString::from("/run/jed/1.sock"));
        let target = |t: &Path| t.to_str().unwrap().to_string();

        let (socket, req) = ipc_request(&parse(&["--wait", &target(&file)]).unwrap(), env()).unwrap();
        assert_eq!(socket, PathBuf::from("/run/jed/1.sock"));
        let want = ipc::Request {
            open: file.clone(),
            line: None,
            col: None,
            wait: true,
            ..Default::default()
        };
        assert_eq!(req, want);
        let with_pos = format!("{}:4:2", target(&file));
        let (_, req) = ipc_request(&parse(&["-s", &with_pos]).unwrap(), env()).unwrap();
        assert_eq!((req.line, req.col, req.wait), (Some(4), Some(2), false));
        assert_eq!(req.open, file);
        // A file that doesn't exist yet is sent too (absolute), for jed to create.
        let missing = tmp.path().join("new.txt");
        let (_, req) = ipc_request(&parse(&[&target(&missing)]).unwrap(), env()).unwrap();
        assert!(req.open.is_absolute() && req.open.ends_with("new.txt"));

        assert!(ipc_request(&parse(&[&target(&file)]).unwrap(), None).is_none());
        assert!(ipc_request(&parse(&[&target(&file)]).unwrap(), Some("".into())).is_none());
        assert!(ipc_request(&parse(&[]).unwrap(), env()).is_none(), "no target");
        assert!(
            ipc_request(&parse(&[&target(tmp.path())]).unwrap(), env()).is_none(),
            "a folder"
        );
    }

    #[test]
    fn claude_subcommands() {
        assert_eq!(parse(&["claude", "mcp"]).unwrap().claude, Some(claude::Cli::Mcp));
        let hook = parse(&["claude", "hook", "prompt"]).unwrap().claude;
        assert_eq!(hook, Some(claude::Cli::Hook(claude::HookKind::Prompt)));
        assert!(parse(&["claude"]).is_err());
        assert!(parse(&["claude", "hook", "x"]).is_err());
        assert!(parse(&["a.rs"]).unwrap().claude.is_none());
    }

    #[test]
    fn authoring_flags() {
        assert_eq!(
            parse(&["--new-language", "lua"]).unwrap().authoring,
            Some(Authoring::New("lua".into()))
        );
        let check = |sample: Option<&str>| {
            Some(Authoring::Check {
                id: "lua".into(),
                sample: sample.map(PathBuf::from),
            })
        };
        assert_eq!(parse(&["--check-language", "lua"]).unwrap().authoring, check(None));
        assert_eq!(
            parse(&["--check-language", "lua", "--sample", "a.lua"])
                .unwrap()
                .authoring,
            check(Some("a.lua"))
        );
        assert_eq!(
            parse(&["--sample", "a.lua", "--check-language", "lua"])
                .unwrap()
                .authoring,
            check(Some("a.lua"))
        );
        assert!(parse(&["a.rs"]).unwrap().authoring.is_none());
    }

    #[test]
    fn authoring_flags_are_refused_when_misused() {
        assert!(parse(&["--new-language"]).is_err());
        assert!(parse(&["--check-language"]).is_err());
        assert!(parse(&["--check-language", "lua", "--sample"]).is_err());
        assert!(
            parse(&["--sample", "a.lua"])
                .unwrap_err()
                .contains("only goes with --check-language")
        );
        assert!(parse(&["--new-language", "lua", "--sample", "a"]).is_err());
        assert!(parse(&["--new-language", "lua", "file.rs"]).is_err());
        assert!(parse(&["--check-language", "lua", "-s"]).is_err());
    }

    #[test]
    fn single_file_targets() {
        let dir = tempfile::tempdir().unwrap();
        let root = workspace::normalize(dir.path());
        std::fs::write(root.join(workspace::FILE_NAME), "").unwrap();
        std::fs::create_dir(root.join("sub")).unwrap();
        // A new file: its root is still the nearest `.workspace`.
        let new = root.join("sub/.new");
        let (r, (path, goto)) = resolve_single(&format!("{}:2", new.display())).unwrap();
        assert_eq!((r, path, goto), (root.clone(), new, Some((2, 1))));
        assert!(resolve_single(root.join("sub").to_str().unwrap()).is_err());
        assert!(resolve_single(root.join("nowhere/x").to_str().unwrap()).is_err());
    }
}
