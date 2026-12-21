//! Event loop. Owns all state and sends commands where they need to go.

mod backup;
mod blame;
mod branch_history;
mod breadcrumbs;
mod cheatsheet;
mod claude;
mod claude_log;
mod claude_lsp;
mod claude_review;
mod code_action;
mod commit_tabs;
mod completion;
mod config;
mod conflict;
mod context_menu;
mod cursors;
mod diagnostics_pull;
mod diff_edit;
mod diff_view;
mod discard;
mod disk;
mod explorer_drag;
mod field;
mod files;
mod find;
mod format;
mod git;
mod git_history;
mod gui;
mod gui_overlays;
mod gui_popups;
#[cfg(test)]
pub use git_history::StreamProbe;
mod hex;
mod history;
mod hover;
mod image;
mod indentation;
mod inline_rename;
mod ipc;
mod keys;
mod locations;
mod lsp;
mod markdown;
mod mode;
mod mouse;
mod mouse_hit;
mod navigation;
mod palette;
mod problems;
mod prompt;
mod quick_diff;
use crate::history::HistoryAction;
pub use quick_diff::{Peek, What};
mod recent;
mod rename;
mod reopen;
mod replace;
mod review;
mod review_comment;
mod review_forge;
mod review_format;
mod review_suggest;
mod review_write;
mod scm;
mod scrollbar;
mod semantic;
mod session;
mod shell;
mod side;
pub(crate) mod signature;
mod spell;
mod spell_cmd;
mod switch_header;
mod symbol_pick;
mod syntax;
pub(crate) mod tab_drag;
pub(crate) mod tab_tip;
mod tasks;
mod term_link;
mod term_search;
mod tools;
mod touch;
mod workspace_search;
mod workspace_symbol_pick;

pub use gui::{
    ActivityItem, BreadcrumbsRow, Deadline, EditorGrid, EventSource, GroupContent, GroupContentFrame, GroupHits,
    GroupLayout, GroupLayouts, GroupRows, ImageView, MarkdownView, PanelPoint, PopupArea, SideBar, SideExplorer,
    SidePoint, SideScm, SideTools, Wake, WindowRequest, WindowRoots,
};
pub use gui_popups::{EditorPopups, HoverPop, ListPop, PeekPop, TabTipPop};
pub use mode::Mode;
pub use tab_drag::{TabDrop, can_dock};

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use crossterm::event::{Event, EventStream, KeyCode, KeyEventKind, KeyModifiers};
use futures_util::StreamExt;
use ignore::overrides::Override;
use tokio::sync::mpsc;

use crate::buffer::{Buffer, BufferId, Buffers};
use crate::clipboard::{self, Clipboard, Copied};
use crate::command::Command;
use crate::config::keymap::{Context, Keymap, Platform};
use crate::config::settings::UserSettings;
use crate::edit::{self, RenderWhitespace, Settings, WordWrap};
use crate::explorer::{self, Explorer};
use crate::find::{Field, FindWidget};
use crate::group::{Group, Groups};
use crate::layout::{GroupId, HitMap, PanelTab, SidePanel, SplitDir};
use crate::mru;
use crate::palette::{FileMatcher, Palette, Picker};
use crate::search_view::SearchView;
use crate::terminal::{Identity, Term};
use crate::theme::{self, Theme};
use crate::view::View;
use crate::watcher::{self, Watcher};
use crate::workspace::Workspace;
use crate::workspace::trust::{Trust, TrustStore};
use crate::{logging, search, ui};

pub use inline_rename::InlineRename;
pub use mouse::{Drag, ListSurface};
pub use mouse_hit::ClickTracker;
pub use prompt::{InputKind, Prompt};

const SLOW_FRAME: Duration = Duration::from_millis(16);
const SLOW_TASK: Duration = Duration::from_millis(500);
/// File system events are batched for this long before acting on them.
const FS_DEBOUNCE: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warning,
    Error,
}

/// Where the frontend's keys come from: a terminal with the kitty keyboard protocol, one without
/// it (the start-up warning: some keys won't work), or no terminal at all — jed-gui reports every
/// key itself, so the warning would be wrong there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySource {
    Kitty,
    Legacy,
    Gui,
}

impl KeySource {
    /// A terminal's: `kitty` says whether it speaks the kitty keyboard protocol.
    pub fn terminal(kitty: bool) -> Self {
        if kitty { Self::Kitty } else { Self::Legacy }
    }
}

pub struct Message {
    pub text: String,
    pub level: Level,
}

/// Which deadline `App::next_timer` woke for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Timer {
    FsChanges,
    SearchDebounce,
    /// The `#` mode's query rested for `workspace_symbol_pick::DEBOUNCE`.
    WorkspaceSymbols,
    /// The mouse has rested on text for `hover::DELAY`.
    Hover,
    /// The mouse has rested on a tab for `tab_tip::DELAY`.
    TabTip,
    /// A touch press has lasted `jtui::touch::HOLD` (`app/touch.rs`).
    TouchHold,
    /// A word char was typed `completion::QUICK_DELAY` ago.
    Completion,
    /// The cursor rested `code_action::BULB_DELAY`: the lightbulb's request.
    Bulb,
    /// A buffer's semantic tokens are due (`app::semantic::DELAY` after its last edit).
    Semantic,
    /// A buffer's breadcrumbs outline is due (`app::breadcrumbs::DELAY` after its last edit).
    Breadcrumbs,
    /// A buffer's pull diagnostics are due (`app::diagnostics_pull::DELAY` after its last edit).
    PullDiagnostics,
    /// Edited buffers' gutter markers are due (`quick_diff::DELAY`).
    QuickDiff,
    /// Edited buffers' spelling is due (`spell::DELAY`).
    Spell,
    /// Diff tabs of edited buffers are due (`diff_view::DELAY`).
    Diff,
    /// Markdown previews of edited buffers are due (`markdown::DELAY`).
    Markdown,
    /// Edited buffers' inline blame is due (`blame::DELAY`).
    Blame,
    /// Dirty buffers changed since their backup are due (`backup::INTERVAL`).
    Backup,
    /// The deferred full git status walk is due (`STATUS_DEBOUNCE` after the head read).
    GitStatus,
    /// Log tabs may wake the loop again (`tools::LOG_FRAME` after the last wake).
    Logs,
    /// Quick open's matching was still running at the last tick (`FILES_POLL`).
    Files,
    /// A visible Code Review panel is due to look again (`review::POLL`).
    Review,
    /// A Claude language server query's deadline or retry (`claude_lsp`).
    ClaudeLsp,
    /// The servers have idled for `[lsp] idle_stop_minutes` (`lsp_idle_deadline`).
    LspIdle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Editor,
    /// The side panel: the explorer tree, or the Search view's query input (`ui.side_panel`).
    SidePanel,
    /// The find widget's input (`app.find.field` says which one).
    Find,
    /// The bottom panel (its tab, `ui.panel_tab`: the Problems list, the Locations list, a task).
    Panel,
    /// The terminal area (`App::terminals`): its active shell has the keys (`Context::Shell`).
    Terminal,
}

pub struct UiState {
    pub side_visible: bool,
    /// The TUI's side panel width in cells (the GUI's is `side_gui_width`, pixels).
    pub side_width: u16,
    /// The GUI's side panel width in pixels; `None` until it is dragged (see `SideState`).
    pub side_gui_width: Option<u16>,
    pub side_panel: SidePanel,
    pub focus: Focus,
    /// The bottom panel: shown, its height (border and tab strip included; clamped by
    /// `layout::compute`) and which tab it shows.
    pub panel_visible: bool,
    pub panel_height: u16,
    pub panel_tab: PanelTab,
    /// The terminal area: shown (while it holds a terminal) and its height (border and tab bar
    /// included; clamped by `layout::compute`).
    pub terminal_visible: bool,
    pub terminal_height: u16,
    /// "View: Toggle Render Whitespace" flipped the `render_whitespace` setting for this session
    /// (`App::render_whitespace`). Never written to a settings file; a `.workspace` reload keeps it.
    pub whitespace_toggled: bool,
    /// "View: Toggle Word Wrap" flipped the `word_wrap` setting for this session
    /// (`App::word_wrap`). Never written to a settings file; a `.workspace` reload keeps it.
    pub word_wrap_toggled: bool,
    /// The scroll bar whose thumb is under the pointer (drawn in its hover colour).
    pub scrollbar_hover: Option<crate::layout::ScrollTarget>,
}

/// The bottom panel's height until it's resized.
pub const PANEL_HEIGHT: u16 = 10;

/// The terminal area's height until it's resized.
pub const TERMINAL_HEIGHT: u16 = 12;

/// What to do once pending saves finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AfterSave {
    Quit,
    Close(GroupId, BufferId),
}

/// Explorer file operations, run off the UI thread.
#[derive(Debug, Clone)]
enum FileOp {
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Rename { from: PathBuf, to: PathBuf },
    Delete(PathBuf),
}

/// Results from background work.
enum AppEvent {
    /// Files: saves, opens, listings, file operations, file system events, quick open's walk.
    Files(files::FileEvent),
    /// Settings, keybindings and workspace config: re-reads and the files made for editing them.
    Config(config::ConfigEvent),
    /// Git status, HEAD and the Explorer's Git History page.
    Git(git::GitEvent),
    /// From a language server's task.
    Lsp(crate::lsp::Event),
    /// File history: snapshots, the picker's entries, a restore, the Explorer's File History.
    History(history::HistoryEvent),
    /// Workspace search, the Search view's replace and the Locations list's previews.
    Search(workspace_search::SearchEvent),
    /// Parses, syntax plugins' grammars and decoded semantic tokens.
    Syntax(syntax::SyntaxEvent),
    /// Find's hex count, big Markdown renders and word completion's collected words.
    View(hex::ViewEvent),
    /// Open files and hex tabs read to see whether they changed on disk.
    Disk(disk::DiskEvent),
    /// The task socket: its start and the requests of its clients.
    Ipc(ipc::IpcEvent),
    /// Task runs, shell tabs, shell integration, terminal links and recent-workspace launches.
    Terminal(shell::TerminalEvent),
    /// Tool logs: new lines and the newest log file.
    Logs(tools::LogEvent),
    /// A buffer's gutter markers, inline blame and a stage from the gutter.
    Gutter(quick_diff::GutterEvent),
    /// Diff tabs, stage / unstage from them, discards and commit tabs.
    Diff(diff_view::DiffEvent),
    /// The session, crash backups and the recent workspaces list.
    Session(session::SessionEvent),
    /// The spell checker: background checks and its dictionary / word file reads.
    Spell(spell::SpellEvent),
    /// The Code Review panel's lookups.
    Review(review::ReviewEvent),
}

/// The file to open at startup, with an optional 1-based line and column.
pub struct InitialFile {
    pub buffer: Buffer,
    pub goto: Option<(usize, usize)>,
}

pub struct App {
    /// Workspace or single file mode (`main`'s `-s`); `mode.allows(cmd)` gates commands and views.
    pub mode: Mode,
    /// Editor mode on a git message file (`main`): the status bar text in place of " Single file ".
    pub editor_hint: Option<&'static str>,
    /// `--touch` was given: the touch layout whatever `touch_layout` says (`App::touch`).
    pub touch_flag: bool,
    pub workspace: Workspace,
    pub trust: Trust,
    trust_store: TrustStore,
    pub buffers: Buffers,
    pub groups: Groups,
    /// The terminal area's groups (ids from `group::TERMINAL_GROUP_BASE`): only shell tabs.
    pub terminals: Groups,
    pub explorer: Explorer,
    excludes: Override,
    pub ui: UiState,
    /// Where things were drawn in the last frame, for mouse hit-testing.
    pub hits: HitMap,
    /// The window's (columns, rows) as of the last frame; (0, 0) before the first draw. Set by
    /// the frontend's render (`ui::render` from `Frame::area`); geometry that needs the screen
    /// (clamping the mouse, planning a new terminal's size) reads it, not `hits`.
    pub screen: (u16, u16),
    /// The wheel's leftover fraction of a line per scroll surface (`app/mouse.rs`).
    wheel_frac: mouse::WheelFrac,
    /// A pixel wheel's sub-row offset per list surface (`App::list_frac`, GUI only).
    list_fracs: mouse::ListFracs,
    /// The Explorer row being renamed in place (`app/inline_rename.rs`).
    pub inline_rename: Option<inline_rename::InlineRename>,
    /// The border layer's resolved cells, kept until the layout changes.
    pub borders: crate::ui::borders::Borders,
    pub keymap: Keymap,
    pub theme: Theme,
    pub settings: Settings,
    pub clipboard: Clipboard,
    pub prompt: Option<Prompt>,
    /// Command palette / quick open, while open. Below a prompt: a prompt gets keys first.
    pub palette: Option<Palette>,
    /// The keyboard cheat sheet overlay, while open (`app/cheatsheet.rs`): it takes every key
    /// and mouse event a prompt doesn't.
    pub cheat_sheet: Option<crate::cheatsheet::CheatSheet>,
    /// The keyboard shortcuts view, while open (`app/keys.rs`): it takes every key and mouse
    /// event a prompt doesn't.
    pub keys: Option<crate::keys::KeysView>,
    /// Quick open's file list; kept between openings so its threads are reused.
    files: Option<FileMatcher>,
    /// A `FileEvent::Matched` event is queued.
    files_pending: Arc<AtomicBool>,
    /// When to tick quick open's matcher again: its last tick found matching still running,
    /// and nucleo can miss the wake-up for that run (it checks `should_notify` before our
    /// tick sets it), so polling is what takes in its results.
    files_poll: Option<Instant>,
    /// Changes the log filter; `None` when logging is off (and in tests, unless set).
    pub log: Option<logging::LevelHandle>,
    pub log_dir: PathBuf,
    /// The tool logs (language servers', "jed"'s); `main` puts in the store its `tracing`
    /// layer feeds. `start` hands it to the language servers and, with a `state_dir`, gives it
    /// `<state dir>/logs/tools` to write to.
    pub logs: crate::logs::Logs,
    /// Log tabs' wake-up throttle (`app/tools.rs`).
    pub log_tabs: tools::LogTabs,
    /// Holds `settings.toml` (for "Preferences: Open User Settings"); `paths::config_dir()`.
    pub config_dir: PathBuf,
    /// Where the session file goes (`paths::state_dir()`); `None` turns sessions off (tests,
    /// unless set before `test_start`).
    pub state_dir: Option<PathBuf>,
    /// Names this app's slots in `panic`, so a closed app's late shutdown leaves a newer app's on
    /// the same root alone.
    pub(crate) panic_owner: u64,
    /// The home and config home the shell integration's init files are under (`paths::home()`,
    /// `paths::config_home()`); tests point it at a temp dir.
    pub shell_home: (PathBuf, PathBuf),
    /// The first shell tab started the integration check (`app/shell.rs`), once per run.
    pub shell_integration_checked: bool,
    /// The check's result once it arrived (`Some(None)`: a shell without a snippet).
    pub shell_integration_seen: Option<Option<crate::shell_integration::Status>>,
    /// Where the bundled dictionary and the notices are written out (`paths::data_dir()`,
    /// `assets::sync`, with the dictionary's first load); `None` in tests.
    pub data_dir: Option<PathBuf>,
    /// Where the task socket goes (`ipc::default_socket_dir()`); `None` (tests unless set) means
    /// no socket. `start` listens there.
    pub ipc_dir: Option<PathBuf>,
    /// The task socket and the clients waiting on files (`app/ipc.rs`).
    ipc: ipc::Ipc,
    /// The session's restore at start and save at quit.
    pub session: session::SessionState,
    /// Crash backups: the periodic writes, removals, the start's offer.
    pub backups: backup::BackupState,
    /// Recent workspaces: the start's record, the picker's entries.
    pub recent: recent::RecentState,
    /// The last commands picked from the palette and files opened, listed first by an empty
    /// palette / quick open query (`mru`).
    pub mru: mru::Mru,
    pub message: Option<Message>,
    after_save: Option<AfterSave>,
    /// Close Others / Close All's unsaved tabs still to ask about, in order (`close_tabs`).
    close_queue: std::collections::VecDeque<(GroupId, BufferId)>,
    /// Untitled buffers still waiting for their Save As prompt (Save All, Save in the quit prompt).
    save_as_queue: std::collections::VecDeque<BufferId>,
    /// A trust decision is needed but another prompt is open.
    trust_pending: bool,
    should_quit: bool,
    /// Also set by drawing itself (the horizontal bar's row appeared or went: draw again).
    pub(crate) needs_redraw: bool,
    /// A touch hold in progress, whose release opens a menu unless the finger moved (`app/touch.rs`).
    touch_hold: Option<touch::TouchHold>,
    tx: mpsc::UnboundedSender<AppEvent>,
    rx: mpsc::UnboundedReceiver<AppEvent>,
    /// Whether `start` creates the file watcher. Always on in production; in test builds it is
    /// off by default (the macOS FSEvents watcher is pathologically expensive — `notify` rebuilds
    /// its stream on every `watch` and pegs `fseventsd`) and tests that exercise file-change
    /// detection turn it back on with `enable_file_watching`.
    watch_files: bool,
    /// A pixel frontend (`begin`): Select All selects a Markdown preview's rendered text whole
    /// (`MarkdownTab::rich`) too, and the wheel scrolls a text editor by fractional rows
    /// (`View::top_frac`, `scroll_by`). Tests set it to drive the GUI's paths headlessly.
    pub(crate) gui: bool,
    /// Whether `start` opens one terminal in the terminal area (a normal run: `main` turns it on;
    /// off by default so the many test apps spawn no shells; tests of the startup terminal set it
    /// before `test_start`). Never in single file mode.
    pub startup_terminal: bool,
    /// Kitty graphics for image tabs (the terminal answered the start-up query): the bytes to
    /// write after a frame and what is in the terminal (`ui::kitty`).
    pub graphics: ui::kitty::Graphics,
    watcher: Option<Watcher>,
    /// `start_watcher`'s blocking task hasn't reported yet.
    watcher_starting: bool,
    /// The watcher covers the workspace root recursively (not at `$HOME`, `start_watcher`), so a
    /// git directory inside it needs no watch of its own (`watch_git_dir`).
    root_watched: bool,
    fs_pending: HashSet<PathBuf>,
    fs_deadline: Option<tokio::time::Instant>,
    listing: HashSet<PathBuf>,
    /// Files being opened, and where their selection goes once loaded.
    opening: HashMap<PathBuf, files::OpenRequest>,
    /// The number of the newest open request (`OpenRequest::seq`), and of the newest one shown:
    /// a read finishing after a later request's file was shown doesn't take the tab from it.
    open_seq: u64,
    open_shown: u64,
    clicks: ClickTracker,
    drag: Option<mouse::Drag>,
    /// Whether the terminal window has the focus (`Event::FocusGained` / `FocusLost`; true until the
    /// terminal says otherwise, and always so on terminals that don't report focus). The title bar greys out.
    pub window_focused: bool,
    /// The terminal last told it has the focus (`sync_terminal_focus`).
    terminal_focus: Option<jterm::run::RunId>,
    /// The mouse pointer's shape wanted (`run` sends it when it changes).
    pub pointer: crate::terminal::Pointer,
    /// The cell the pointer was last over, so a terminal program's OSC 22 shape change (on its
    /// output) updates `pointer` without the mouse moving (`terminal_output_pointer`).
    pointer_cell: Option<(u16, u16)>,
    /// The cursor shape the terminal has (`terminal::enter` sent the settings'; `run` sends a
    /// new one through `sync_cursor_shape` when a `.workspace` reload changes it).
    cursor_shape: crate::terminal::CursorShape,
    /// Render-time: the cursor shape (DECSCUSR) the program of the terminal whose cursor the
    /// last frame showed asked for; `None` (none asked, `CSI 0 q`, no terminal cursor) is the
    /// settings' shape. `sync_cursor_shape` sends it.
    pub(crate) terminal_cursor: Option<crate::terminal::CursorShape>,
    /// The window's identity (`terminal::enter` sent `start`; `main` replaces this with its own,
    /// which knows single file mode's file). `sync_window_title` re-sends its title after a
    /// `.workspace` reload changes `[window] title`.
    pub identity: crate::terminal::Identity,
    /// `[window] title` changed: the next `run` turn re-sends the OSC 2 title.
    title_dirty: bool,
    /// What the frontend is asked to do about windows (`take_window_request`).
    window_request: Option<WindowRequest>,
    /// The find widget's options (case, whole word, regex), which Cmd+D also uses for selected
    /// text (VS Code's `selectedTextMatchMode: findOptions`; it ignores `regex`).
    pub find_options: search::Options,
    /// The find / replace widget; its query outlives closing it.
    pub find: FindWidget,
    /// The search bar over a shell or task tab (`app/term_search.rs`).
    pub term_search: Option<crate::tasks::search::TermSearch>,
    /// The running Cmd+D / Cmd+Shift+L / Cmd+Alt+D session.
    match_session: Option<cursors::MatchSession>,
    /// A match command ran during this event (its selection change keeps the session).
    session_changed: bool,
    pre_event: Option<cursors::PreEvent>,
    /// The last workspace search's results (`None` before the first, or after an invalid regex).
    pub search: Option<crate::workspace_search::Results>,
    /// The Search view: its query, options, debounce and scroll.
    pub search_view: SearchView,
    /// The running workspace search; dropping it cancels it.
    search_task: Option<crate::workspace_search::Handle>,
    /// Numbers searches, so results of a replaced one are dropped.
    search_generation: u64,
    /// `.workspace` `[files] associations`, compiled.
    associations: crate::syntax::Associations,
    /// The Problems list's scroll and selection.
    pub problems: crate::problems::ProblemsView,
    /// Where the last F8 / Shift+F8 went: file, problem index, cursor position (so a cursor
    /// still there goes on from that problem).
    last_problem: Option<(PathBuf, usize, crate::buffer::pos::ByteIdx)>,
    /// Language servers.
    pub lsp: crate::lsp::Manager,
    /// Open files' languages, the config or trust changed: `sync_servers` has work to do.
    servers_dirty: bool,
    /// Language server requests waiting for their answers, by server and request id.
    requests: HashMap<(crate::lsp::ServerId, i64), lsp::Pending>,
    /// The hover popup and the mouse's resting timer.
    pub hover: crate::hover::HoverState,
    /// The tab tooltip (the file's path) and its resting timer.
    pub tab_tip: tab_tip::TabTip,
    /// The completion list, its pending request and the quick-suggestion timer.
    pub completion: crate::completion::Completion,
    /// The code action list, the lightbulb's rest and cache, the hover's quick fixes.
    pub code_actions: crate::code_action::CodeActions,
    /// The open context menu (`app::context_menu`); it takes the keys and mouse while open.
    pub context_menu: Option<crate::context_menu::ContextMenu>,
    /// Semantic tokens per buffer: result ids, raw arrays and the debounce (`app::semantic`).
    semantic: semantic::State,
    /// The row above each editor: outlines per buffer and the debounce (`app::breadcrumbs`).
    pub(crate) breadcrumbs: breadcrumbs::State,
    /// Pull diagnostics per buffer: result ids and the debounce (`app::diagnostics_pull`).
    pull: diagnostics_pull::State,
    /// The Locations list (go to definition's places), while there is one.
    pub locations: Option<crate::locations::Locations>,
    /// Numbers Locations lists, so file reads for a replaced one are dropped.
    locations_generation: u64,
    /// The git status (branch, changed files) and its refresh.
    pub git: git::GitState,
    /// Open files' checks against the disk.
    pub disk: disk::DiskChecks,
    /// File history tasks (snapshots after saves, moves after renames).
    pub file_history: history::HistoryTasks,
    /// The Search view's Replace (`app/replace.rs`): files being rewritten off-thread.
    pub replace: replace::ReplaceState,
    /// The gutter markers' schedule, the peek, stages waiting for a save.
    pub quick_diff: quick_diff::QuickDiffState,
    /// Spell check: dictionaries and the schedule (`app/spell.rs`).
    pub spell: spell::SpellApp,
    /// Inline blame's toggle and its recompute delay.
    pub blame: blame::BlameState,
    /// Diff tabs' ids, their reload delay, stages started from them.
    pub diffs: diff_view::DiffViews,
    /// Markdown previews' re-render schedule.
    pub markdown: markdown::MarkdownState,
    /// The Source Control view: collapsed sections, scroll, selection.
    pub scm: crate::scm::ScmView,
    /// The Tools view's list (`app/tools.rs`, drawn by `ui::tools`).
    pub tools_view: crate::tools_view::ToolsView,
    /// The Code Review panel (`app/review.rs`, drawn by `ui::review`).
    pub review: crate::review::ReviewState,
    /// The review comment box being written (`app/review_comment.rs`).
    composer: Option<review_comment::Composer>,
    /// A suggestion waiting for its file to open (`review_suggest`).
    suggest: Option<review_suggest::Staged>,
    /// A `review_apply_suggestion` tool call waiting for its answer (`claude_review`).
    claude_apply: Option<claude_review::Apply>,
    /// `find_definition` / `find_references` / `get_hover` calls waiting for a language server
    /// (`claude_lsp`).
    claude_lsp: claude_lsp::State,
    /// "Go to Symbol in Editor" while quick open's `@` mode is up (`symbol_pick`).
    symbol_pick: Option<symbol_pick::SymbolPick>,
    /// The signature help popup (`app/signature.rs`).
    pub(crate) signature: signature::State,
    /// "Go to Symbol in Workspace" while quick open's `#` mode is up (`workspace_symbol_pick`).
    workspace_pick: Option<workspace_symbol_pick::WorkspacePick>,
    /// When the user last did something, for stopping idle language servers (`app/lsp.rs`).
    lsp_idle: lsp::IdleClock,
    /// The Explorer view's "Git History" section: the active file's commits and the section's
    /// state (`app/git_history.rs`).
    pub git_history: crate::git_history::GitHistory,
    /// The Source Control view's commit history pane (`app/branch_history.rs`).
    pub branch_history: crate::git_history::GitHistory,
    /// The Explorer's "File History" section above it.
    pub file_history_view: crate::file_history_view::FileHistoryView,
    /// Stage All (or staging the picked files: these, relative to the work tree) waiting for
    /// these buffers' saves to end.
    stage_all_after_save: Option<(HashSet<BufferId>, Vec<PathBuf>)>,
    /// Task templates from `tasks.toml` and the task runs (`app/tasks.rs`).
    pub tasks: crate::tasks::Tasks,
    /// The environment tasks fill their `{{NAME}}`s from (`task_environments`); kept in the session.
    /// Not checked against the list until a task runs, so a missing one is just "none" then.
    pub environment: Option<String>,
    /// The hex data inspector is shown (`Command::HexToggleInspector`; kept in the session).
    pub hex_inspector: bool,
    /// The hex column's grouping chosen with `Command::HexCycleGrouping` (kept in the session);
    /// `None`: the `hex_group_bytes` setting's (`App::hex_grouping`).
    pub hex_group: Option<usize>,
    /// The byte order chosen with `Command::HexToggleByteOrder` (kept in the session); `None`: the
    /// `hex_byte_order` setting's (`App::hex_order`).
    pub hex_byte_order: Option<crate::hex::ByteOrder>,
    /// The syntax plugins whose grammars `start` loads (`app/syntax.rs`): `main` sets every
    /// registered one; tests name their own (the registry is global). Empty by default.
    pub syntax_plugins: Vec<crate::syntax::plugin::PluginId>,
    /// Each syntax plugin's grammar as the Tools view shows it (`app/syntax.rs`); empty until
    /// `load_grammars` queues them.
    pub grammars: Vec<(String, crate::tools_view::GrammarState)>,
    /// Back / forward navigation's history (`app/navigation.rs`).
    pub nav: navigation::NavState,
    /// Closed file tabs for Reopen Closed Editor (`app/reopen.rs`).
    pub closed: reopen::ClosedTabs,
    /// The last command `execute` ran, for tests.
    #[cfg(test)]
    pub last_command: Option<Command>,
    /// Every path `flush_fs_changes` handled, for tests.
    #[cfg(test)]
    pub fs_flushed: Vec<PathBuf>,
    /// While `Some`, the key dispatch's keymap branch pushes the command it found here instead of
    /// running it (`command_driven_tests`: the routing suite). For tests.
    #[cfg(test)]
    pub test_dispatch_log: Option<Vec<Command>>,
    /// Hooks on the history walk jobs, for tests.
    #[cfg(test)]
    pub stream_probe: std::sync::Arc<git_history::StreamProbe>,
    /// Hooks on the blame walk jobs, for tests.
    #[cfg(test)]
    pub blame_probe: std::sync::Arc<git_history::StreamProbe>,
}

impl App {
    /// `new_in` workspace mode (tests; `main` passes its mode).
    #[cfg(test)]
    pub fn new(workspace: Workspace, trust_store: TrustStore, initial: Option<InitialFile>, kitty: bool) -> Self {
        let identity = Self::start_identity(&workspace, Mode::Workspace, initial.as_ref());
        Self::new_in(
            Mode::Workspace,
            workspace,
            trust_store,
            initial,
            identity,
            KeySource::terminal(kitty),
        )
    }

    /// The start identity for `workspace` and its optional initial file (single file mode shows
    /// the file in the title and sets no workspace var). Test-only: `main` computes the same
    /// value from the CLI args — which know the single file even when it's binary and `initial`
    /// is `None` — and passes it into `new_in`, so it is built in exactly one place per run.
    #[cfg(test)]
    pub(crate) fn start_identity(workspace: &Workspace, mode: Mode, initial: Option<&InitialFile>) -> Identity {
        let single = initial.filter(|_| mode.is_single()).map(|f| f.buffer.path.as_path());
        Identity::new(crate::APP, &workspace.root, single, &crate::paths::home())
            .with_title(workspace.window_title().as_deref())
    }

    /// Must not start background work: it may run before the runtime is entered. `start` does that.
    /// Single file mode starts with the side panel hidden and asks no trust. `identity` comes from
    /// `main` (the caller knows single file mode's file even when it's binary and `initial` is
    /// `None`); tests build it with `start_identity`.
    pub fn new_in(
        mode: Mode,
        workspace: Workspace,
        trust_store: TrustStore,
        initial: Option<InitialFile>,
        identity: Identity,
        keys: KeySource,
    ) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let root = workspace.root.clone();
        let settings = workspace.settings();
        let mut app = Self {
            mode,
            editor_hint: None,
            touch_flag: false,
            trust: trust_store.evaluate(&root, &workspace.config),
            trust_store,
            cursor_shape: crate::terminal::cursor_shape(&settings),
            terminal_cursor: None,
            identity,
            title_dirty: false,
            window_request: None,
            settings,
            excludes: explorer::excludes(&root, &workspace.config.files.exclude),
            explorer: Explorer::new(root),
            workspace,
            buffers: Buffers::default(),
            groups: Groups::default(),
            terminals: Groups::starting_at(crate::group::TERMINAL_GROUP_BASE),
            ui: UiState {
                side_visible: !mode.is_single(),
                side_width: 30,
                side_gui_width: None,
                side_panel: SidePanel::Explorer,
                focus: Focus::Editor,
                panel_visible: false,
                panel_height: PANEL_HEIGHT,
                panel_tab: PanelTab::Problems,
                terminal_visible: false,
                terminal_height: TERMINAL_HEIGHT,
                whitespace_toggled: false,
                word_wrap_toggled: false,
                scrollbar_hover: None,
            },
            hits: HitMap::default(),
            screen: (0, 0),
            wheel_frac: mouse::WheelFrac::default(),
            list_fracs: mouse::ListFracs::default(),
            inline_rename: None,
            borders: Default::default(),
            keymap: Keymap::default_for(Platform::current()),
            theme: Theme::dark_plus(theme::terminal_has_truecolor()),
            #[cfg(not(test))]
            clipboard: Clipboard::system(),
            #[cfg(test)]
            clipboard: Clipboard::memory(),
            prompt: None,
            palette: None,
            cheat_sheet: None,
            keys: None,
            files: None,
            files_pending: Arc::new(AtomicBool::new(false)),
            files_poll: None,
            log: None,
            log_dir: logging::log_dir(),
            logs: Default::default(),
            log_tabs: Default::default(),
            config_dir: crate::paths::config_dir(),
            panic_owner: crate::panic::next_owner(),
            #[cfg(not(test))]
            state_dir: Some(crate::paths::state_dir()),
            #[cfg(test)]
            state_dir: None,
            shell_home: (crate::paths::home(), crate::paths::config_home()),
            shell_integration_checked: false,
            shell_integration_seen: None,
            data_dir: (!cfg!(test)).then(crate::paths::data_dir),
            ipc_dir: (!cfg!(test)).then(crate::ipc::default_socket_dir),
            ipc: Default::default(),
            session: Default::default(),
            backups: Default::default(),
            recent: Default::default(),
            mru: Default::default(),
            message: None,
            after_save: None,
            close_queue: Default::default(),
            save_as_queue: Default::default(),
            trust_pending: false,
            should_quit: false,
            needs_redraw: true,
            tx,
            rx,
            touch_hold: None,
            watch_files: !cfg!(test),
            gui: false,
            startup_terminal: false,
            graphics: ui::kitty::Graphics::default(),
            watcher: None,
            watcher_starting: false,
            root_watched: false,
            fs_pending: HashSet::new(),
            fs_deadline: None,
            listing: HashSet::new(),
            opening: HashMap::new(),
            open_seq: 0,
            open_shown: 0,
            clicks: ClickTracker::default(),
            drag: None,
            window_focused: true,
            terminal_focus: None,
            pointer: crate::terminal::Pointer::Default,
            pointer_cell: None,
            find_options: search::Options::default(),
            find: FindWidget::default(),
            term_search: None,
            match_session: None,
            session_changed: false,
            pre_event: None,
            search: None,
            search_view: SearchView::default(),
            search_task: None,
            search_generation: 0,
            associations: crate::syntax::Associations::default(),
            problems: Default::default(),
            last_problem: None,
            // Tests run no servers unless they plug in a launcher (`lsp.set_launcher`).
            #[cfg(not(test))]
            lsp: crate::lsp::Manager::new(Some(Arc::new(crate::lsp::ProcessLauncher)))
                .with_support_dir(crate::paths::state_dir().join("lsp")),
            #[cfg(test)]
            lsp: crate::lsp::Manager::new(None),
            servers_dirty: true,
            requests: HashMap::new(),
            hover: Default::default(),
            tab_tip: Default::default(),
            completion: Default::default(),
            code_actions: Default::default(),
            context_menu: None,
            semantic: Default::default(),
            breadcrumbs: Default::default(),
            pull: Default::default(),
            locations: None,
            locations_generation: 0,
            git: Default::default(),
            disk: Default::default(),
            file_history: Default::default(),
            replace: Default::default(),
            quick_diff: Default::default(),
            spell: Default::default(),
            markdown: Default::default(),
            blame: Default::default(),
            diffs: Default::default(),
            scm: Default::default(),
            tools_view: Default::default(),
            review: Default::default(),
            composer: None,
            suggest: None,
            claude_apply: None,
            claude_lsp: Default::default(),
            symbol_pick: None,
            signature: Default::default(),
            workspace_pick: None,
            lsp_idle: Default::default(),
            git_history: Default::default(),
            branch_history: {
                let mut h = crate::git_history::GitHistory::default();
                h.stale = true;
                h
            },
            file_history_view: Default::default(),
            stage_all_after_save: None,
            tasks: Default::default(),
            environment: None,
            hex_inspector: true,
            hex_group: None,
            hex_byte_order: None,
            syntax_plugins: Vec::new(),
            grammars: Vec::new(),
            nav: Default::default(),
            closed: Default::default(),
            #[cfg(test)]
            last_command: None,
            #[cfg(test)]
            fs_flushed: Vec::new(),
            #[cfg(test)]
            test_dispatch_log: None,
            #[cfg(test)]
            stream_probe: Default::default(),
            #[cfg(test)]
            blame_probe: Default::default(),
        };
        app.load_associations();
        match initial {
            Some(f) => {
                app.session.initial_goto = f.goto.is_some();
                app.add_buffer(f.buffer, f.goto.map(|(l, c)| files::Goto::Cursor(l, c)), true)
            }
            None if !mode.is_single() => app.ui.focus = Focus::SidePanel,
            None => {}
        }
        if keys == KeySource::Legacy {
            app.notify(
                Level::Warning,
                "Terminal lacks the kitty keyboard protocol: some keys won't work. Quit with Ctrl+Q".into(),
            );
        }
        if let Some(e) = app.workspace.config_error.clone() {
            app.notify(Level::Error, e);
        }
        // Single file mode runs no servers or tasks: nothing to trust.
        if app.trust == Trust::Undecided && !mode.is_single() {
            app.ask_trust();
        }
        app
    }

    /// Background work that needs the runtime: watching, the first listing and git status,
    /// language servers.
    pub(crate) fn start(&mut self) {
        self.sync_touch_layout();
        self.start_image_jobs();
        self.start_tool_logs();
        self.load_grammars();
        if self.mode.is_single() {
            self.start_single();
            return;
        }
        let tx = self.tx.clone();
        self.lsp.start(Arc::new(move |ev| {
            let _ = tx.send(AppEvent::Lsp(ev));
        }));
        let tx = self.tx.clone();
        self.tasks.start(Arc::new(move |ev| {
            let _ = tx.send(AppEvent::Terminal(shell::TerminalEvent::Task(ev)));
        }));
        if self.watch_files {
            self.start_watcher();
        }
        self.start_ipc();
        self.start_terminal();
        self.refresh_git_head();
        self.restore_session();
        self.scan_backups();
        self.detect_termctl();
        self.record_recent();
        let root = self.workspace.root.clone();
        self.request_listing(root);
        self.reveal_active();
        self.sync_syntax();
        self.sync_servers();
        self.sync_quick_diff();
        self.sync_spell();
        self.sync_blame();
        self.sync_diffs();
        self.sync_markdown();
        self.sync_hex_pages();
        self.sync_commit_tabs();
        self.sync_git_history();
        self.sync_branch_history();
        self.sync_file_history();
    }

    /// `start` in single file mode: only the file is watched (for disk changes) and crash
    /// backups scanned; no servers, tasks, git, session, recent entry or listing.
    fn start_single(&mut self) {
        if let Some(path) = self.active_path()
            && self.watch_files
        {
            let tx = self.tx.clone();
            match watcher::start_file(&path, &self.config_dir, move |paths| {
                let _ = tx.send(AppEvent::Files(files::FileEvent::FsChanged(paths)));
            }) {
                Ok(w) => self.watcher = Some(w),
                Err(e) => self.notify(Level::Warning, format!("Not watching for file changes: {e}")),
            }
        }
        self.watch_config_dir();
        self.scan_backups();
        self.reveal_active();
        self.sync_syntax();
    }

    /// Starts the workspace's recursive watch in `spawn_blocking` (on a large root such as
    /// `$HOME` the first watch walks the whole tree for seconds) → `FileEvent::WatcherStarted`
    /// (`watcher_started`, which then checks the open files against disk for what changed
    /// meanwhile).
    /// A workspace at `$HOME` isn't watched (only the config directory and the git directory,
    /// in `watcher_started`): a recursive watch there would cover the user's whole home tree.
    fn start_watcher(&mut self) {
        let at_home = watcher::is_home(&self.workspace.root, std::env::home_dir().as_deref());
        if at_home {
            tracing::info!("workspace is the home directory: not watching it for file changes");
        }
        self.root_watched = !at_home;
        let root = (!at_home).then(|| self.workspace.root.clone());
        let tx = self.tx.clone();
        self.watcher_starting = true;
        tokio::task::spawn_blocking(move || {
            let events = tx.clone();
            let result = watcher::start(root.as_deref(), move |paths| {
                let _ = events.send(AppEvent::Files(files::FileEvent::FsChanged(paths)));
            })
            .map_err(|e| e.to_string());
            let _ = tx.send(AppEvent::Files(files::FileEvent::WatcherStarted(result)));
        });
    }

    /// `FileEvent::WatcherStarted`: keeps the watcher and adds the watches `start` would have,
    /// the config directory and a git directory outside the root.
    pub(super) fn watcher_started(&mut self, result: Result<Watcher, String>) {
        self.watcher_starting = false;
        match result {
            Ok(w) => {
                self.watcher = Some(w);
                // Files changed on disk during the walk sent no event.
                self.check_open_files(|_| true);
            }
            Err(e) => self.notify(Level::Warning, format!("Not watching for file changes: {e}")),
        }
        self.watch_config_dir();
        if let Some(git_dir) = self.git.status.as_ref().map(|s| s.repo.git_dir.clone()) {
            self.watch_git_dir(&git_dir);
        }
    }

    /// Watches the config dir's own files (not its subdirectories) so `settings.toml` and
    /// `keybindings.toml` reload live. A missing dir (a fresh install) waits until one of those
    /// files is created (`UserSettingsReady` / `KeybindingsReady`); watching it again is harmless.
    fn watch_config_dir(&mut self) {
        if !self.config_dir.is_dir() {
            return;
        }
        let Some(w) = self.watcher.as_mut() else { return };
        match w.watch_dir(&self.config_dir) {
            Ok(()) => tracing::info!(dir = %self.config_dir.display(), "watching the config directory"),
            Err(e) => tracing::warn!(dir = %self.config_dir.display(), "can't watch the config directory: {e}"),
        }
    }

    /// Draws a frame when one was asked for. A frame can ask for one more (a horizontal bar's
    /// row appeared or went, `ui::render`): that one is drawn now, not at the next event.
    pub(crate) fn redraw<B: ratatui::backend::Backend>(
        &mut self,
        terminal: &mut ratatui::Terminal<B>,
    ) -> Result<(), B::Error> {
        for _ in 0..2 {
            if !std::mem::take(&mut self.needs_redraw) {
                break;
            }
            terminal.draw(|f| ui::render(f, self))?;
            self.after_frame();
        }
        Ok(())
    }

    /// The steps before a frame is drawn, once per turn (so a burst of keys is one incremental
    /// re-parse): the `sync_*` of every area, then the log errors and tool logs. The TUI's `run`,
    /// the GUI's pump, `pump` and `settle` all call it.
    pub fn before_frame(&mut self) {
        self.sync_syntax();
        self.sync_servers();
        self.sync_quick_diff();
        self.sync_spell();
        self.sync_blame();
        self.sync_diffs();
        self.sync_markdown();
        self.sync_hex_pages();
        self.sync_commit_tabs();
        self.sync_git_history();
        self.sync_branch_history();
        self.sync_file_history();
        self.sync_backups();
        self.report_log_errors();
        self.sync_logs();
    }

    /// The steps after each drawn frame: the previews were fitted and the sources scrolled by it
    /// (`sync_markdown`), the hex tabs' pages follow the view (`sync_hex_pages`).
    pub fn after_frame(&mut self) {
        self.sync_markdown();
        self.sync_hex_pages();
        self.sweep_images();
        self.start_graphics_jobs();
    }

    /// The step at the end of an event loop turn, drawn or not: the crash backups' snapshot.
    pub fn end_turn(&mut self) {
        self.update_crash_snapshot();
    }

    pub async fn run(&mut self, terminal: &mut Term) -> anyhow::Result<()> {
        self.start();
        let mut events = EventStream::new();
        let mut pointer = crate::terminal::Pointer::Default;
        loop {
            if self.should_quit {
                self.shutdown().await;
                return Ok(());
            }
            self.before_frame();
            if self.graphics.enabled {
                self.graphics.cell = crate::terminal::cell_pixels().unwrap_or(ui::kitty::DEFAULT_CELL);
            }
            if self.needs_redraw {
                let t = Instant::now();
                self.redraw(terminal)?;
                self.write_graphics(terminal.backend_mut())?;
                if t.elapsed() > SLOW_FRAME {
                    tracing::warn!(elapsed_ms = t.elapsed().as_millis() as u64, "slow frame");
                }
            }
            if self.pointer() != pointer {
                pointer = self.pointer();
                crate::terminal::set_pointer(terminal.backend_mut(), pointer)?;
            }
            self.sync_cursor_shape(terminal.backend_mut())?;
            self.sync_window_title(terminal.backend_mut())?;
            let timer = self.next_timer();
            tokio::select! {
                ev = events.next() => match ev {
                    Some(ev) => self.handle_event(ev?),
                    None => {
                        self.shutdown().await;
                        return Ok(());
                    }
                },
                Some(msg) = self.rx.recv() => self.handle_app_event(msg),
                t = timer => self.on_timer(t),
            }
            // Drain whatever else is already queued, so a burst becomes one frame.
            // Polled from this task (not `now_or_never`), so the stream keeps our real waker.
            loop {
                tokio::select! {
                    biased;
                    Some(ev) = events.next() => self.handle_event(ev?),
                    _ = std::future::ready(()) => break,
                }
            }
            self.end_turn();
        }
    }

    /// Sleeps until the earliest pending deadline (the fs-event batch, the Search view's
    /// debounce, the mouse's hover rest, quick suggestions, the gutter markers', diff tabs' and
    /// inline blame's delays, crash backups), or forever when none is pending; `run` and `settle` both
    /// wait on it. The future borrows nothing, so it can sit in a `select!` beside `self.rx`.
    fn next_timer(&self) -> impl Future<Output = Timer> + 'static {
        let next = [
            (self.fs_deadline.map(tokio::time::Instant::into_std), Timer::FsChanges),
            (self.search_view.deadline(), Timer::SearchDebounce),
            (self.workspace_symbols_deadline(), Timer::WorkspaceSymbols),
            (self.hover.deadline(), Timer::Hover),
            (self.tab_tip.deadline(), Timer::TabTip),
            (self.touch_deadline(), Timer::TouchHold),
            (self.completion.deadline(), Timer::Completion),
            (self.code_actions.deadline(), Timer::Bulb),
            (self.semantic.deadline(), Timer::Semantic),
            (self.breadcrumbs.deadline(), Timer::Breadcrumbs),
            (self.pull.deadline(), Timer::PullDiagnostics),
            (self.quick_diff.deadline(), Timer::QuickDiff),
            (self.spell.deadline(), Timer::Spell),
            (self.diffs.deadline(), Timer::Diff),
            (self.markdown.deadline(), Timer::Markdown),
            (self.blame.deadline(), Timer::Blame),
            (self.backups.deadline(), Timer::Backup),
            (self.git.status_deadline(), Timer::GitStatus),
            (self.log_tabs.deadline(), Timer::Logs),
            (self.files_poll, Timer::Files),
            (self.review_deadline(), Timer::Review),
            (self.claude_lsp.deadline(), Timer::ClaudeLsp),
            (self.lsp_idle_deadline(), Timer::LspIdle),
        ]
        .into_iter()
        .filter_map(|(at, timer)| Some((tokio::time::Instant::from_std(at?), timer)))
        .min_by_key(|(at, _)| *at);
        async move {
            match next {
                Some((at, timer)) => {
                    // A passed deadline is ready at once: a `Sleep` compares it with the timer
                    // driver's last tick, which lags the clock when the driver hasn't turned
                    // lately, so it could stay pending on `fire_due_timers`' single poll.
                    if at > tokio::time::Instant::now() {
                        tokio::time::sleep_until(at).await;
                    }
                    timer
                }
                None => std::future::pending().await,
            }
        }
    }

    /// A deadline from `next_timer` passed.
    fn on_timer(&mut self, timer: Timer) {
        match timer {
            Timer::FsChanges => self.flush_fs_changes(),
            Timer::SearchDebounce => self.search_tick(Instant::now()),
            Timer::WorkspaceSymbols => self.workspace_symbols_tick(Instant::now()),
            Timer::Hover => self.hover_tick(Instant::now()),
            Timer::TabTip => self.tab_tip_tick(Instant::now()),
            Timer::TouchHold => self.touch_tick(Instant::now()),
            Timer::Completion => self.completion_tick(Instant::now()),
            Timer::Bulb => self.bulb_tick(Instant::now()),
            Timer::Semantic => self.semantic_tick(Instant::now()),
            Timer::Breadcrumbs => self.breadcrumbs_tick(Instant::now()),
            Timer::PullDiagnostics => self.pull_tick(Instant::now()),
            Timer::QuickDiff => self.sync_quick_diff(),
            Timer::Spell => self.sync_spell(),
            Timer::Diff => self.sync_diffs(),
            Timer::Markdown => self.sync_markdown(),
            Timer::Blame => self.sync_blame(),
            Timer::Backup => self.backup_tick(Instant::now()),
            Timer::GitStatus => self.ensure_status_loaded(),
            Timer::Logs => self.logs_tick(),
            Timer::Files => self.files_matched(),
            Timer::Review => self.review_refresh(),
            Timer::ClaudeLsp => self.claude_lsp_tick(Instant::now()),
            Timer::LspIdle => self.lsp_idle_tick(Instant::now()),
        }
    }

    /// Replaces the keymap (the defaults plus `keybindings.toml`), reporting problems loading it.
    pub fn set_keymap(&mut self, keymap: Keymap, errors: Vec<String>) {
        self.keymap = keymap;
        self.report_errors(errors);
    }

    /// A live reload of `settings.toml`: its overrides take the place of the startup ones (still
    /// layered under `.workspace`, per key), its `[lsp.<id>]` servers replace the old ones. A file
    /// that can't be read or parsed keeps the last good settings.
    pub(super) fn settings_loaded(&mut self, result: Result<UserSettings, String>) {
        let user = match result {
            Ok(user) => user,
            Err(e) => {
                self.notify(Level::Error, e);
                return;
            }
        };
        self.workspace.user_settings = user.overrides;
        self.workspace.user_window = user.window;
        self.workspace.user_lsp_idle_stop_minutes = user.lsp_idle_stop_minutes;
        self.settings = self.workspace.settings();
        self.sync_touch_layout();
        let title = self.workspace.window_title();
        if title.as_deref() != self.identity.title_override() {
            self.identity.set_title(title.as_deref());
            self.title_dirty = true;
        }
        let (servers, server_errors) = crate::lsp::config::user_servers(&user.lsp);
        self.lsp.builtins.user = servers;
        self.servers_dirty = true;
        let mut errors = user.errors;
        errors.extend(server_errors);
        // A problem stays on screen; only a clean load says it reloaded.
        let reloaded = errors.is_empty();
        self.report_errors(errors);
        if reloaded {
            self.notify(Level::Info, format!("Reloaded {}", crate::config::settings::FILE_NAME));
        }
    }

    /// A live reload of `keybindings.toml`: as `main` does at startup. A file that can't be read or
    /// parsed keeps the last good keymap.
    pub(super) fn keymap_loaded(&mut self, result: Result<(Keymap, Vec<String>), String>) {
        let (keymap, errors) = match result {
            Ok(loaded) => loaded,
            Err(e) => {
                self.notify(Level::Error, e);
                return;
            }
        };
        let reloaded = errors.is_empty();
        self.set_keymap(keymap, errors);
        if reloaded {
            self.notify(Level::Info, format!("Reloaded {}", crate::config::keymap::FILE_NAME));
        }
    }

    /// Shows the first of some problems loading a config file (and how many more there are).
    pub fn report_errors(&mut self, errors: Vec<String>) {
        if let Some(first) = errors.first() {
            let more = match errors.len() {
                1 => String::new(),
                n => format!(" (and {} more)", n - 1),
            };
            self.notify(Level::Error, format!("{first}{more}"));
        }
    }

    fn notify(&mut self, level: Level, text: String) {
        match level {
            Level::Info => tracing::info!("{text}"),
            Level::Warning => tracing::warn!("{text}"),
            Level::Error => tracing::error!("{text}"),
        }
        self.message = Some(Message { text, level });
        self.needs_redraw = true;
    }

    /// The active tab's buffer and view.
    /// The active editor group.
    pub fn group(&self) -> &Group {
        self.groups.active_group()
    }

    pub fn group_mut(&mut self) -> &mut Group {
        self.groups.active_group_mut()
    }

    pub fn active_mut(&mut self) -> Option<(&mut Buffer, &mut View)> {
        let tab = self.groups.active_group_mut().active_tab_mut()?;
        let buf = self.buffers.get_mut(tab.buffer)?;
        Some((buf, &mut tab.view))
    }

    /// Sends the cursor shape (DECSCUSR) to `out` when it isn't the one sent last: the focused
    /// terminal program's (`terminal_cursor`), else the settings'.
    pub fn sync_cursor_shape(&mut self, out: &mut impl std::io::Write) -> std::io::Result<()> {
        let shape = self
            .terminal_cursor
            .unwrap_or_else(|| crate::terminal::cursor_shape(&self.settings));
        if shape != self.cursor_shape {
            crate::terminal::set_cursor_shape(out, shape)?;
            self.cursor_shape = shape;
        }
        Ok(())
    }

    /// Re-sends the window's OSC 2 title when a `.workspace` reload changed `[window] title`
    /// (the title stack was pushed at start; this never pushes it again).
    pub fn sync_window_title(&mut self, out: &mut impl std::io::Write) -> std::io::Result<()> {
        if self.take_title().is_some() {
            out.write_all(self.identity.title_sequence().as_bytes())?;
            out.flush()?;
        }
        Ok(())
    }

    /// The window title's text once after `[window] title` changed (a `.workspace` reload), else
    /// `None`; the GUI sets its window title from it, the TUI sends it as OSC 2
    /// (`sync_window_title`).
    pub fn take_title(&mut self) -> Option<String> {
        std::mem::take(&mut self.title_dirty).then(|| self.identity.title_text())
    }

    /// The mouse pointer's shape wanted now; a frontend applies it when it changes.
    pub fn pointer(&self) -> crate::terminal::Pointer {
        self.pointer
    }

    /// The whitespace the editor draws: the `render_whitespace` setting, or — after "View: Toggle
    /// Render Whitespace" — `none`, or the setting's mode again (`all` if that is `none`).
    pub fn render_whitespace(&self) -> RenderWhitespace {
        match (self.settings.render_whitespace, self.ui.whitespace_toggled) {
            (mode, false) => mode,
            (RenderWhitespace::None, true) => RenderWhitespace::All,
            (_, true) => RenderWhitespace::None,
        }
    }

    /// Whether long lines wrap: the `word_wrap` setting, or — after "View: Toggle Word Wrap" —
    /// the other mode for this session. The touch layout wraps unless a `word_wrap` is set.
    pub fn word_wrap(&self) -> WordWrap {
        let set =
            self.workspace.user_settings.word_wrap.is_some() || self.workspace.config.settings.word_wrap.is_some();
        let base = if self.touch() && !set {
            WordWrap::On
        } else {
            self.settings.word_wrap
        };
        if (base == WordWrap::On) != self.ui.word_wrap_toggled {
            WordWrap::On
        } else {
            WordWrap::Off
        }
    }

    pub fn active_buffer(&self) -> Option<&Buffer> {
        self.buffers.get(self.group().active_tab()?.buffer)
    }

    /// Runs the command a key resolved to (under `cfg(test)` with `test_dispatch_log` set: records it).
    fn dispatch_key_command(&mut self, cmd: Command) {
        #[cfg(test)]
        if let Some(log) = self.test_dispatch_log.as_mut() {
            log.push(cmd);
            return;
        }
        self.execute(cmd);
    }

    pub(super) fn context(&self) -> Context {
        if self.palette.is_some() {
            return Context::Palette;
        }
        if self.context_menu.is_some() {
            return Context::ContextMenu;
        }
        if self.term_search_active() {
            return Context::TermSearch;
        }
        match self.ui.focus {
            Focus::Editor if self.code_actions_shown() => Context::CodeActions,
            Focus::Editor if self.completion_shown() => Context::Suggest,
            Focus::Editor if self.signature_cycles() => Context::ParameterHints,
            Focus::Editor if self.composer_active() => Context::Composer,
            Focus::Editor if self.group().active_diff().is_some() => Context::Diff,
            Focus::Editor if self.group().active_hex().is_some() => Context::Hex,
            Focus::Editor if self.group().active_markdown().is_some() => Context::Markdown,
            Focus::Editor if self.group().active_image().is_some() => Context::Image,
            Focus::Editor if self.active_commit().is_some() => Context::Commit,
            Focus::Editor if self.group().active_shell().is_some() => Context::Shell,
            Focus::Terminal => Context::Shell,
            Focus::Editor => Context::Editor,
            Focus::SidePanel if self.ui.side_panel == SidePanel::Search && self.search_view.list_focused => {
                Context::SearchResults
            }
            Focus::SidePanel if self.ui.side_panel == SidePanel::Search => Context::Search,
            Focus::SidePanel if self.ui.side_panel == SidePanel::SourceControl => Context::Scm,
            Focus::SidePanel if self.ui.side_panel == SidePanel::Tools => Context::Tools,
            Focus::SidePanel if self.ui.side_panel == SidePanel::Review => Context::Review,
            // The history section (in the Explorer) comes before the tree's context.
            Focus::SidePanel if self.git_history_focused() => Context::GitHistory,
            Focus::SidePanel if self.file_history_focused() => Context::FileHistory,
            Focus::SidePanel => Context::Explorer,
            Focus::Find if self.find.field == Field::Replace => Context::Replace,
            Focus::Find => Context::Find,
            Focus::Panel => match self.ui.panel_tab {
                PanelTab::Problems => Context::Problems,
                PanelTab::Locations => Context::Locations,
                PanelTab::Task(_) => Context::Task,
            },
        }
    }

    pub fn handle_event(&mut self, ev: Event) {
        // A pointer move draws nothing by itself: every handler it reaches sets `needs_redraw`
        // when what it shows changed (hover rows, popups, tooltips, scroll bar thumbs).
        let moved = matches!(&ev, Event::Mouse(m) if m.kind == crossterm::event::MouseEventKind::Moved);
        if !moved {
            self.needs_redraw = true;
        }
        match &ev {
            Event::Key(k) if k.kind == KeyEventKind::Release => {}
            Event::Key(_) | Event::Mouse(_) | Event::Paste(_) | Event::FocusGained => self.note_input(),
            _ => {}
        }
        self.input_turn(|app| app.handle_event_body(ev));
    }

    /// One input as the app takes it in, the steps around `f` (the input's own handling): note
    /// the view's state before it, record a jump for back / forward, and afterwards let the other
    /// views follow its edits (`sync_views`, which also feeds Cmd+U / ends a Cmd+D session), then
    /// the find results and every request / popup check. Every input path (`handle_event`, the
    /// GUI's pointer and input method, `run_command`) goes through here. Focus leaving the
    /// Search view (a click elsewhere, a key) commits its query to the history: one O(1)
    /// comparison per input instead of a hook in every click site.
    pub(super) fn input_turn(&mut self, f: impl FnOnce(&mut Self)) {
        self.note_pre_event();
        let here = self.nav_begin();
        let in_search = self.search_focused();
        f(self);
        if in_search && !self.search_focused() {
            self.commit_search_query();
        }
        self.nav_end(here, true);
        self.sync_views();
        self.refresh_find();
        self.check_completion();
        self.check_signature();
        self.check_requests();
        self.check_hover();
        self.check_code_actions();
        self.check_semantic();
        self.check_breadcrumbs();
        self.check_pull();
        self.check_peek();
        self.sync_terminal_focus();
    }

    fn handle_event_body(&mut self, ev: Event) {
        let ev = match ev {
            Event::Mouse(m) => Event::Mouse(self.clamp_to_screen(m)),
            ev => ev,
        };
        match ev {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                tracing::trace!(target: "input", ?key);
                // A key snaps every list back to whole rows (a pixel frontend's sub-row offset).
                self.list_fracs.clear();
                self.message = None;
                self.clear_tab_tip();
                // Any key closes the hover popup; Esc in the editor does only that.
                let popup = self.hover.popup.is_some();
                if !matches!(key.code, KeyCode::Modifier(_)) {
                    self.close_hover();
                }
                let esc = key.code == KeyCode::Esc && key.modifiers.is_empty();
                let enter = key.code == KeyCode::Enter && key.modifiers.is_empty();
                // The gutter's peek takes Enter (stage) and Esc in the editor; other keys close it.
                let peek = self.quick_diff.peek.is_some()
                    && self.prompt.is_none()
                    && self.palette.is_none()
                    && self.ui.focus == Focus::Editor
                    && (esc || enter);
                if !peek && !matches!(key.code, KeyCode::Modifier(_)) {
                    self.close_peek();
                }
                if esc {
                    // Esc abandons a touch hold: its release opens no menu.
                    self.touch_hold = None;
                }
                if esc
                    && matches!(self.drag, Some(mouse::Drag::Tab(_) | mouse::Drag::Explorer(_)))
                    && self.prompt.is_none()
                    && self.cheat_sheet.is_none()
                    && self.keys.is_none()
                    && self.palette.is_none()
                {
                    // A drag in flight with no overlay up: Esc cancels it (the mouse release then
                    // moves nothing). With a prompt, palette or key overlay open, Esc goes to it
                    // first (VS Code's overlay-first order).
                    self.drag = None;
                } else if self.prompt.is_some() {
                    self.handle_prompt_key(key);
                } else if self.context_menu.is_some() {
                    self.context_menu_key(key);
                } else if self.cheat_sheet.is_some() {
                    self.cheat_sheet_key(key);
                } else if self.keys.is_some() {
                    self.keyboard_shortcuts_key(key);
                } else if popup && esc && self.palette.is_none() && self.ui.focus == Focus::Editor {
                    // Closed above.
                } else if peek {
                    if enter {
                        self.stage_peek();
                    } else {
                        self.close_peek();
                    }
                } else if self.inline_rename.is_some() && self.palette.is_none() {
                    self.inline_rename_key(key);
                } else if let Some(cmd) = self.keymap.lookup(&key, self.context())
                    && !(self.field_focused() && field::has_field_meaning(cmd))
                {
                    self.dispatch_key_command(cmd);
                } else if self.terminal_copy_key(&key) {
                    // macOS's Cmd+C over a terminal with a mouse selection: it copies. With none the
                    // key falls through to the program. Linux's Ctrl+C is always the program's.
                    self.execute(Command::Copy);
                } else if self.palette.is_some() {
                    self.palette_key(key);
                } else if self.ui.focus == Focus::Find {
                    self.find_key(key);
                } else if self.search_focused() {
                    self.search_key(key);
                } else if self.term_search_active() {
                    self.term_search_key(key);
                } else if self.task_focused().is_some() {
                    self.task_key(key);
                } else if self.shell_focused() {
                    self.shell_key(key);
                } else if let KeyCode::Char(c) = key.code
                    && (key.modifiers - KeyModifiers::SHIFT).is_empty()
                    && self.composer_active()
                {
                    self.composer_char(c);
                } else if let KeyCode::Char(c) = key.code
                    && (key.modifiers - KeyModifiers::SHIFT).is_empty()
                    && self.ui.focus == Focus::Editor
                    && self.group().active_diff().is_some()
                {
                    self.diff_edit(diff_edit::DiffEdit::Char(c));
                } else if let KeyCode::Char(c) = key.code
                    && (key.modifiers - KeyModifiers::SHIFT).is_empty()
                    && self.ui.focus == Focus::Editor
                    && self.active_writable()
                {
                    // A commit character inserts the selected completion first.
                    self.completion_commit(c);
                    let settings = self.settings.clone();
                    if let Some((buf, view)) = self.active_mut() {
                        edit::insert_char(buf, view, c, &settings);
                    }
                    self.completion_typed(c);
                    self.signature_typed(c);
                }
            }
            Event::FocusLost => {
                self.window_focused = false;
                self.close_context_menu();
            }
            Event::FocusGained => self.window_focused = true,
            Event::Paste(text) => {
                tracing::trace!(target: "input", len = text.len(), "paste");
                self.paste_focused(&text);
            }
            // The terminal frontend: the pointer resolved to a `MouseTarget` (`mouse_hit.rs`), then
            // the shared handling (`mouse.rs`). A prompt swallows the mouse; the overlays (cheat
            // sheet, Keyboard Shortcuts, palette) take every event.
            Event::Mouse(m) => self.handle_mouse(m),
            // A release never runs a binding or touches other state; only a shell or task program
            // that asked for releases (kitty flag 2) gets it, when nothing else has the keys.
            Event::Key(key)
                if self.prompt.is_none()
                    && self.cheat_sheet.is_none()
                    && self.keys.is_none()
                    && self.inline_rename.is_none()
                    && self.context_menu.is_none()
                    // A bound key's press ran its command, so its release isn't the program's.
                    && self.keymap.lookup(&key, self.context()).is_none() =>
            {
                match self.context() {
                    Context::Shell => self.shell_key(key),
                    Context::Task => self.task_key(key),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Edits go through the active tab's view; every other view on an edited buffer
    /// (in any group) follows the changes so its cursors and viewport stay on the same text.
    /// Then records the active view's selection change for Cmd+U (`track_selections`).
    fn sync_views(&mut self) {
        let edited = self.follow_edits();
        self.track_selections(edited);
    }

    /// `sync_views` without the Cmd+U / Cmd+D tracking (for edits made by background results:
    /// a rename's `WorkspaceEdit`). True when the active view's buffer changed. The active view
    /// itself only re-anchors its viewport: whoever edited set its selections.
    fn follow_edits(&mut self) -> bool {
        let origin = self.groups.active;
        let origin_tab = self.group().active;
        let origin_buf = self.group().active_tab().map(|t| t.buffer);
        let mut edited = false;
        for (id, buf) in self.buffers.iter_mut() {
            let changes = buf.take_applied();
            if changes.is_empty() {
                continue;
            }
            edited |= Some(id) == origin_buf;
            self.completion.follow(id, &changes, buf.sets_applied());
            self.quick_diff.follow(id, &changes);
            self.nav.history.map(&buf.path, &changes);
            for (gid, group) in self.groups.iter_mut() {
                for (i, tab) in group.text_tabs_mut() {
                    if tab.buffer != id {
                        continue;
                    }
                    if gid == origin && i == origin_tab {
                        // The editing view: keep its viewport anchor current.
                        tab.view.wrap.map(&changes, &buf.rope, buf.revision());
                        tab.view.set_top_line(&buf.rope, tab.view.top_line());
                        tab.view.clamp_reveals(&buf.rope);
                    } else {
                        tab.view.map_through(&changes, &buf.rope, buf.revision());
                    }
                    // Wrap layouts are keyed by it: mouse hits before the next frame must not
                    // reuse the old text's.
                    tab.view.revision = buf.revision();
                }
            }
        }
        edited
    }

    fn execute(&mut self, cmd: Command) {
        let _span = tracing::debug_span!("command", name = %cmd.name()).entered();
        let t = Instant::now();
        self.list_fracs.clear();
        #[cfg(test)]
        {
            self.last_command = Some(cmd);
        }
        if !self.mode.allows(cmd) {
            self.notify(Level::Info, mode::UNAVAILABLE.into());
            return;
        }
        // Any command but the menu's own keys closes an open context menu.
        if !matches!(cmd, Command::ContextMenu(_)) {
            self.close_context_menu();
        }
        // Anything but the palette's own keys (and reopening it) closes it first, as losing focus does in VS Code.
        if self.palette.is_some()
            && !matches!(
                cmd,
                Command::Palette(_)
                    | Command::ShowCommands
                    | Command::QuickOpen
                    | Command::GoToLine
                    | Command::GoToSymbol
                    | Command::GoToWorkspaceSymbol
            )
        {
            self.close_palette();
        }
        if matches!(
            cmd,
            Command::Move {
                motion: crate::command::Motion::DocStart | crate::command::Motion::DocEnd,
                ..
            }
        ) {
            self.nav_jump();
        }
        match cmd {
            // The review comment box's text: moves and edits.
            _ if self.composer_command(cmd) => {}
            Command::Save => {
                // A diff tab saves its file's buffer.
                if let Some(id) = self.active_savable_buffer() {
                    self.save(id);
                }
            }
            Command::SaveAs => {
                if let Some(id) = self.active_savable_buffer() {
                    self.open_save_as(id);
                }
            }
            Command::SaveAll => self.save_batch(self.buffers.dirty(), false),
            Command::Quit if self.gui => self.window_request = Some(WindowRequest::Quit),
            Command::Quit => self.request_quit(),
            Command::NewWindow if self.gui => self.window_request = Some(WindowRequest::New),
            Command::CloseWindow if self.gui => self.request_quit(),
            Command::NewWindow | Command::CloseWindow => {
                self.notify(Level::Info, "Windows are only in jed-gui".into());
            }
            Command::CloseTab => {
                let (g, i) = (self.tab_groups().active, self.tab_groups().active_group().active);
                self.close_tab(g, i)
            }
            Command::CloseOtherTabs => {
                let (g, i) = (self.tab_groups().active, self.tab_groups().active_group().active);
                self.close_tabs(g, Some(i))
            }
            Command::CloseAllTabs => self.close_tabs(self.tab_groups().active, None),
            Command::CloseSavedTabs => self.close_saved_tabs(self.tab_groups().active),
            Command::OpenTab(n) => {
                let len = self.tab_groups().active_group().tabs.len();
                let index = if n == 9 {
                    len.checked_sub(1)
                } else {
                    usize::from(n).checked_sub(1)
                };
                if let Some(index) = index {
                    self.activate_tab(index);
                }
            }
            Command::ReopenClosedTab => self.reopen_closed_tab(),
            Command::NextTab => self.cycle_tab(1),
            Command::PrevTab => self.cycle_tab(-1),
            Command::ToggleSidebar => {
                if self.ui.side_visible {
                    self.hide_side();
                } else {
                    self.ui.side_visible = true;
                }
            }
            Command::FocusExplorer => self.focus_side(SidePanel::Explorer),
            Command::FocusGroup(n) => {
                // Always the editor groups (also from the terminal area: Cmd+1 jumps back to the editor).
                let ids = self.groups.ids();
                match ids.get(n as usize - 1) {
                    Some(&g) => self.focus_group(g),
                    None if n as usize == ids.len() + 1 && self.ui.focus != Focus::Terminal => {
                        self.split(SplitDir::Right)
                    }
                    None => {}
                }
            }
            Command::FocusTerminal(n) => {
                if self.ui.terminal_visible
                    && let Some(&g) = self.terminals.ids().get(n as usize - 1)
                {
                    self.focus_group(g);
                }
            }
            Command::FocusNextGroup => self.focus_group_relative(true),
            Command::FocusPreviousGroup => self.focus_group_relative(false),
            Command::SplitRight => self.split(SplitDir::Right),
            Command::SplitDown => self.split(SplitDir::Down),
            Command::MoveTabToNextGroup => self.move_tab_to_group(true),
            Command::MoveTabToPreviousGroup => self.move_tab_to_group(false),
            Command::MoveTabLeft => self.move_tab(-1),
            Command::MoveTabRight => self.move_tab(1),
            Command::Explorer(c) => self.explorer_command(c),
            Command::Copy => self.copy(false),
            Command::Cut => self.copy(true),
            Command::Paste => self.paste_clipboard(),
            Command::CopyPath => self.copy_path(false),
            Command::CopyRelativePath => self.copy_path(true),
            Command::RevealInFinder => {
                if let Some(path) = self.active_path() {
                    self.reveal_in_finder(path);
                }
            }
            Command::ShowCommands => self.open_palette(Picker::QuickOpen, ">"),
            Command::CheatSheet => self.toggle_cheat_sheet(),
            Command::KeyboardShortcuts => self.toggle_keyboard_shortcuts(),
            Command::QuickOpen => self.open_palette(Picker::QuickOpen, ""),
            Command::GoToLine => self.open_palette(Picker::QuickOpen, ":"),
            Command::GoToSymbol => self.open_palette(Picker::QuickOpen, "@"),
            Command::GoToWorkspaceSymbol => self.open_palette(Picker::QuickOpen, "#"),
            Command::SetLogLevel => self.open_palette(Picker::LogLevel, ""),
            Command::ManageWorkspaceTrust => self.manage_trust(),
            Command::OpenLogFile => self.open_log_file(),
            Command::About => self.show_about(),
            Command::OpenUserSettings => self.open_user_settings(),
            Command::OpenWorkspaceSettings => self.open_workspace_settings(),
            Command::Palette(c) => self.palette_command(c),
            Command::AddNextMatch | Command::SelectAllMatches | Command::SkipToNextMatch => self.match_command(cmd),
            Command::CursorUndo => self.cursor_undo(),
            Command::OpenFind => self.open_find(false),
            Command::OpenReplace => self.open_find(true),
            Command::Find(c) => self.find_command(c),
            Command::FindInFiles => self.find_in_files(),
            Command::Search(c) => self.search_command(c),
            Command::TogglePanel => self.toggle_panel(),
            Command::ToggleProblems => self.toggle_problems(),
            Command::Problems(c) => self.problems_command(c),
            Command::ShowHover => self.show_hover(),
            Command::RevealDefinition => self.go_to_definition(),
            Command::SwitchHeaderSource => self.switch_header_source(),
            Command::Locations(c) => self.locations_command(c),
            Command::TriggerSuggest => self.trigger_suggest(),
            Command::TriggerParameterHints => self.trigger_parameter_hints(),
            Command::Signature(c) => self.signature_command(c),
            Command::Suggest(c) => self.suggest_command(c),
            Command::QuickFix => self.quick_fix(),
            Command::CodeActions(c) => self.code_action_command(c),
            Command::ContextMenu(c) => self.context_menu_command(c),
            Command::GoToReferences => self.go_to_references(),
            Command::RenameSymbol => self.rename_symbol(),
            Command::FormatDocument => self.format_document(),
            Command::ReloadFromDisk => self.reload_from_disk(),
            Command::KeepMine => self.keep_mine(),
            Command::StageHunk | Command::UnstageHunk if self.group().active_diff().is_some() => {
                self.diff_stage(cmd == Command::UnstageHunk, None)
            }
            Command::StageHunk => self.stage_command(false),
            Command::UnstageHunk => self.stage_command(true),
            Command::RevertHunk => self.diff_revert(None),
            Command::StageSelectedRanges | Command::UnstageSelectedRanges | Command::RevertSelectedRanges
                if self.group().active_diff().is_some() =>
            {
                self.diff_selected(cmd)
            }
            Command::StageSelectedRanges => self.stage_selected(false),
            Command::UnstageSelectedRanges => self.stage_selected(true),
            Command::RevertSelectedRanges => self.revert_selected(),
            Command::NextChange | Command::PreviousChange if self.diff_command(cmd) => {}
            Command::NextChange => self.go_to_change(true),
            Command::PreviousChange => self.go_to_change(false),
            Command::Merge(crate::command::MergeCommand::Next) => self.go_to_conflict(true),
            Command::Merge(crate::command::MergeCommand::Previous) => self.go_to_conflict(false),
            Command::Merge(crate::command::MergeCommand::Compare) => self.compare_conflict(None),
            Command::Spell(c) => self.spell_command(c),
            Command::CompareWithSaved => self.compare_with_saved(),
            Command::CompareActiveFileWith => self.compare_active_file_with(),
            Command::CompareOpenEditors => self.compare_open_editors(),
            Command::ApplyChangeToRight => self.diff_apply(true, None),
            Command::ApplyChangeToLeft => self.diff_apply(false, None),
            Command::OpenChange => self.open_changes(),
            Command::ToggleChanges => self.toggle_changes(),
            Command::StageFile | Command::UnstageFile if self.scm_focused() => {
                self.scm_stage(cmd == Command::UnstageFile)
            }
            Command::StageFile => self.stage_file_command(false),
            Command::UnstageFile => self.stage_file_command(true),
            Command::StageAll => self.stage_all(),
            Command::DiscardChanges if self.scm_focused() => self.scm_discard(),
            Command::DiscardChanges => self.discard_command(),
            Command::DiscardAll => self.discard_all(),
            Command::ResolveOurs => self.resolve_command(crate::git::stage::ConflictSide::Ours),
            Command::ResolveTheirs => self.resolve_command(crate::git::stage::ConflictSide::Theirs),
            Command::UnstageAll => self.unstage_all(),
            Command::ScmRefresh => self.scm_refresh(),
            Command::FocusScm => self.focus_scm(),
            Command::Scm(c) => self.scm_command(c),
            Command::GitHistory(c) => self.git_history_command(c),
            Command::FileHistory(c) => self.file_history_command(c),
            Command::Commit(crate::command::CommitCommand::Open) => self.open_commit_line(),
            Command::Commit(crate::command::CommitCommand::OpenFile) | Command::OpenFileAtCommit => {
                self.open_file_at_commit()
            }
            Command::ShowFileHistory => self.focus_file_history(),
            Command::CompareFileHistory => self.show_file_history(HistoryAction::Compare),
            Command::RestoreFileHistory => self.show_file_history(HistoryAction::Restore),
            Command::OpenFileHistory => self.show_file_history(HistoryAction::Open),
            Command::RestoreFileHistorySelection => self.restore_selection(),
            Command::RunTask => self.show_run_task(),
            Command::SelectEnvironment => self.show_select_environment(),
            Command::NewShell => self.new_shell(),
            Command::ClaudeNewSession => self.new_claude_session(),
            Command::MoveTerminalToEditor => self.move_terminal(false),
            Command::MoveTerminalToArea => self.move_terminal(true),
            Command::InstallShellIntegration => self.install_shell_integration(),
            Command::OpenRecentWorkspace => self.show_recent(),
            Command::ToggleRenderWhitespace => self.ui.whitespace_toggled = !self.ui.whitespace_toggled,
            Command::ToggleWordWrap => self.ui.word_wrap_toggled = !self.ui.word_wrap_toggled,
            Command::IndentUsingSpaces
            | Command::IndentUsingTabs
            | Command::ChangeTabDisplaySize
            | Command::DetectIndentation => self.indentation_command(cmd),
            Command::ConvertIndentationToSpaces => self.convert_indentation(true),
            Command::ConvertIndentationToTabs => self.convert_indentation(false),
            Command::ReopenAsHex => self.reopen_as_hex(),
            Command::ReopenAsText => self.reopen_as_text(),
            Command::ReopenAsImage => self.reopen_as_image(),
            Command::HexToggleInspector => self.hex_toggle_inspector(),
            Command::HexToggleByteOrder => self.hex_toggle_byte_order(),
            Command::HexCycleGrouping => self.hex_cycle_grouping(),
            Command::HexCopyValue => self.hex_copy_value(),
            Command::HexFollowPointer => self.hex_follow_pointer(),
            Command::HexCopyAs => self.hex_copy_as_picker(),
            Command::OpenMarkdownPreview => self.open_markdown_preview(),
            Command::NewUntitledFile => self.new_untitled_file(),
            Command::ChangeLanguageMode => self.change_language_mode(),
            Command::ToggleBlame => self.toggle_blame(),
            Command::KillTask => self.kill_task(),
            Command::CloseTask => self.close_shown_task(),
            Command::Task(c) => self.task_command(c),
            Command::Shell(c) => self.shell_command(c),
            Command::TermSearch(c) => self.term_search_command(c),
            Command::NavBack => self.navigate(crate::navigation::Dir::Back),
            Command::NavForward => self.navigate(crate::navigation::Dir::Forward),
            Command::OpenToolLog => self.show_log_picker(),
            Command::ClearToolLog => self.clear_tool_log(),
            Command::ShowTools => self.focus_side(SidePanel::Tools),
            Command::Tools(c) => self.tools_command(c),
            Command::ShowReview => self.focus_side(SidePanel::Review),
            Command::ReviewRefresh => self.review_refresh(),
            Command::ReviewSwitch => self.review_switch(),
            Command::ReviewNextThread => self.review_step_thread(true),
            Command::ReviewPrevThread => self.review_step_thread(false),
            Command::ReviewComment => self.review_comment(),
            Command::ReviewSaveComment => self.composer_save(),
            Command::ReviewCancelComment => self.composer_cancel(),
            Command::ReviewCommentNow => self.composer_now(),
            Command::ReviewEditDraft => self.review_edit_draft(),
            Command::ReviewDeleteDraft => self.review_delete_draft(),
            Command::ReviewSubmitComment => self.review_submit_open(crate::forge::ReviewEvent::Comment),
            Command::ReviewSubmitApprove => self.review_submit_open(crate::forge::ReviewEvent::Approve),
            Command::ReviewSubmitRequestChanges => self.review_submit_open(crate::forge::ReviewEvent::RequestChanges),
            Command::ReviewReply => self.review_reply(),
            Command::ReviewResolve => self.review_resolve(),
            Command::ReviewToggleFiles => self.review_toggle_files(),
            Command::ReviewEditComment => self.review_edit_comment(),
            Command::ReviewDeleteComment => self.review_delete_comment(),
            Command::ReviewApplySuggestion => self.review_apply_suggestion(),
            Command::ReviewInsertSuggestion => self.review_insert_suggestion(),
            Command::ReviewFormat(s) => self.review_format(s),
            Command::ReviewOpenThread => self.review_open_thread(),
            Command::ReviewOpenConversation => self.review_open_conversation(None),
            Command::ReviewOpenOnForge => self.review_link(true),
            Command::ReviewWithdraw => self.review_withdraw(),
            Command::ReviewDiscardPending => self.review_discard_pending(),
            Command::ReviewCopyLink => self.review_link(false),
            Command::ReviewCommentOnMergeRequest => self.review_comment_on_mr(),
            Command::Review(c) => self.review_command(c),
            Command::ToggleToolTrace => self.toggle_tool_trace(),
            Command::RestartServer => self.restart_server(),
            Command::RebuildSyntaxPlugins => self.rebuild_grammars(),
            // Esc in the editor closes the find widget before it drops cursors (VS Code).
            Command::CancelSelection
                if (self.signature_shown() || self.signature_asking()) && self.ui.focus == Focus::Editor =>
            {
                self.close_signature()
            }
            Command::CancelSelection if self.find.visible && self.ui.focus == Focus::Editor => self.close_find(),
            // A diff or hex tab: its own movement keys; other editor commands do nothing.
            _ if self.diff_command(cmd) => {}
            _ if self.hex_command(cmd) => {}
            _ if self.markdown_command(cmd) => {}
            _ if self.image_command(cmd) => {}
            _ => {
                if edit::is_edit(cmd) && !self.active_writable() {
                    return;
                }
                let settings = self.settings.clone();
                if let Some((buf, view)) = self.active_mut() {
                    edit::run(cmd, buf, view, &settings);
                }
            }
        }
        tracing::debug!(elapsed_us = t.elapsed().as_micros() as u64);
    }

    /// Copies (or cuts) the active view's selections to the clipboard: a focused terminal's first,
    /// as the diff, hex, preview and image copies look at the active editor tab, not the focus.
    fn copy(&mut self, cut: bool) {
        if !cut && self.terminal_copy() {
            return;
        }
        // Over a terminal with nothing selected (Ctrl+Shift+C on Linux), copy nothing rather
        // than what the editor tab behind it would.
        if matches!(self.context(), Context::Shell | Context::Task) {
            return;
        }
        if self.composer_copy(cut) || self.diff_copy(cut) {
            return;
        }
        if !cut && (self.hex_copy() || self.markdown_copy() || self.image_copy()) {
            return;
        }
        if cut && !self.active_writable() {
            return;
        }
        let Some((buf, view)) = self.active_mut() else {
            return;
        };
        let copied = edit::copy_text(buf, view);
        if cut {
            edit::cut(buf, view);
        }
        self.clipboard.write(copied);
    }

    /// Copies the active tab's file path to the clipboard: absolute, or relative to the workspace
    /// root (the absolute path when the file isn't inside it). Nothing when there's no file (a
    /// commit, log or shell tab, or an untitled buffer).
    fn copy_path(&mut self, relative: bool) {
        let Some(path) = self.active_path() else {
            return;
        };
        let text = if relative {
            tab_tip::path_text(&self.workspace.root, &path)
        } else {
            path.display().to_string()
        };
        self.clipboard.write(Copied {
            text: text.clone(),
            whole_line: false,
            pieces: Vec::new(),
        });
        self.notify(Level::Info, format!("Copied path: {text}"));
    }

    /// `Command::Paste`: the clipboard to whatever has the keys, as a terminal's own paste.
    fn paste_clipboard(&mut self) {
        if let Some(text) = self.read_clipboard() {
            self.paste_focused(&text);
        }
    }

    /// Pastes where the keys go: an open overlay's field, the focused field or terminal, or the
    /// active editor tab. Anything else (the Explorer, Problems, a prompt without a field, ...)
    /// swallows it, so nothing edits a file that doesn't have the focus.
    fn paste_focused(&mut self, text: &str) {
        if self.context_menu.is_some() {
            // Swallowed.
        } else if let Some(Prompt::Input(input)) = &mut self.prompt {
            input.insert(&text.replace(['\r', '\n'], ""));
        } else if self.cheat_sheet.is_some() || self.keys.is_some() {
            // Swallowed.
        } else if self.prompt.is_none() && self.palette.is_some() {
            self.palette_paste(text);
        } else if self.prompt.is_none() && self.inline_rename.is_some() {
            self.inline_rename_paste(text);
        } else if self.prompt.is_none() && self.ui.focus == Focus::Find {
            self.find_paste(text);
        } else if self.prompt.is_none() && self.search_focused() {
            self.search_paste(text);
        } else if self.prompt.is_none() && self.term_search_active() {
            self.term_search_paste(text);
        } else if self.prompt.is_none() && self.task_focused().is_some() {
            self.task_paste(text);
        } else if self.prompt.is_none() && self.shell_focused() {
            self.shell_paste(text);
        } else if self.prompt.is_none() && self.ui.focus == Focus::Editor {
            self.paste(text);
        }
    }

    /// The system clipboard's text; `None` with a message when it can't be read.
    fn read_clipboard(&mut self) -> Option<String> {
        match self.clipboard.read() {
            Ok(text) => return Some(text),
            Err(clipboard::ReadError::Unavailable) => {
                let key = match Platform::current() {
                    Platform::MacOs => "Cmd+V",
                    Platform::Linux => "Ctrl+Shift+V",
                };
                self.notify(
                    Level::Info,
                    format!("No system clipboard here: paste with the terminal ({key})"),
                );
            }
            Err(clipboard::ReadError::Failed(e)) => self.notify(Level::Error, format!("Clipboard read failed: {e}")),
        }
        None
    }

    /// Pastes into the active view: a whole-line copy goes above the cursor's line, and jed's
    /// own copy of several selections spreads one per cursor when the counts match.
    fn paste(&mut self, text: &str) {
        if self.composer_paste(text) {
            return;
        }
        if self.group().active_diff().is_some() {
            self.diff_edit(diff_edit::DiffEdit::Paste(text.to_string()));
            return;
        }
        if !self.active_writable() {
            return;
        }
        let copied = self.clipboard.copied(text);
        let (whole_line, pieces) = copied.map_or((false, &[][..]), |c| (c.whole_line, c.pieces.as_slice()));
        if let Some(tab) = self.groups.active_group_mut().active_tab_mut()
            && let Some(buf) = self.buffers.get_mut(tab.buffer)
        {
            edit::paste(buf, &mut tab.view, text, whole_line, pieces);
        }
    }

    /// False (with a message) if the active buffer is read-only; false if there's none.
    fn active_writable(&mut self) -> bool {
        match self.active_buffer().map(|b| b.read_only.clone()) {
            Some(None) => true,
            Some(Some(reason)) => {
                self.notify(Level::Error, format!("Read-only: {reason}"));
                false
            }
            None => false,
        }
    }

    fn focus_side(&mut self, panel: SidePanel) {
        self.ui.side_visible = true;
        self.ui.side_panel = panel;
        self.ui.focus = Focus::SidePanel;
        self.search_view.list_focused = false;
        if panel == SidePanel::SourceControl {
            self.scm_select_first();
        }
        if panel == SidePanel::Tools {
            self.tools_select_first();
        }
        if panel == SidePanel::Review {
            self.review_shown_now();
        }
        if panel == SidePanel::Explorer {
            // Focusing the Explorer gives the keys to the tree, not the history section.
            self.git_history.set_focused(false);
            self.file_history_view.set_focused(false);
            // Not over a reveal still waiting for its listing (the active file's, at start).
            if self.explorer.selected.is_none() && !self.explorer.revealing() {
                self.explorer.select_index(0);
            }
        }
    }

    fn handle_app_event(&mut self, ev: AppEvent) {
        // New log lines redraw only what shows them: log tabs take them in at the turn's
        // `sync_logs`; the Tools view only when its error badges changed.
        if let AppEvent::Logs(tools::LogEvent::Changed) = ev {
            #[cfg(test)]
            {
                self.log_tabs.wakes += 1;
            }
            if self.logs_changed() {
                self.needs_redraw = true;
            }
            return;
        }
        self.needs_redraw = true;
        // A session's restore replaces the layout: not a jump.
        let here = match ev {
            AppEvent::Session(session::SessionEvent::Read(_)) => None,
            _ => self.nav_begin(),
        };
        match ev {
            AppEvent::Files(ev) => self.handle_file_event(ev),
            AppEvent::Config(ev) => self.handle_config_event(ev),
            AppEvent::Git(ev) => self.handle_git_event(ev),
            AppEvent::Lsp(ev) => self.lsp_event(ev),
            AppEvent::History(ev) => self.handle_history_event(ev),
            AppEvent::Search(ev) => self.handle_search_event(ev),
            AppEvent::Syntax(ev) => self.handle_syntax_event(ev),
            AppEvent::View(ev) => self.handle_view_event(ev),
            AppEvent::Disk(ev) => self.handle_disk_event(ev),
            AppEvent::Ipc(ev) => self.handle_ipc_event(ev),
            AppEvent::Terminal(ev) => self.handle_terminal_event(ev),
            AppEvent::Logs(ev) => self.handle_log_event(ev),
            AppEvent::Gutter(ev) => self.handle_gutter_event(ev),
            AppEvent::Diff(ev) => self.handle_diff_event(ev),
            AppEvent::Session(ev) => self.handle_session_event(ev),
            AppEvent::Spell(ev) => self.handle_spell_event(ev),
            AppEvent::Review(ev) => self.handle_review_event(ev),
        }
        self.nav_end(here, false);
        self.refresh_find();
        self.check_completion();
        self.check_signature();
        self.check_hover();
        self.check_code_actions();
        self.check_semantic();
        self.check_breadcrumbs();
        self.check_pull();
        self.check_peek();
        self.sync_terminal_focus();
    }
}

#[cfg(test)]
impl App {
    /// Every open file and hex / image tab checked against disk now.
    pub fn test_check_disk(&mut self) {
        self.check_open_files(|_| true);
    }

    /// A git status refresh now (after the test changed the repository).
    pub fn test_refresh_git(&mut self) {
        self.refresh_git(None);
    }

    /// When the visible Code Review panel looks again.
    pub fn test_review_deadline(&self) -> Option<Instant> {
        self.review_deadline()
    }

    /// Waits for the event loop's next timer (up to 5 s) and says whether it is the review poll.
    pub async fn test_next_timer_is_review(&self) -> bool {
        let timer = tokio::time::timeout(std::time::Duration::from_secs(5), self.next_timer()).await;
        matches!(timer, Ok(Timer::Review))
    }

    pub fn test_start(&mut self) {
        self.start();
        self.wait_for_watcher();
        // Production defers the full status walk until it's wanted; tests want it eagerly so
        // they can settle on `git.status` entries right after starting.
        self.refresh_git(None);
    }

    /// Whitespace drawn as plain blanks, as before `render_whitespace` (default `all`): for tests
    /// that read drawn text with spaces in it. Uses the session toggle, so it lasts through
    /// `.workspace` reloads (while the setting isn't changed to `none`).
    pub fn test_plain_whitespace(&mut self) {
        self.ui.whitespace_toggled = self.settings.render_whitespace != RenderWhitespace::None;
    }

    /// Opens `buffer` in a new active tab, as a finished file open would (no file I/O).
    pub fn test_open(&mut self, buffer: Buffer) {
        self.add_buffer(buffer, None, true);
    }

    /// Opens `path` through `open_file` (the off-thread load), as quick open, a search result or
    /// the command line's socket does.
    pub fn test_open_file(&mut self, path: std::path::PathBuf) {
        self.open_file(path, true, None);
    }

    pub fn press(&mut self, code: KeyCode, mods: KeyModifiers) {
        self.handle_event(Event::Key(crossterm::event::KeyEvent::new(code, mods)));
    }

    /// Presses the key this platform's keymap binds to `cmd` in the current context: of all its
    /// bindings (sorted by label, the palette's key first) the first that `keymap.lookup` resolves
    /// to `cmd` here. For tests of key handling (a focused field, a shell tab, an overlay), never
    /// to start a feature: that is `test_execute`. A field's own `has_field_meaning` give-away is
    /// not considered: the key is pressed and the app routes it as it would. Panics naming the
    /// command, the context and the keys tried when none resolves.
    pub fn press_bound(&mut self, cmd: Command) {
        let context = self.context();
        let mut combos: Vec<_> = self
            .keymap
            .bindings()
            .filter(|(_, _, c)| *c == cmd)
            .map(|(combo, _, _)| combo)
            .collect();
        combos.sort_by_key(|c| (self.keymap.binding_for(cmd) != Some(*c), c.label()));
        combos.dedup();
        for combo in &combos {
            let ev = crossterm::event::KeyEvent::new(combo.code, combo.mods);
            if self.keymap.lookup(&ev, context) == Some(cmd) {
                self.handle_event(Event::Key(ev));
                return;
            }
        }
        let tried: Vec<String> = combos.iter().map(|c| c.label()).collect();
        panic!("press_bound: no key resolves to {cmd:?} in context {context:?}; bindings tried: {tried:?}");
    }

    /// Presses the key the editor context binds to `cmd`, for a text field or prompt, which take
    /// the editor's moves, deletes, select all and copy / cut / paste (`field_key`) though their
    /// own context binds none of them. Panics when the editor context has no such key.
    pub fn press_field_key(&mut self, cmd: Command) {
        let mut combos: Vec<_> = self
            .keymap
            .bindings()
            .filter(|(_, _, c)| *c == cmd)
            .map(|(combo, _, _)| combo)
            .collect();
        combos.sort_by_key(|c| (self.keymap.binding_for(cmd) != Some(*c), c.label()));
        combos.dedup();
        for combo in &combos {
            let ev = crossterm::event::KeyEvent::new(combo.code, combo.mods);
            if self.keymap.lookup(&ev, Context::Editor) == Some(cmd) {
                self.handle_event(Event::Key(ev));
                return;
            }
        }
        panic!("press_field_key: the editor context binds no key to {cmd:?}");
    }

    /// The context the keymap is looked up in now.
    pub fn test_context(&self) -> Context {
        self.context()
    }

    /// Whether a focused text field takes `cmd`'s key itself instead of the keymap running it.
    pub fn test_field_takes(&self, cmd: Command) -> bool {
        self.field_focused() && field::has_field_meaning(cmd)
    }

    /// True while a tab drag is in flight (its press happened and no release or Esc has ended it).
    pub fn dragging_tab(&self) -> bool {
        matches!(self.drag, Some(mouse::Drag::Tab(_)))
    }

    /// Activates the active group's tab `index`.
    pub fn test_activate_tab(&mut self, index: usize) {
        self.activate_tab(index);
    }

    /// Runs a Submit Review command and sends the review with no summary: the comment box's save key,
    /// through `press_bound` because the routing suite does not set up the Composer context.
    pub fn test_submit(&mut self, cmd: Command) {
        self.test_execute(cmd);
        self.press_bound(Command::ReviewSaveComment);
    }

    /// Runs a command as a key bound to it would.
    pub fn test_execute(&mut self, cmd: Command) {
        self.run_command(cmd);
    }

    pub fn handle_test_event(&mut self, ev: Event) {
        self.handle_event(ev);
    }

    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.press(KeyCode::Char(c), KeyModifiers::NONE);
        }
    }

    pub fn mouse(&mut self, kind: crossterm::event::MouseEventKind, x: u16, y: u16) {
        self.mouse_with(kind, x, y, KeyModifiers::NONE);
    }

    /// A mouse event with modifiers held (Alt+Click, Shift+Alt+drag).
    pub fn mouse_with(&mut self, kind: crossterm::event::MouseEventKind, x: u16, y: u16, modifiers: KeyModifiers) {
        self.handle_event(Event::Mouse(crossterm::event::MouseEvent {
            kind,
            column: x,
            row: y,
            modifiers,
        }));
    }

    pub fn quitting(&self) -> bool {
        self.should_quit
    }

    /// Takes in a workspace search batch as if the running search had sent it.
    pub fn test_search_batch(&mut self, batch: crate::workspace_search::Batch) {
        self.handle_app_event(AppEvent::Search(workspace_search::SearchEvent::Results(batch)));
    }

    /// No pull diagnostics request due or in flight.
    pub fn test_pulls_idle(&self) -> bool {
        self.pull.deadline().is_none() && !self.pending_requests().iter().any(|(k, _)| *k == "pull diagnostics")
    }

    /// The `resultId` kept for `buffer`'s pull diagnostics.
    pub fn test_pull_result_id(&self, buffer: crate::buffer::BufferId) -> Option<&str> {
        self.pull.result_id(buffer)
    }

    /// Fires the hover resting timer as the event loop would at `now` (no sleeping in tests).
    pub fn test_hover_tick(&mut self, now: Instant) {
        self.hover_tick(now);
    }

    /// Fires the idle stop's timer as the event loop would at `now` (no sleeping in tests).
    pub fn test_lsp_idle_tick(&mut self, now: Instant) {
        self.lsp_idle_tick(now);
    }

    /// Pretends the user's last input was at `at`.
    pub fn test_set_last_input(&mut self, at: Instant) {
        self.lsp_idle.last_input = at;
    }

    /// When the idle stop is next due, if it is.
    pub fn test_lsp_idle_deadline(&self) -> Option<Instant> {
        self.lsp_idle_deadline()
    }

    /// The terminal reporting that it lost the focus.
    pub fn test_focus_lost(&mut self) {
        self.handle_event(Event::FocusLost);
    }

    /// The terminal reporting that it got the focus back.
    pub fn test_focus_gained(&mut self) {
        self.handle_event(Event::FocusGained);
    }

    /// Fires the tab tooltip's resting timer as the event loop would at `now`.
    pub fn test_tab_tip_tick(&mut self, now: Instant) {
        self.tab_tip_tick(now);
    }

    /// Fires the backup timer as the event loop would `after` from now (after the turn's
    /// `sync_backups`, which sets the deadline): with `backup::INTERVAL`, what's due is written.
    pub fn test_backup_tick(&mut self, after: Duration) {
        self.sync_backups();
        self.backup_tick(Instant::now() + after);
    }

    /// What the panic hook backs up if jed panics now: the loop turn's crash snapshot, then the
    /// hook's own write (`panic::back_up_dirty`), returning the files written.
    pub fn test_panic_backup(&mut self) -> Vec<PathBuf> {
        self.update_crash_snapshot();
        crate::panic::back_up_root(&self.workspace.root)
    }

    /// The loop turn's crash snapshot refresh alone (`run` ends each turn with it).
    pub fn test_crash_snapshot(&mut self) {
        self.update_crash_snapshot();
    }

    /// Fires the quick-suggestion timer as the event loop would at `now`.
    pub fn test_completion_tick(&mut self, now: Instant) {
        self.completion_tick(now);
    }

    /// Takes in file texts read for the Locations list `generation`, as if the background read
    /// had sent them (to test that a replaced list's reads are dropped).
    pub fn test_locations_read(&mut self, generation: u64, files: Vec<(PathBuf, ropey::Rope)>) {
        self.handle_app_event(AppEvent::Search(workspace_search::SearchEvent::Locations {
            generation,
            files,
        }));
    }

    /// Takes in a chunk of a file's history walk for `path` and `generation`, as if the
    /// background job had sent it (to test that another file's or a replaced list's chunks are
    /// dropped).
    pub fn test_git_history_chunk(
        &mut self,
        path: PathBuf,
        generation: u64,
        result: Result<crate::git::log::Chunk, String>,
    ) {
        self.history_chunk(crate::git_history::HistoryList::File(path), generation, result);
    }

    /// Takes in a finished history task, as if the background one had sent `HistoryDone`.
    pub fn test_history_done(&mut self) {
        self.history_done(Ok(()));
    }

    /// Takes in the File History section's entries for `path` and `generation`, as if the
    /// background read had sent them (to test that another file's or an older read is dropped).
    pub fn test_file_history_entries(
        &mut self,
        path: PathBuf,
        generation: u64,
        result: Result<Vec<crate::history::Entry>, String>,
    ) {
        self.file_history_entries(path, generation, result);
    }

    /// Language server requests waiting for answers: (method kind, buffer position) pairs.
    pub fn pending_requests(&self) -> Vec<(&'static str, usize)> {
        let mut v: Vec<_> = self
            .requests
            .values()
            .map(|p| {
                let kind = match p.request {
                    lsp::Request::Hover { word: None } => "hover",
                    lsp::Request::Hover { word: Some(_) } => "mouse hover",
                    lsp::Request::Definition { .. } => "definition",
                    lsp::Request::Completion { .. } => "completion",
                    lsp::Request::Resolve { accepted: None, .. } => "resolve",
                    lsp::Request::Resolve { accepted: Some(_), .. } => "accepted resolve",
                    lsp::Request::References { .. } => "references",
                    lsp::Request::PrepareRename { .. } => "prepare rename",
                    lsp::Request::Rename { .. } => "rename",
                    lsp::Request::Format => "format",
                    lsp::Request::SwitchHeader => "switch header",
                    lsp::Request::SemanticTokens { .. } => "semantic tokens",
                    lsp::Request::Diagnostics { .. } => "pull diagnostics",
                    lsp::Request::CodeActions {
                        purpose: crate::code_action::Purpose::List,
                        ..
                    } => "code actions",
                    lsp::Request::CodeActions {
                        purpose: crate::code_action::Purpose::Bulb,
                        ..
                    } => "lightbulb",
                    lsp::Request::CodeActions {
                        purpose: crate::code_action::Purpose::Hover,
                        ..
                    } => "hover fixes",
                    lsp::Request::ResolveAction => "resolve action",
                    lsp::Request::ExecuteCommand { .. } => "execute command",
                    lsp::Request::DocumentSymbols => "document symbols",
                    lsp::Request::Breadcrumbs { .. } => "breadcrumbs",
                    lsp::Request::WorkspaceSymbols { .. } => "workspace symbols",
                    lsp::Request::Signature { .. } => "signature help",
                    lsp::Request::Claude { .. } => "claude query",
                };
                (kind, p.at.0)
            })
            .collect();
        v.sort();
        v
    }

    /// Takes in a language server event as if it had come through the channel, before the turn's
    /// `sync_servers` (as when a key and the event arrive in one loop turn).
    pub fn test_lsp_event(&mut self, event: crate::lsp::Event) {
        self.handle_app_event(AppEvent::Lsp(event));
    }

    /// Takes in a hex find count as if it had come through the channel (`AppEvent::View(ViewEvent::HexCount)`):
    /// for tests of stale counts.
    pub fn test_hex_count(&mut self, tab: u64, generation: u64, count: crate::hex::Count) {
        self.handle_app_event(AppEvent::View(hex::ViewEvent::HexCount { tab, generation, count }));
    }

    /// Takes in a paged hex search's result as if it had come through the channel
    /// (`AppEvent::View(ViewEvent::HexFound)`): for tests of stale results.
    pub fn test_hex_found(&mut self, tab: u64, generation: u64, range: Option<std::ops::Range<u64>>) {
        self.handle_app_event(AppEvent::View(hex::ViewEvent::HexFound { tab, generation, range }));
    }

    /// Takes in a word collection as if it had come through the channel
    /// (`ViewEvent::Words`): for tests of stale results.
    pub fn test_words_collected(
        &mut self,
        generation: u64,
        results: Vec<(crate::buffer::BufferId, u64, Arc<Vec<String>>)>,
    ) {
        self.handle_app_event(AppEvent::View(hex::ViewEvent::Words { generation, results }));
    }

    /// Takes in a Markdown render as if it had come through the channel
    /// (`AppEvent::View(ViewEvent::MarkdownRendered)`): for tests of stale results.
    pub fn test_markdown_rendered(&mut self, tab: u64, generation: u64, width: usize, revision: u64, text: &str) {
        let doc = crate::markdown::render(text, width);
        let blocks = std::sync::Arc::new(crate::markdown::parse(text));
        self.handle_app_event(AppEvent::View(hex::ViewEvent::MarkdownRendered {
            tab,
            generation,
            width,
            revision,
            text: text.into(),
            doc,
            blocks,
        }));
    }

    /// Handles every background result already queued, without waiting (as the event loop
    /// would between frames).
    pub fn pump(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            self.handle_app_event(msg);
        }
        self.before_frame();
    }

    /// Whether something asked for a redraw since the last call (clears it, as a frame would).
    pub fn test_take_redraw(&mut self) -> bool {
        std::mem::take(&mut self.needs_redraw)
    }

    /// One turn of `run` without a terminal: waits up to `within` for an app event or the
    /// earliest timer as `run`'s `select!` does (no polling, unlike `settle`, so a test sees
    /// what really wakes the loop), handles it and what else is queued, then runs the turn's
    /// syncs (`pump`). False when nothing woke it in time.
    pub async fn test_turn(&mut self, within: Duration) -> bool {
        let timer = self.next_timer();
        let woke = tokio::select! {
            Some(msg) = self.rx.recv() => {
                self.handle_app_event(msg);
                true
            }
            t = timer => {
                self.on_timer(t);
                true
            }
            _ = tokio::time::sleep(within) => false,
        };
        self.pump();
        woke
    }

    /// Handles background results (and the Search view's debounce) until `done` holds; false after 30 s (slow machines, parallel test runs).
    /// Rechecks every 20 ms too, for conditions outside the app (files written in the background).
    pub async fn settle(&mut self, done: impl Fn(&App) -> bool) -> bool {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        loop {
            // As the event loop does each turn.
            self.before_frame();
            if done(self) {
                break;
            }
            if tokio::time::Instant::now() >= deadline {
                return false;
            }
            let timer = self.next_timer();
            tokio::select! {
                Some(msg) = self.rx.recv() => self.handle_app_event(msg),
                t = timer => self.on_timer(t),
                _ = tokio::time::sleep(Duration::from_millis(20)) => {}
            }
        }
        true
    }

    /// Handles the reads of `order`'s files in that order (a file's read is held back until
    /// those before it are handled; other events as they come), calling `before` with each
    /// file just before its read is handled. False after 5 s.
    pub async fn test_opened_in_order(
        &mut self,
        order: &[PathBuf],
        mut before: impl FnMut(&mut App, &std::path::Path),
    ) -> bool {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        let mut held: Vec<AppEvent> = Vec::new();
        let mut next = 0;
        while next < order.len() {
            if let Some(i) = held.iter().position(
                |m| matches!(m, AppEvent::Files(files::FileEvent::Opened { path, .. }) if *path == order[next]),
            ) {
                before(self, &order[next]);
                self.handle_app_event(held.remove(i));
                next += 1;
                continue;
            }
            let msg = tokio::select! {
                Some(msg) = self.rx.recv() => msg,
                _ = tokio::time::sleep_until(deadline) => return false,
            };
            match &msg {
                AppEvent::Files(files::FileEvent::Opened { path, .. }) if order.contains(path) => held.push(msg),
                _ => self.handle_app_event(msg),
            }
        }
        self.pump();
        true
    }

    /// Handles the start's session read and crash backup scan in the order asked (the other is
    /// held back until the first is handled; other events as they come). False after 5 s.
    pub async fn test_start_reads_in_order(&mut self, session_first: bool) -> bool {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        let (mut first_done, mut held) = (false, None);
        loop {
            let msg = tokio::select! {
                Some(msg) = self.rx.recv() => msg,
                _ = tokio::time::sleep_until(deadline) => return false,
            };
            let (is_session, is_scan) = (
                matches!(msg, AppEvent::Session(session::SessionEvent::Read(_))),
                matches!(msg, AppEvent::Session(session::SessionEvent::BackupsFound(_))),
            );
            let is_first = if session_first { is_session } else { is_scan };
            if (is_session || is_scan) && !is_first {
                if first_done {
                    self.handle_app_event(msg);
                    return true;
                }
                held = Some(msg);
                continue;
            }
            self.handle_app_event(msg);
            if is_first {
                first_done = true;
                if let Some(second) = held.take() {
                    self.handle_app_event(second);
                    return true;
                }
            }
        }
    }
}
